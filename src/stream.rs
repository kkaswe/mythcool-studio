//! Independent, paced USB outputs. Closing or pausing a worker reaps its decoder.
mod cycle;
use crate::{
    device::{self, Hub, Panel},
    media::{self, Catalog},
    render::{self, Overlay, Profile, VideoArea},
    sensors::Metrics,
};
use mythcool_device_core::{Noop, ScreenDevice};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

pub fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub type Gauge = Arc<Mutex<Metrics>>;
struct Decoder {
    child: Child,
    rx: Option<mpsc::Receiver<Vec<u8>>>,
    reader: Option<thread::JoinHandle<()>>,
    seen: bool,
}
impl Decoder {
    fn start(
        base: &Path,
        source: &Path,
        p: Panel,
        c: &Profile,
        repeat: bool,
        seek: f64,
        painter: bool,
    ) -> Result<Self, String> {
        let (w, h) = p.size();
        let mut cmd = media::decoder(base, source)?;
        let image = media::still(source);
        cmd.args(["-v", "error", "-xerror"]);
        if image {
            cmd.args(["-framerate", &c.fps.to_string(), "-loop", "1"]);
        } else {
            if repeat {
                cmd.args(["-stream_loop", "-1"]);
            }
            if seek > 0.0 && media::ext(source) != "gif" {
                cmd.args(["-ss", &format!("{seek:.3}")]);
            }
        }
        cmd.arg("-i").arg(source);
        if painter {
            render::painter::inputs(&mut cmd, base, source, c.fps)?;
        } else {
            cmd.args(["-map", "0:v:0", "-vf", &c.filter(p, source)]);
        }
        if image && !repeat {
            cmd.args(["-t", &c.picture_seconds.to_string()]);
        }
        cmd.args([
            "-an", "-sn", "-dn", "-pix_fmt", "bgr24", "-threads", "1", "-f", "rawvideo", "pipe:1",
        ]);
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("无法启动视频解码器，{e}"))?;
        let mut stdout = child.stdout.take().ok_or("解码输出不可用")?;
        let (tx, rx) = mpsc::sync_channel(1);
        let reader = thread::spawn(move || loop {
            let mut frame = vec![0; w * h * 3];
            if stdout.read_exact(&mut frame).is_err() || tx.send(frame).is_err() {
                break;
            }
        });
        Ok(Self {
            child,
            rx: Some(rx),
            reader: Some(reader),
            seen: false,
        })
    }
    fn next(&mut self, stopped: impl Fn() -> bool) -> Result<Option<Vec<u8>>, String> {
        let started = Instant::now();
        loop {
            if stopped() {
                return Ok(None);
            }
            match self
                .rx
                .as_ref()
                .unwrap()
                .recv_timeout(Duration::from_millis(100))
            {
                Ok(b) => {
                    self.seen = true;
                    return Ok(Some(b));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if !self.seen {
                        return Err("无法解码首帧，文件可能损坏或格式不支持".into());
                    }
                    let status = self.child.wait().map_err(|e| e.to_string())?;
                    if !status.success() {
                        return Err("视频解码提前终止".into());
                    }
                    return Ok(None);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started.elapsed() > Duration::from_secs(12) {
                        return Err("视频解码超时".into());
                    }
                }
            }
        }
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.rx.take();
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}
pub fn preview(
    library: &Catalog,
    p: Panel,
    c: &Profile,
    id: &str,
    metrics: &Metrics,
) -> Result<Vec<u8>, String> {
    c.validate()?;
    let source = library.playback_file(id, p, c.screen_video())?;
    let pos = library
        .cut(p, id)
        .filter(|_| c.screen_video())
        .and_then(|cut| cut.duration)
        .unwrap_or(library.get(id)?.duration)
        * 0.41;
    let painter = render::painter::active(c, p, id);
    let mut decoder = Decoder::start(&library.base, &source, p, c, false, pos, painter)?;
    let mut frame = decoder.next(|| false)?.ok_or("没有可读画面")?;
    drop(decoder);
    let mut overlay = Overlay::new(p);
    overlay.set_area(VideoArea::for_item(library, p, c, id)?);
    overlay.set_painter(painter);
    overlay.apply(c, metrics, &mut frame)?;
    Ok(frame)
}
#[derive(Serialize, Deserialize, Debug, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Preview,
    Screen,
}
#[derive(Serialize, Debug, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Failed,
}
#[derive(Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub mode: Mode,
    pub phase: Phase,
    pub current: String,
    pub frame_count: u64,
    pub decoder_runs: u64,
    pub cached_frames: usize,
    pub cache_bytes: usize,
    pub overlay_updates: u64,
    pub cpu_temp_in_frame: Option<u32>,
    pub live_dial: Option<u8>,
    pub dropped_frames: u64,
    pub reconnections: u64,
    pub side_margin: Option<usize>,
    pub measured_fps: f64,
    pub error: Option<String>,
}
#[derive(Default)]
struct View {
    state: Status,
    last: Option<(u64, Arc<Vec<u8>>)>,
    active_profile: Option<Profile>,
    revision: u64,
    export_temp: Option<u32>,
    exercise_reconnect: bool,
}
struct Job {
    cancel: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
#[derive(Default)]
pub struct Player {
    slot: Mutex<Option<Job>>,
    view: Arc<Mutex<View>>,
}
struct Usb {
    dev: Box<dyn ScreenDevice>,
}
#[derive(Default)]
struct Recovery {
    identity: Option<(String, String)>,
    failures: std::collections::VecDeque<Instant>,
    pending: bool,
}
impl Recovery {
    fn accept(&mut self, id: &str, edid: &str) -> Result<(), String> {
        if id.is_empty() || edid.is_empty() {
            return Err("设备标识不完整，已停止播放".into());
        }
        match &self.identity {
            Some((a, b)) if a != id || b != edid => {
                Err("重连时屏幕标识改变，请重新确认设备".into())
            }
            None => {
                self.identity = Some((id.to_string(), edid.to_string()));
                Ok(())
            }
            _ => Ok(()),
        }
    }
    fn retry(&mut self, now: Instant) -> Option<Duration> {
        self.failures
            .retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(90));
        if self.failures.len() >= 3 {
            return None;
        }
        let delay = Duration::from_millis(300 << self.failures.len());
        self.failures.push_back(now);
        self.pending = true;
        Some(delay)
    }
}
impl Drop for Usb {
    fn drop(&mut self) {
        self.dev.close();
    }
}
pub(crate) fn check_owner() -> Result<(), String> {
    let others = device::competitors();
    if !others.is_empty() {
        return Err(format!(
            "请先从托盘退出 {}，再向屏幕播放。当前可用桌面预览。",
            others.join("、")
        ));
    }
    Ok(())
}
fn open_usb(p: Panel, first: &[u8], recovery: &mut Recovery) -> Result<Usb, String> {
    use mythcool_device_core::windows::{enumerate_hid, PowerSession};
    check_owner()?;
    let all = enumerate_hid().map_err(|e| e.to_string())?;
    let matching = all
        .iter()
        .filter(|c| c.spec.kind == p.kind() && c.stream_supported)
        .collect::<Vec<_>>();
    let d = match matching.as_slice() {
        [dev] => *dev,
        [] => return Err(format!("{} 离线或未通过识别", p.name())),
        _ => return Err("同型号设备重复，请断开多余屏幕".into()),
    };
    recovery.accept(&d.id, &d.fingerprint)?;
    let mut power = PowerSession::open(&d.id)?;
    if !power.enabled()? {
        return Err("屏幕已关，请先开屏".into());
    }
    let mut usb = Usb {
        dev: mythcool_device_core::open_candidate(d, Arc::new(Noop)).map_err(|e| e.to_string())?,
    };
    let spec = usb.dev.spec();
    if !usb.dev.is_timing_verified()
        || spec.kind != p.kind()
        || first.len() != spec.stream_w as usize * spec.stream_h as usize * 3
    {
        return Err("设备与视频格式不一致".into());
    }
    if let Err(e) = usb.dev.arm().and_then(|_| usb.dev.push_frame(first)) {
        usb.dev.abort_arm();
        drop(usb);
        let recovered = power.set_panel_power(p.kind(), true);
        return Err(format!(
            "启动显示失败，{e}。原电源状态{}",
            if recovered.is_ok() {
                "已恢复"
            } else {
                "恢复失败，请手动开屏"
            }
        ));
    }
    Ok(usb)
}
struct Playback {
    panel: Panel,
    mode: Mode,
    cfg: Profile,
    base: PathBuf,
    files: Vec<PathBuf>,
    cycle_period: Option<usize>,
    areas: Vec<VideoArea>,
    first: usize,
    hub: Arc<Hub>,
    metrics: Gauge,
    view: Arc<Mutex<View>>,
    cancel: Arc<AtomicBool>,
}
impl Playback {
    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    fn paused(&self) -> bool {
        self.mode == Mode::Screen && self.hub.suspended(self.panel)
    }
    fn go(&self) -> Result<(), String> {
        let p = self.panel;
        let (w, h) = p.size();
        let screen = self.mode == Mode::Screen;
        let mut output = if screen && p == Panel::Large {
            vec![0u8; w * h * 3]
        } else {
            Vec::new()
        };
        let mut usb: Option<Usb> = None;
        let mut recovery = Recovery::default();
        let mut overlay = Overlay::new(p);
        let mut layer = self.cfg.clone();
        let mut revision = 0;
        let mut idx = self.first;
        let interval = Duration::from_secs_f64(1.0 / self.cfg.fps as f64);
        let mut next_at = Instant::now();
        let mut sample_at = next_at;
        let mut sent = 0;
        let mut last_preview = None;
        let mut check_at = Instant::now();
        while !self.stopped() {
            if self.paused() {
                usb.take();
                recovery.pending = false;
                {
                    let mut v = guard(&self.view);
                    v.state.phase = Phase::Paused;
                    v.state.cached_frames = 0;
                    v.state.cache_bytes = 0;
                    v.state.cpu_temp_in_frame = None;
                    v.state.measured_fps = 0.;
                }
                while self.paused() && !self.stopped() {
                    thread::sleep(Duration::from_millis(80));
                }
                sample_at = Instant::now();
                sent = 0;
                next_at = sample_at;
                continue;
            }
            {
                let mut v = guard(&self.view);
                v.state.current = self.cfg.playlist[idx].clone();
                v.state.live_dial =
                    render::painter::active(&self.cfg, p, &self.cfg.playlist[idx]).then_some(31);
                v.state.phase = Phase::Loading;
                v.state.decoder_runs += 1;
                v.state.cached_frames = 0;
                v.state.cache_bytes = 0;
                v.state.side_margin = self.areas[idx].margin();
            }
            overlay.set_area(self.areas[idx]);
            let painter = render::painter::active(&self.cfg, p, &self.cfg.playlist[idx]);
            overlay.set_painter(painter);
            let repeat = self.cfg.loop_one || self.files.len() == 1;
            let mut cycle = self.cycle_period.and_then(cycle::Cycle::new);
            let mut spare = Vec::new();
            let mut decoder = Some(Decoder::start(
                &self.base,
                &self.files[idx],
                p,
                &self.cfg,
                repeat,
                0.,
                painter,
            )?);
            loop {
                let mut frame = if let Some(input) = decoder.as_mut() {
                    let Some(frame) = input.next(|| self.stopped() || self.paused())? else {
                        break;
                    };
                    // Capture the source before any clock, sensor or USB transformation.
                    if let Some(candidate) = cycle.as_mut() {
                        match candidate.observe(&frame) {
                            cycle::Observation::Learning => {}
                            cycle::Observation::Reject => cycle = None,
                            cycle::Observation::Confirmed => {
                                let (frames, bytes) = candidate.stats();
                                drop(decoder.take());
                                let mut v = guard(&self.view);
                                v.state.cached_frames = frames;
                                v.state.cache_bytes = bytes;
                            }
                        }
                    }
                    frame
                } else {
                    cycle.as_mut().ok_or("播放源已停止")?.next_into(&mut spare);
                    std::mem::take(&mut spare)
                };
                if self.stopped() || self.paused() {
                    break;
                }
                if screen && check_at.elapsed() >= Duration::from_secs(3) {
                    check_owner()?;
                    check_at = Instant::now();
                }
                let metric = guard(&self.metrics).clone();
                {
                    let v = guard(&self.view);
                    if revision != v.revision {
                        if let Some(current) = &v.active_profile {
                            layer.copy_overlay_from(current);
                        }
                        revision = v.revision;
                    }
                }
                overlay.apply(&layer, &metric, &mut frame)?;
                if screen {
                    let packet = if p == Panel::Large {
                        render::rotate_large(&frame, &mut output, w, h);
                        output.as_slice()
                    } else {
                        frame.as_slice()
                    };
                    let io = self.hub.transfer.acquire(20000)?;
                    if self.stopped() || self.paused() {
                        break;
                    }
                    if let Some(ref mut dev) = usb {
                        let exercise = std::mem::take(&mut guard(&self.view).exercise_reconnect);
                        let transfer = if exercise {
                            Err("实屏自检主动释放会话，未写入损坏数据".into())
                        } else {
                            dev.dev.push_frame(packet)
                        };
                        if let Err(error) = transfer {
                            // A partial packet cannot be resumed or counted. Close the endpoint
                            // and revalidate identity, physical power and the pause gate before arm.
                            usb.take();
                            drop(io);
                            if self.stopped() || self.paused() {
                                break;
                            }
                            let delay = recovery.retry(Instant::now()).ok_or_else(|| {
                                format!("USB 在 90 秒内多次传输失败，已停止。{error}")
                            })?;
                            {
                                let mut v = guard(&self.view);
                                v.state.dropped_frames += 1;
                                v.state.phase = Phase::Loading;
                                v.state.measured_fps = 0.;
                                v.state.cpu_temp_in_frame = None;
                            }
                            crate::log_event(
                                "player",
                                &json!({"screen":p,"event":"transfer-interrupted","test":exercise,"reason":error,"retryMs":delay.as_millis()}),
                            );
                            let began = Instant::now();
                            while began.elapsed() < delay && !self.stopped() && !self.paused() {
                                thread::sleep(Duration::from_millis(25));
                            }
                            continue;
                        }
                    } else {
                        usb = Some(open_usb(p, packet, &mut recovery)?);
                        if recovery.pending {
                            recovery.pending = false;
                            guard(&self.view).state.reconnections += 1;
                            crate::log_event(
                                "player",
                                &json!({"screen":p,"event":"transfer-resumed"}),
                            );
                        }
                        sample_at = Instant::now();
                        sent = 0;
                        next_at = sample_at;
                        self.hub.notify();
                    }
                }
                sent += 1;
                {
                    let mut view = guard(&self.view);
                    view.state.frame_count += 1;
                    view.state.overlay_updates = revision;
                    view.state.cpu_temp_in_frame = if painter
                        || layer.metrics.contains(&render::Metric::CpuTemp)
                            && !matches!(layer.style, render::Style::None | render::Style::Clock)
                            && (self.areas[idx].margin().is_none() || self.areas[idx].room())
                    {
                        metric.cpu_temp
                    } else {
                        None
                    };
                    view.state.phase = Phase::Playing;
                    let now = Instant::now();
                    if last_preview
                        .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(150))
                    {
                        let seq = view.state.frame_count;
                        let old = view.last.replace((seq, Arc::new(frame)));
                        if decoder.is_none() {
                            spare = old
                                .and_then(|(_, bytes)| Arc::try_unwrap(bytes).ok())
                                .unwrap_or_default();
                        }
                        view.export_temp = view.state.cpu_temp_in_frame;
                        last_preview = Some(now);
                    } else if decoder.is_none() {
                        spare = frame;
                    }
                    let dt = now.duration_since(sample_at).as_secs_f64();
                    if dt >= 1.0 {
                        view.state.measured_fps = (sent as f64 * 10. / dt).round() / 10.;
                        sent = 0;
                        sample_at = now;
                    }
                }
                next_at += interval;
                if next_at < Instant::now() {
                    next_at = Instant::now();
                }
                while !self.stopped() && !self.paused() {
                    let wait = next_at.saturating_duration_since(Instant::now());
                    if wait.is_zero() {
                        break;
                    }
                    thread::sleep(wait.min(Duration::from_millis(25)));
                }
            }
            if self.stopped() {
                break;
            }
            if !self.paused() && !repeat {
                idx = (idx + 1) % self.files.len();
            }
        }
        Ok(())
    }
}
impl Player {
    /// Return true if the video track, timing and queue are unchanged. Never restart
    /// a decoder or touch the USB handle just to modify the display layer.
    pub fn update_overlay(&self, profile: &Profile) -> Result<bool, String> {
        profile.validate()?;
        let mut v = guard(&self.view);
        if !matches!(
            v.state.phase,
            Phase::Playing | Phase::Paused | Phase::Loading
        ) {
            return Ok(false);
        }
        let Some(active) = v.active_profile.as_mut() else {
            return Ok(false);
        };
        let same = active.same_playback(profile);
        if active != profile {
            active.copy_overlay_from(profile);
            v.revision = v.revision.wrapping_add(1);
        }
        Ok(same)
    }
    pub fn status(&self) -> Status {
        guard(&self.view).state.clone()
    }
    // This exports a frame accepted by the device transport, never the Windows desktop.
    pub fn export_output(&self, p: Panel, dir: &Path) -> Result<serde_json::Value, String> {
        let (seq, frame, temp, id) = {
            let view = guard(&self.view);
            if view.state.mode != Mode::Screen || view.state.phase != Phase::Playing {
                return Err("这块屏幕当前没有播放".into());
            }
            let (seq, frame) = view.last.clone().ok_or("暂无输出帧")?;
            (seq, frame, view.export_temp, view.state.current.clone())
        };
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}-live.png", p.name()));
        std::fs::write(&path, render::png(p, &frame)?).map_err(|e| e.to_string())?;
        Ok(json!({"model":p.name(),"path":path,"frame":seq,"cpuTemp":temp,"media":id}))
    }
    pub fn frame(&self, p: Panel, prev: u64) -> Result<Option<Vec<u8>>, String> {
        let saved = guard(&self.view).last.clone();
        let Some((seq, frame)) = saved else {
            return Ok(None);
        };
        if prev == seq {
            return Ok(None);
        }
        Ok(Some(render::screen_pixels(p, seq, &frame)?))
    }
    pub fn start(
        &self,
        p: Panel,
        cfg: Profile,
        mode: Mode,
        first: usize,
        library: &Catalog,
        hub: Arc<Hub>,
        metrics: Gauge,
    ) -> Result<(), String> {
        cfg.check_for(library, p)?;
        if cfg.playlist.is_empty() || first >= cfg.playlist.len() {
            return Err("请先选择播放素材".into());
        }
        if mode == Mode::Screen {
            check_owner()?;
            if hub.suspended(p) {
                return Err("屏幕已暂停，请先开屏".into());
            }
        }
        let files = cfg
            .playlist
            .iter()
            .map(|id| library.playback_file(id, p, cfg.screen_video()))
            .collect::<Result<Vec<_>, _>>()?;
        let areas = cfg
            .playlist
            .iter()
            .map(|id| VideoArea::for_item(library, p, &cfg, id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut slot = guard(&self.slot);
        slot.take();
        let cancel = Arc::new(AtomicBool::new(false));
        *guard(&self.view) = View {
            state: Status {
                mode,
                phase: Phase::Loading,
                current: cfg.playlist[first].clone(),
                ..Default::default()
            },
            last: None,
            active_profile: Some(cfg.clone()),
            revision: 0,
            export_temp: None,
            exercise_reconnect: false,
        };
        let play = Playback {
            panel: p,
            mode,
            cycle_period: cycle::period(library, p, &cfg, first),
            cfg,
            base: library.base.clone(),
            files,
            areas,
            first,
            hub,
            metrics,
            view: self.view.clone(),
            cancel: cancel.clone(),
        };
        let worker = thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play.go()))
                .unwrap_or_else(|_| Err("播放线程意外结束".into()));
            let mut view = guard(&play.view);
            if let Err(e) = result {
                crate::log_event("player", &json!({"screen":p,"message":e}));
                view.state.phase = Phase::Failed;
                view.state.cpu_temp_in_frame = None;
                view.state.error = Some(e);
            } else {
                view.state.phase = Phase::Idle;
            }
            view.state.measured_fps = 0.;
            view.state.cached_frames = 0;
            view.state.cache_bytes = 0;
        });
        *slot = Some(Job {
            thread: Some(worker),
            cancel,
        });
        Ok(())
    }
    pub fn stop(&self) {
        let mut slot = guard(&self.slot);
        slot.take();
        *guard(&self.view) = View::default();
    }
}
/// Explicit physical loop test. Never used by desktop self-tests, timers, or on login.
/// Run one copy at a time, leave saved playlists untouched, and close both outputs on error.
pub fn display_test(panel: Option<Panel>, cpu: bool) -> Result<serde_json::Value, String> {
    use render::{Metric, Style};
    let instance = device::Lock::new("window")?;
    let _single = instance
        .acquire(0)
        .map_err(|_| "请先退出托盘控制台再运行实屏测试")?;
    check_owner()?;
    let base = crate::root()?;
    let c = Catalog::load(&base)?;
    let settings = render::Settings::load(&c)?;
    let hub = Arc::new(Hub::new()?);
    let panels: Vec<_> = device::PANELS
        .into_iter()
        .filter(|&p| panel.is_none_or(|x| p == x))
        .collect();
    for &p in &panels {
        let report = device::run(&hub, "probe", Some(p));
        if !report.ok
            || hub.suspended(p)
            || !report
                .panels
                .iter()
                .any(|d| d.model == p.name() && d.enabled == Some(true))
        {
            return Err(format!("{} 当前不可用，请检查连接与开屏状态", p.name()));
        }
    }
    let ids: Vec<_> = c
        .rows()
        .filter(|item| panels.iter().all(|&p| c.cut(p, &item.id).is_some()))
        .map(|item| item.id.clone())
        .collect();
    let mut cpu_control = crate::cpu_sensor::Controller::default();
    if cpu {
        cpu_control.start(&base)?
    }
    let result = (|| -> Result<serde_json::Value, String> {
        let mut monitor = crate::sensors::Monitor::new();
        let gauge = Arc::new(Mutex::new(monitor.read()));
        let players = [Player::default(), Player::default()];
        let mut rounds = vec![];
        let mut samples = vec![];
        let mut updated = Instant::now();
        let dir = base.join("data/previews");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for round in 0..=ids.len() {
            let saved = round == ids.len();
            let mut current = settings.clone();
            for &p in &panels {
                let profile = current.get_mut(p);
                if !saved {
                    profile.playlist = vec![ids[round].clone()];
                    profile.video_version = render::VideoVersion::Screen;
                    profile.rotation = 0;
                    profile.fit = render::Fit::Cover;
                    profile.fps = 12;
                    profile.style = Style::None;
                } else if profile.playlist.is_empty() {
                    return Err(format!("{} 没有已保存的播放项", p.name()));
                }
                profile.loop_one = true;
                players[p.index()].start(
                    p,
                    profile.clone(),
                    Mode::Screen,
                    0,
                    &c,
                    hub.clone(),
                    gauge.clone(),
                )?;
            }
            let began = Instant::now();
            let mut phase = 0u64;
            let mut marks = [0u64; 2];
            loop {
                if updated.elapsed() >= Duration::from_millis(950) {
                    let metrics = monitor.read();
                    if cpu && (metrics.cpu_temp.is_none() || !metrics.cpu_reader_owned) {
                        return Err("CPU 采集意外中断".into());
                    }
                    samples.push(json!({"at":metrics.cpu_temp_at,"temperature":metrics.cpu_temp_exact,"source":metrics.cpu_temp_source}));
                    *guard(&gauge) = metrics;
                    updated = Instant::now();
                }
                let mut ready = true;
                for &p in &panels {
                    let s = players[p.index()].status();
                    if let Some(e) = s.error {
                        return Err(format!("{} {e}", p.name()));
                    }
                    if s.phase == Phase::Paused {
                        return Err("定时或手动关屏已暂停测试".into());
                    }
                    if s.decoder_runs > 1 {
                        return Err("切换浮窗后解码器被重启".into());
                    }
                    ready &= s.frame_count >= marks[p.index()] + 3 && s.overlay_updates >= phase;
                    if phase >= 4 {
                        ready &= s.measured_fps > 0. && s.frame_count >= 18;
                        if saved {
                            ready &= s.reconnections > 0
                                && !guard(&players[p.index()].view).exercise_reconnect;
                        }
                    }
                }
                if began.elapsed() > Duration::from_secs(if saved { 45 } else { 30 }) {
                    return Err(format!("第 {} 项实屏传输超时", round + 1));
                }
                if ready {
                    if phase == 4 {
                        break;
                    }
                    for &p in &panels {
                        let player = &players[p.index()];
                        marks[p.index()] = player.status().frame_count;
                        let mut profile = current.get(p).clone();
                        if phase < 3 {
                            profile.style =
                                [Style::Dashboard, Style::Meters, Style::Rings][phase as usize];
                            profile.metrics = Metric::ALL.to_vec();
                            profile.float_scale = 70 + phase as u8 * 10;
                        }
                        if !player.update_overlay(&profile)? {
                            return Err("实屏浮窗修改未生效".into());
                        }
                        if saved && phase == 1 {
                            // Exercise the retry branch on the last item without sending malformed data.
                            guard(&player.view).exercise_reconnect = true;
                        }
                    }
                    phase += 1;
                }
                thread::sleep(Duration::from_millis(30));
            }
            for &p in &panels {
                let player = &players[p.index()];
                let s = player.status();
                if let Some(e) = &s.error {
                    return Err(e.clone());
                }
                if s.phase != Phase::Playing
                    || s.current != current.get(p).playlist[0]
                    || s.decoder_runs != 1
                    || s.overlay_updates != 4
                {
                    return Err(format!("{} 输出状态异常", p.name()));
                }
                if saved {
                    let (_, frame) = guard(&player.view).last.clone().ok_or("没有实际发送帧")?;
                    std::fs::write(
                        dir.join(format!("{}-output.png", p.name())),
                        render::png(p, &frame)?,
                    )
                    .map_err(|e| e.to_string())?;
                }
                rounds.push(json!({"round":round+1,"saved":saved,"panel":p.name(),"status":s}));
                player.stop();
                if player.status().phase != Phase::Idle {
                    return Err("播放器未完全退出".into());
                }
            }
        }
        Ok(
            json!({"ok":true,"rounds":rounds,"samples":samples,"movies":ids.len(),"panels":panels,"cpuRequested":cpu}),
        )
    })();
    cpu_control.stop()?;
    result
}
#[cfg(test)]
mod retry_tests {
    use super::*;
    #[test]
    fn device_changes_do_not_resume() {
        let mut r = Recovery::default();
        assert!(r.accept("", "edid").is_err());
        assert!(r.accept("hid", "").is_err());
        r.accept("hid", "edid").unwrap();
        r.accept("hid", "edid").unwrap();
        assert!(r.accept("other", "edid").is_err());
        assert!(r.accept("hid", "different").is_err());
    }
    #[test]
    fn transient_write_recovery_has_a_budget() {
        let mut r = Recovery::default();
        let now = Instant::now();
        for delay in [300, 600, 1200] {
            assert_eq!(r.retry(now), Some(Duration::from_millis(delay)));
        }
        assert!(r.pending);
        assert!(r.retry(now + Duration::from_secs(89)).is_none());
        assert_eq!(
            r.retry(now + Duration::from_secs(90)),
            Some(Duration::from_millis(300))
        );
    }
}
fn verify_video_layers(
    c: &Catalog,
    dir: &Path,
    metrics: Gauge,
    hub: Arc<Hub>,
) -> Result<serde_json::Value, String> {
    use render::{Dock, Fit, Metric, Style};
    let panel = Panel::Large;
    let (w, h) = panel.size();
    let mut checked = vec![];
    let mut first = None;
    let mut total = 0;
    let snapshot = guard(&metrics).clone();
    let mut layer = Overlay::new(panel);
    for item in c.rows().filter(|a| {
        a.available(panel)
            && (c.cut(panel, &a.id).is_some() || (a.video() && a.source["origin"]=="official-cdn")
                || (a.group != "本地导入" && media::ext(Path::new(&a.file)) == "gif"))
    }) {
        let adapted = c.cut(panel, &item.id).is_some() || item.video() && item.source["origin"]=="official-cdn";
        let mut cfg = Profile {
            playlist: vec![item.id.clone()],
            fit: if adapted { Fit::Cover } else { Fit::Contain },
            style: Style::None,
            accent: render::Accent::Blue,
            ..Profile::default()
        };
        let area = VideoArea::for_item(c, panel, &cfg, &item.id)?;
        let margin = area.margin().ok_or("没有保护视频区域")?;
        if adapted && first.is_none() {
            first = Some(item.id.clone());
        }
        let original = preview(c, panel, &cfg, &item.id, &snapshot)?;
        layer.set_area(area);
        let mut modes = 0;
        for (style, side, scale, n) in [
            (Style::Dashboard, Dock::Both, 85, 14),
            (Style::Strip, Dock::Both, 70, 8),
            (Style::Meters, Dock::Left, 115, 14),
            (Style::Rings, Dock::Right, 95, 14),
            (Style::Clock, Dock::Left, 100, 4),
        ] {
            cfg.style = style;
            cfg.float_dock = side;
            cfg.float_scale = scale;
            cfg.metrics = Metric::ALL[..n].to_vec();
            let mut frame = original.clone();
            layer.apply(&cfg, &snapshot, &mut frame)?;
            let mut changed = [false; 2];
            for (base, row) in original.chunks_exact(3 * w).zip(frame.chunks_exact(3 * w)) {
                let x = margin * 3;
                let x2 = 3 * w - x;
                if base[x..x2] != row[x..x2] {
                    return Err(format!("{} 主画面发生变化", item.name));
                }
                changed[0] |= base[..x] != row[..x];
                changed[1] |= base[x2..] != row[x2..];
            }
            if changed
                != [
                    area.room() && side != Dock::Right,
                    area.room() && side != Dock::Left,
                ]
            {
                return Err(format!("{} 浮窗位置异常", item.name));
            }
            if style == Style::Dashboard && area.room() {
                let mut before = vec![0; original.len()];
                let mut after = before.clone();
                render::rotate_large(&original, &mut before, w, h);
                render::rotate_large(&frame, &mut after, w, h);
                let main = (margin * 3 * h)..((w - margin) * 3 * h);
                if before[main.clone()] != after[main] {
                    return Err("竖屏输出改变了视频像素".into());
                }
                std::fs::write(
                    dir.join(format!("MCVKC03-float-{}.png", item.id)),
                    render::png(panel, &frame)?,
                )
                .map_err(|e| e.to_string())?;
                std::fs::write(
                    dir.join(format!("MCVKC03-video-{}.png", item.id)),
                    render::png(panel, &original)?,
                )
                .map_err(|e| e.to_string())?;
            }
            modes += 1;
            total += 1;
        }
        checked.push(
            json!({"id":item.id,"movie":adapted,"margin":margin,"room":area.room(),"styles":modes}),
        );
    }
    let Some(id) = first else {
        return Ok(json!({"checks":total,"clips":checked,"continuous":null}));
    };
    let mut config = Profile {
        playlist: vec![id],
        style: Style::None,
        ..Profile::default()
    };
    let player = Player::default();
    player.start(panel, config.clone(), Mode::Preview, 0, c, hub, metrics)?;
    let wait = |count: u64, changes: u64| -> Result<Status, String> {
        let start = Instant::now();
        loop {
            let state = player.status();
            if let Some(e) = state.error {
                return Err(e);
            }
            if state.frame_count >= count && state.overlay_updates >= changes {
                return Ok(state);
            }
            if start.elapsed() > Duration::from_secs(6) {
                return Err("实时浮窗测试超时".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    };
    let mut status = wait(3, 0)?;
    for (i, style) in [Style::Dashboard, Style::Strip, Style::Rings, Style::None]
        .into_iter()
        .enumerate()
    {
        config.style = style;
        config.metrics = Metric::ALL.to_vec();
        config.float_scale = 70 + i as u8 * 10;
        if !player.update_overlay(&config)? {
            return Err("浮窗误触发了视频重载".into());
        }
        status = wait(status.frame_count + 2, i as u64 + 1)?;
        if status.decoder_runs != 1 || status.current != config.playlist[0] {
            return Err("解码器被重启".into());
        }
    }
    player.stop();
    Ok(
        json!({"checks":total,"clips":checked,"continuous":true,"updates":status.overlay_updates,"decoders":status.decoder_runs,"frames":status.frame_count,"protectedPixelsChanged":0}),
    )
}
pub fn preview_painter(c: &Catalog) -> Result<serde_json::Value, String> {
    let p = Panel::Large;
    let id = render::painter::BACKGROUND;
    let mut cfg = render::Settings::load(c)?.large;
    cfg.painter = true;
    cfg.playlist = vec![id.to_owned()];
    cfg.rotation = 0;
    cfg.fps = 12;
    let source = c.file(id)?;
    let metrics = crate::sensors::snapshot();
    let dir = c.base.join("data/previews");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut decoder = Decoder::start(&c.base, &source, p, &cfg, true, 0., true)?;
    let mut overlay = Overlay::new(p);
    overlay.set_painter(true);
    let mut motion = std::collections::HashSet::new();
    for n in 0..60 {
        let mut frame = decoder.next(|| false)?.ok_or("梵高表盘的动画提前停止")?;
        let mut actor = Vec::with_capacity(160 * 245 * 3);
        for row in frame.chunks_exact(960 * 3).skip(108).take(240) {
            actor.extend_from_slice(&row[10 * 3..152 * 3]);
        }
        motion.insert(media::sha(&actor));
        if n == 0 || n == 11 || n == 59 {
            overlay.apply(&cfg, &metrics, &mut frame)?;
            std::fs::write(
                dir.join(format!("MCVKC03-dial31-{n}.png")),
                render::png(p, &frame)?,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    if motion.len() < 2 {
        return Err("梵高表盘角色没有动，请检查原始动图".into());
    }
    Ok(
        json!({"ok":true,"dial":31,"size":[960,360],"fps":cfg.fps,"frames":60,"actorFrames":motion.len(),"cpuTemp":metrics.cpu_temp_exact,"clockMHz":metrics.cpu_clock,"gpuTemp":metrics.gpu_temp,"usbWrites":0}),
    )
}
// Exercise the same decoder/loop boundary offline, with a separate reference for two full repeats.
fn check_cycles(c: &Catalog, settings: &render::Settings) -> Result<serde_json::Value, String> {
    let mut verified = Vec::new();
    for (p, id) in [
        (Panel::Small, "b5e7a682ddcad060"),
        (Panel::Large, render::painter::BACKGROUND),
    ] {
        if c.get(id).is_err() || (p == Panel::Small && c.cut(p, id).is_none()) {
            continue;
        }
        let mut cfg = settings.get(p).clone();
        cfg.playlist = vec![id.to_owned()];
        cfg.fps = 12;
        cfg.rotation = 0;
        cfg.painter = p == Panel::Large;
        cfg.video_version = render::VideoVersion::Screen;
        let src = c.playback_file(id, p, true)?;
        let Some(period) = cycle::period(c, p, &cfg, 0) else {
            continue;
        };
        let Some(mut sample) = cycle::Cycle::new(period) else {
            continue;
        };
        let mut decoder = Decoder::start(&c.base, &src, p, &cfg, true, 0., cfg.painter)?;
        let mut result = Vec::new();
        let mut complete = true;
        for index in 0..period * 4 {
            let frame = decoder.next(|| false)?.ok_or("循环核验提前结束")?;
            if index < period * 2 {
                let obs = sample.observe(&frame);
                if obs == cycle::Observation::Reject {
                    complete = false;
                    break;
                }
                if (obs == cycle::Observation::Confirmed) != (index + 1 == period * 2) {
                    return Err("循环边界不匹配".into());
                }
            } else {
                sample.next_into(&mut result);
                if frame != result {
                    return Err(format!("{} 第 {} 帧与解码输出不一致", p.name(), index + 1));
                }
                result.fill(0); // A write in the composed frame must never affect a later cycle.
            }
        }
        verified.push(json!({"model":p.name(),"identical":complete,"frames":period,"bytes":sample.stats().1,"compared":if complete{period*2}else{0}}));
    }
    Ok(json!(verified))
}
pub fn selftest(c: &Catalog) -> Result<serde_json::Value, String> {
    let count = c.check()?;
    if count == 0 {
        return Err("没有可供验证的素材".into());
    }
    let metrics = Arc::new(Mutex::new(crate::sensors::snapshot()));
    let settings = render::Settings::load(c)?;
    let dir = c.base.join("data/previews");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let hub = Arc::new(Hub::new()?);
    let mut tested = 0;
    let mut verified_cuts = [0usize; 2];
    let mut formats = std::collections::HashSet::new();
    for p in device::PANELS {
        let profile = settings.get(p);
        for (index, r) in c.rows().filter(|r| r.available(p)).enumerate() {
            if r.video() && r.source["origin"] == "official-cdn" {
                if (r.width as usize,r.height as usize)!=p.size() || r.fps!=Some(12.0) {
                    return Err("下载的视频与目标屏幕不匹配".into());
                }
                verified_cuts[p.index()] += 1;
            }
            let ext = media::ext(&c.file(&r.id)?);
            formats.insert((p.index(), ext));
            let mut cfg = profile.clone();
            cfg.playlist = vec![r.id.clone()];
            cfg.video_version = render::VideoVersion::Screen;
            if let Some(cut) = c.cut(p, &r.id) {
                let path = c.playback_file(&r.id, p, true)?;
                if media::digest(&path)? != cut.sha256
                    || path == c.file(&r.id)?
                    || (cut.width, cut.height) != p.size()
                {
                    return Err("屏幕专用视频选择错误".into());
                }
                c.panel_thumb(&r.id, Some(p))?;
                verified_cuts[p.index()] += 1;
            }
            let bgr = preview(c, p, &cfg, &r.id, &guard(&metrics))
                .map_err(|e| format!("{} / {} 预览失败，{e}", p.name(), r.name))?;
            let (w, h) = p.size();
            if bgr.len() != w * h * 3 {
                return Err("预览帧尺寸错误".into());
            }
            if index == 0 {
                std::fs::write(dir.join(format!("{}.png", p.name())), render::png(p, &bgr)?)
                    .map_err(|e| e.to_string())?;
            }
            tested += 1;
        }
    }
    let video_layers = verify_video_layers(c, &dir, metrics.clone(), hub.clone())?;
    let gallery = crate::gallery::get(&c.base);
    let packs = media::json_read::<serde_json::Value>(&c.base.join("media/presets.json"))?;
    let layouts = crate::presets::compositions(c, &packs);
    for (number, cfg) in &layouts {
        for p in device::PANELS {
            let bgr = preview(c, p, cfg, &cfg.playlist[0], &guard(&metrics))?;
            let name = format!("{}-layout-{number}.png", p.name());
            std::fs::write(dir.join(name), render::png(p, &bgr)?).map_err(|e| e.to_string())?;
        }
    }
    let mut images = 0;
    if let Some(views) = gallery["views"].as_array() {
        for v in views {
            let dial = v["dial"].as_u64().ok_or("预览编号无效")? as u32;
            for kind in v["images"].as_object().ok_or("预览目录错误")?.keys() {
                crate::gallery::image(&c.base, dial, kind)?;
                images += 1;
            }
        }
    }
    let mut players = vec![];
    let mut playlists: [Vec<String>; 2] = Default::default();
    for p in device::PANELS {
        let picture = c.rows().find(|r| r.available(p) && media::still(Path::new(&r.file)));
        let clip = c
            .rows()
            .find(|r| r.available(p) && !media::still(Path::new(&r.file)));
        let playlist = &mut playlists[p.index()];
        playlist.extend(picture.into_iter().chain(clip).map(|r| r.id.clone()));
        if playlist.is_empty() {
            continue;
        }
        let mut cfg = settings.get(p).clone();
        cfg.playlist = playlist.clone();
        cfg.picture_seconds = 1;
        cfg.loop_one = false;
        cfg.fps = 12;
        let pl = Player::default();
        pl.start(p, cfg, Mode::Preview, 0, c, hub.clone(), metrics.clone())?;
        players.push((p, pl));
    }
    let begin = Instant::now();
    let mut transitioned = [false; 2];
    loop {
        let mut ready = true;
        for (panel, pl) in players.iter() {
            let i = panel.index();
            let playlist = &playlists[i];
            let status = pl.status();
            if let Some(e) = status.error {
                return Err(e);
            }
            if playlist.len() > 1 && status.current == playlist[1] && status.phase == Phase::Playing
            {
                transitioned[i] = true
            }
            ready &= status.frame_count >= 6 && (playlist.len() == 1 || transitioned[i]);
        }
        if ready {
            break;
        }
        if begin.elapsed() > Duration::from_secs(15) {
            return Err("双路预览或列表切换未在时限内完成".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let mut frames = vec![];
    for (panel, player) in players {
        let i = panel.index();
        let result = player.status();
        if player.frame(device::PANELS[i], 0)?.is_none() {
            return Err("没有收到可用的预览帧".into());
        }
        player.stop();
        if player.status().phase != Phase::Idle || player.frame(device::PANELS[i], 0)?.is_some() {
            return Err("停止后状态异常".into());
        }
        frames.push(result.frame_count);
    }
    Ok(
        json!({"ok":true,"assets":count,"panelVideos":{"MCVKA08":verified_cuts[0],"MCVKC03":verified_cuts[1]},"formatPreviews":formats.len(),"rendered":tested,"layoutPreviews":2*layouts.len(),"galleryImages":images,"previewFrames":frames,
  "loopChecks":check_cycles(c,&settings)?,"videoLayers":video_layers,"playlistTransitions":transitioned,"stopped":true,"usbWrites":0,"previews":dir}),
    )
}
