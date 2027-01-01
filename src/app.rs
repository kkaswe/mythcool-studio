//! Tauri boundary. The webview receives media IDs rather than arbitrary file access.
use crate::{
    device::{self, Hub, Lock, Panel},
    media::{self, Catalog},
    presets,
    render::{self, Profile, Settings},
    schedule,
    sensors::{Metrics, Monitor},
    stream::{self, guard, Gauge, Mode, Player},
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
type Shared = Arc<Studio>;
type S<'a> = State<'a, Shared>;
struct Studio {
    base: PathBuf,
    hub: Arc<Hub>,
    catalog: Mutex<Catalog>,
    official: crate::official::Session,
    settings: Mutex<Settings>,
    players: [Player; 2],
    metrics: Gauge,
    temperature: Mutex<crate::cpu_sensor::Controller>,
    other: Mutex<Vec<String>>,
    leaving: AtomicBool,
    has_tray: AtomicBool,
    opening: AtomicBool,
    parked: AtomicBool,
    desktop_frames: std::sync::atomic::AtomicU64,
    preview_lock: Mutex<()>,
    smoke: bool,
    smoke_reopen: AtomicBool,
}
impl Studio {
    fn open(hub: Arc<Hub>, smoke: bool) -> Result<Shared, String> {
        let base = crate::root()?;
        let c = Catalog::load(&base)?;
        let s = Settings::load(&c)?;
        Ok(Arc::new(Self {
            base,
            hub,
            catalog: Mutex::new(c),
            official: Default::default(),
            settings: Mutex::new(s),
            players: Default::default(),
            metrics: Arc::new(Mutex::new(Metrics::default())),
            temperature: Default::default(),
            other: Mutex::new(device::competitors()),
            leaving: AtomicBool::new(false),
            has_tray: AtomicBool::new(false),
            opening: AtomicBool::new(false),
            parked: AtomicBool::new(false),
            desktop_frames: Default::default(),
            preview_lock: Mutex::new(()),
            smoke,
            smoke_reopen: AtomicBool::new(false),
        }))
    }
    fn save(&self, p: Panel, profile: Profile) -> Result<(), String> {
        profile.check_for(&guard(&self.catalog), p)?;
        let mut settings = guard(&self.settings);
        let mut value = settings.clone();
        *value.get_mut(p) = profile;
        media::atomic(&self.base.join("data/settings.json"), &value)?;
        *settings = value;
        Ok(())
    }
    fn stop(&self) {
        let _ = self.official.control("close");
        self.leaving.store(true, Ordering::Release);
        let _ = guard(&self.temperature).stop();
        for pl in &self.players {
            pl.stop();
        }
    }
}
async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn boot(s: S<'_>) -> Value {
    let c = guard(&s.catalog);
    let settings = guard(&s.settings).clone();
    let presets = media::json_read::<Value>(&s.base.join("media/presets.json")).unwrap_or_default();
    json!({"version":env!("CARGO_PKG_VERSION"),"items":c.list(),"profiles":settings,"presets":presets,"warnings":c.warnings,"layouts":presets::compositions(&c,&presets),
        "gallery":crate::gallery::get(&s.base),"components":crate::collection::components(&s.base),
        "smoke":s.smoke,"libraryPath":s.base.join("media"),"competing":guard(&s.other).clone()})
}
#[tauri::command]
fn pulse(s: S<'_>, window: tauri::WebviewWindow) -> Value {
    let mut metrics = guard(&s.metrics).clone();
    if crate::now_ms().saturating_sub(metrics.at) > 6000 {
        metrics = Metrics::default()
    }
    let visible =
        s.smoke || (window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false));
    json!({"metrics":metrics,"visible":visible,"parked":s.parked.load(Ordering::Acquire),"competing":guard(&s.other).clone(),"changed":s.hub.changed(),
        "players":{"small":s.players[0].status(),"large":s.players[1].status()}})
}
#[tauri::command]
async fn cpu_connection(s: S<'_>, enabled: bool) -> Result<(), String> {
    if s.smoke {
        return Err("自检模式禁用硬件授权".into());
    }
    let app = s.inner().clone();
    background(move || {
        let mut ctl = guard(&app.temperature);
        if enabled && !app.leaving.load(Ordering::Acquire) {
            ctl.start(&app.base)
        } else {
            ctl.stop()
        }
    })
    .await
}
#[tauri::command]
async fn panels(s: S<'_>) -> Result<device::Report, String> {
    let hub = s.hub.clone();
    background(move || Ok(device::run(&hub, "status", None))).await
}
#[tauri::command]
async fn power(s: S<'_>, panel: Option<Panel>, on: bool) -> Result<device::Report, String> {
    if s.smoke {
        return Err("自检模式不允许写入设备".into());
    }
    let hub = s.hub.clone();
    background(move || {
        let report = device::run(&hub, if on { "on" } else { "off" }, panel);
        crate::log_event("power", &json!(&report));
        Ok(report)
    })
    .await
}
#[tauri::command]
fn thumbnail(s: S<'_>, id: String, panel: Option<Panel>) -> Result<String, String> {
    guard(&s.catalog).panel_thumb(&id, panel)
}
#[tauri::command]
async fn dial_image(s: S<'_>, dial: u32, kind: String) -> Result<String, String> {
    let base = s.base.clone();
    background(move || crate::gallery::image(&base, dial, &kind)).await
}
#[tauri::command]
async fn component_image(s: S<'_>, index: usize) -> Result<String, String> {
    let base = s.base.clone();
    background(move || crate::collection::component_image(&base, index)).await
}
#[tauri::command]
async fn save_media(s: S<'_>, panel: Panel, key: String) -> Result<Value, String> {
    if s.smoke {
        return Err("只读自检不保存文件".into());
    }
    let c = guard(&s.catalog).clone();
    background(move || crate::collection::save(&c, panel, &key)).await
}
#[tauri::command]
async fn official_catalog(s: S<'_>, panel: Panel) -> Result<Value, String> {
    let state = s.inner().clone();
    background(move || Ok(state.official.list(&Catalog::load(&state.base)?,panel))).await
}
#[tauri::command]
fn official_control(s: S<'_>, action: String) -> Result<Value, String> {
    s.official.control(&action)
}
#[tauri::command]
async fn official_collect(s: S<'_>, panel: Panel, action: String, ids: Vec<String>) -> Result<Value, String> {
    if s.smoke { return Err("自检期间不下载素材".into()) }
    let state = s.inner().clone();
    background(move || {
        let result = state.official.run(&state.base,&action,panel,&ids);
        if action=="download" && result.is_ok(){
            let lock=Lock::new("library")?;
            let _guard=lock.acquire(10000)?;
            *guard(&state.catalog)=Catalog::load(&state.base)?;
        }
        result
    }).await
}
#[tauri::command]
async fn resource_update(
    s: S<'_>,
    action: String,
    revision: String,
    ids: Vec<String>,
) -> Result<Value, String> {
    if s.smoke && action != "scan" {
        return Err("自检不下载或写入文件".into());
    }
    let state = s.inner().clone();
    background(move || match action.as_str() {
        "scan" => crate::updates::scan(&guard(&state.catalog).clone()),
        "check" | "fetch" => crate::updates::online(&state.base, &action, &revision),
        "import" => {
            let lock = Lock::new("library")?;
            let _guard = lock.acquire(10000)?;
            let mut c = Catalog::load(&state.base)?;
            let result = crate::updates::apply(&mut c, &ids);
            *guard(&state.catalog) = c;
            result
        }
        _ => Err("未知操作".into()),
    })
    .await
}
#[tauri::command]
async fn preview(s: S<'_>, panel: Panel, profile: Profile, id: String) -> Result<String, String> {
    let app = s.inner().clone();
    background(move || {
        let _guard = guard(&app.preview_lock);
        let c = guard(&app.catalog).clone();
        let metrics = guard(&app.metrics).clone();
        let frame = stream::preview(&c, panel, &profile, &id, &metrics)?;
        render::png_url(panel, &frame)
    })
    .await
}
#[tauri::command]
async fn frame(
    s: S<'_>,
    window: tauri::WebviewWindow,
    panel: Panel,
    previous: u64,
) -> Result<tauri::ipc::Response, String> {
    if s.smoke {
        // Validate the real WebView binary transport without opening either USB output.
        let (w, h) = panel.size();
        let packet = render::screen_pixels(panel, 1, &[19u8, 117, 243].repeat(w * h))?;
        return Ok(tauri::ipc::Response::new(packet));
    }
    if s.parked.load(Ordering::Acquire)
        || !window.is_visible().unwrap_or(false)
        || window.is_minimized().unwrap_or(true)
    {
        return Ok(tauri::ipc::Response::new(Vec::<u8>::new()));
    }
    let bytes = s.players[panel.index()]
        .frame(panel, previous)?
        .unwrap_or_default();
    if !bytes.is_empty() {
        s.desktop_frames.fetch_add(1, Ordering::Relaxed);
    }
    Ok(tauri::ipc::Response::new(bytes))
}
#[tauri::command]
async fn release_window(s: S<'_>, window: tauri::WebviewWindow) -> Result<(), String> {
    if s.parked.load(Ordering::Acquire)
        && (s.smoke || s.has_tray.load(Ordering::Acquire))
        && !s.leaving.load(Ordering::Acquire)
        && !window.is_visible().unwrap_or(true)
    {
        window.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
async fn play(
    s: S<'_>,
    panel: Panel,
    profile: Profile,
    mode: Mode,
    first: usize,
) -> Result<(), String> {
    let app = s.inner().clone();
    if app.smoke {
        return Err("自检模式无播放操作".into());
    }
    background(move || {
        let c = guard(&app.catalog).clone();
        profile.check_for(&c, panel)?;
        if first >= profile.playlist.len() {
            return Err("请选择有效的播放内容".into());
        }
        if mode == Mode::Screen {
            stream::check_owner()?;
            if app.hub.suspended(panel) {
                return Err("当前屏幕已暂停，请先开屏".into());
            }
        }
        app.save(panel, profile.clone())?;
        app.players[panel.index()].start(
            panel,
            profile,
            mode,
            first,
            &c,
            app.hub.clone(),
            app.metrics.clone(),
        )
    })
    .await
}
#[tauri::command]
async fn stop(s: S<'_>, panel: Panel) -> Result<(), String> {
    let app = s.inner().clone();
    background(move || {
        app.players[panel.index()].stop();
        Ok(())
    })
    .await
}
#[tauri::command]
fn save_profile(s: S<'_>, panel: Panel, profile: Profile) -> Result<bool, String> {
    if s.smoke {
        return Err("界面自检不写入设置".into());
    }
    s.save(panel, profile.clone())?;
    s.players[panel.index()].update_overlay(&profile)
}
#[tauri::command]
fn update_overlay(s: S<'_>, panel: Panel, profile: Profile) -> Result<bool, String> {
    s.players[panel.index()].update_overlay(&profile)
}
#[tauri::command]
fn video_area(s: S<'_>, panel: Panel, profile: Profile, id: String) -> Result<Value, String> {
    profile.validate()?;
    let area = render::VideoArea::for_item(&guard(&s.catalog), panel, &profile, &id)?;
    Ok(json!({"margin":area.margin(),"room":area.room()}))
}
#[tauri::command]
async fn pick_media(app: AppHandle, s: S<'_>, panel: Panel) -> Result<Value, String> {
    let state = s.inner().clone();
    background(move || {
        let Some(files) = app
            .dialog()
            .file()
            .set_title(format!(
                "导入 {} 的视频或双屏共用的图片和动图",
                panel.name()
            ))
            .add_filter("本地媒体", media::EXTENSIONS)
            .blocking_pick_files()
        else {
            return Ok(json!({"cancelled":true}));
        };
        let lock = Lock::new("library")?;
        let _guard = lock.acquire(10000)?;
        let mut catalog = Catalog::load(&state.base)?;
        let mut errors = Vec::new();
        let mut ids = Vec::new();
        let mut added = 0usize;
        if files.len() > 96 {
            return Err("每次最多导入 96 个文件".into());
        }
        for file in files {
            let path = file.into_path().map_err(|e| e.to_string())?;
            match catalog.import(&path, panel) {
                Ok((id, new)) => {
                    ids.push(id);
                    added += new as usize
                }
                Err(e) => errors.push(format!(
                    "{} · {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        let items = catalog.list();
        *guard(&state.catalog) = catalog;
        Ok(json!({"items":items,"ids":ids,"errors":errors,"added":added}))
    })
    .await
}
#[tauri::command]
async fn sync_presets(s: S<'_>) -> Result<Value, String> {
    let state = s.inner().clone();
    background(move||{
  let lock=Lock::new("library")?;let _guard=lock.acquire(10000)?;
  let mut c=Catalog::load(&state.base)?;
  let r=presets::sync(&mut c)?;let items=c.list();let layouts=presets::compositions(&c,&r);
  *guard(&state.catalog)=c;
  Ok(json!({"presets":r,"items":items,"layouts":layouts,"gallery":crate::gallery::get(&state.base)}))
 }).await
}
#[tauri::command]
async fn task_status() -> Result<Value, String> {
    background(|| Ok(schedule::view())).await
}
#[tauri::command]
async fn save_tasks(s: S<'_>, change: schedule::Change) -> Result<Value, String> {
    if s.smoke {
        return Err("自检模式不能修改定时".into());
    }
    background(move || {
        let status = schedule::access(Some(change))?;
        let v = json!({"live":true,"schedule":status,"at":crate::now_ms()});
        let _ = media::atomic(&crate::root()?.join("data/schedule.snapshot.json"), &v);
        Ok(v)
    })
    .await
}
#[tauri::command]
fn reveal(s: S<'_>, target: String) -> Result<(), String> {
    use std::process::Command;
    let arg = match target.as_str() {
        "app" => s.base.clone(),
        "media" => s.base.join("media"),
        "saved-large" => crate::collection::saved_dir(&s.base, Panel::Large),
        "saved-small" => crate::collection::saved_dir(&s.base, Panel::Small),
        "downloads-large" | "downloads-small" => {
            let panel=Panel::parse(target.trim_start_matches("downloads-"))?.ok_or("缺少目标屏幕")?;
            s.base.join("media").join(crate::official::folder(panel))
        }
        "large" | "small" => s.base.join("media").join(crate::panel_media::folder(
            Panel::parse(&target)?.ok_or("缺少目标屏幕")?,
        )),
        "data" => s.base.join("data"),
        "presets" => s.base.join("media/客户端表盘包"),
        _ => return Err("不支持该文件夹".into()),
    };
    if !arg.is_dir() {
        return Err("此文件夹还没有生成".into());
    }
    let windows = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .ok_or("系统目录缺失")?;
    Command::new(windows.join("explorer.exe"))
        .arg(arg)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
// Use only the installation directory or a known icon layout. Never run a
// registry command line, an arbitrary icon target or an uninstaller.
fn vendor_path(value: &str, icon: bool) -> Option<PathBuf> {
    use std::path::{Component, Path, Prefix};
    let raw = value.split('\0').next()?.trim();
    let raw = if icon {
        raw.rsplit_once(',')
            .filter(|(_, index)| index.trim().parse::<i32>().is_ok())
            .map_or(raw, |(file, _)| file.trim())
    } else {
        raw
    };
    let path = Path::new(raw.trim_matches('"'));
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || parts.next() != Some(Component::RootDir)
        || parts.any(|p| !matches!(p, Component::Normal(_)))
        || raw.contains(['\n', '\r'])
    {
        return None;
    }
    let dir = if !icon {
        path
    } else if path
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("MythCool.exe")
    {
        path.parent()?
    } else if path.file_name()?.to_str()?.eq_ignore_ascii_case("desk.ico")
        && path
            .parent()?
            .file_name()?
            .to_str()?
            .eq_ignore_ascii_case("res")
    {
        path.parent()?.parent()?
    } else {
        return None;
    };
    dir.file_name()?;
    Some(dir.join("MythCool.exe"))
}

fn installed_vendor() -> Option<PathBuf> {
    use winreg::{
        enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
        RegKey,
    };
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
        let Ok(app) = machine.open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Myth.Cool",
            KEY_READ | view,
        ) else {
            continue;
        };
        for (key, icon) in [("InstallLocation", false), ("DisplayIcon", true)] {
            if let Ok(value) = app.get_value::<String, _>(key) {
                if let Some(path) = vendor_path(&value, icon).filter(|p| p.is_file()) {
                    return Some(path);
                }
            }
        }
    }
    None
}

#[tauri::command]
fn show_official() -> Result<(), String> {
    use std::process::Command;
    let link = installed_vendor().ok_or("未找到官方客户端，请从开始菜单打开")?;
    Command::new(&link)
        .arg("/main")
        .current_dir(link.parent().unwrap())
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
fn ui_ready(app: AppHandle, s: S<'_>, mut report: Value) {
    if s.smoke {
        let ok = report["ok"].as_bool() == Some(true);
        if ok && !s.smoke_reopen.swap(true, Ordering::AcqRel) {
            // Exercise the same close, release and lazy recreation path without showing a UI.
            thread::spawn(move || {
                let Some(w) = app.get_webview_window("main") else {
                    app.exit(6);
                    return;
                };
                if w.is_visible().unwrap_or(true) || w.close().is_err() {
                    app.exit(6);
                    return;
                }
                drop(w);
                for _ in 0..100 {
                    thread::sleep(Duration::from_millis(50));
                    if app.get_webview_window("main").is_none()
                        && app.state::<Shared>().parked.load(Ordering::Acquire)
                    {
                        show(&app);
                        return;
                    }
                }
                app.exit(6);
            });
            return;
        }
        report["windowReopened"] = json!(ok && s.smoke_reopen.load(Ordering::Acquire));
        let _ = media::atomic(&s.base.join("data/ui-check.json"), &report);
        println!("{report}");
        app.exit(if ok { 0 } else { 1 });
    }
}
fn create_window(
    app: &AppHandle,
    base: &std::path::Path,
    smoke: bool,
) -> tauri::Result<tauri::WebviewWindow> {
    let webdata = base
        .join("data")
        .join(if smoke { "webview-check" } else { "webview" });
    tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        .data_directory(webdata)
        .build()
}
fn reveal_window(w: &tauri::WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}
fn show(app: &AppHandle) {
    let state = app.state::<Shared>().inner().clone();
    if state.leaving.load(Ordering::Acquire) {
        return;
    }
    state.parked.store(false, Ordering::Release);
    if let Some(w) = app.get_webview_window("main") {
        if !state.smoke {
            reveal_window(&w);
        }
    } else if !state.opening.swap(true, Ordering::AcqRel) {
        // WebView2 creation can block in a menu callback on Windows.
        let handle = app.clone();
        thread::spawn(move || {
            match create_window(&handle, &state.base, state.smoke) {
                Ok(w) => {
                    if !state.smoke
                        && !state.leaving.load(Ordering::Acquire)
                        && !state.parked.load(Ordering::Acquire)
                    {
                        reveal_window(&w)
                    }
                }
                Err(e) => {
                    state.parked.store(true, Ordering::Release);
                    crate::log_event(
                        "startup",
                        &json!({"ok":false,"step":"open-window","error":e.to_string()}),
                    );
                }
            }
            state.opening.store(false, Ordering::Release);
        });
    }
}
const TRAY_TITLE: &str = "MythCool Studio · 双屏控制台";
fn tray(app: &tauri::App) -> tauri::Result<()> {
    let menu_item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let open = menu_item("open", "打开双屏控制台")?;
    let on = menu_item("on", "开启在线屏幕")?;
    let off = menu_item("off", "关闭在线屏幕")?;
    let split = PredefinedMenuItem::separator(app)?;
    let exit = menu_item("exit", "退出控制台")?;
    let menu = Menu::with_items(app, &[&open, &split, &on, &off, &exit])?;
    let mut builder = TrayIconBuilder::with_id("studio")
        .tooltip(TRAY_TITLE)
        .menu(&menu)
        .show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            x @ ("on" | "off") => {
                let action = x.to_owned();
                let handle = app.clone();
                thread::spawn(move || {
                    let state = handle.state::<Shared>();
                    let r = device::run(&state.hub, &action, None);
                    crate::log_event("power", &json!(&r));
                    if !r.ok {
                        show(&handle)
                    }
                });
            }
            "exit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show(tray.app_handle())
            }
        })
        .build(app)?;
    // tray-icon 0.24 deliberately accepts a failed NIM_ADD while Explorer starts.
    // A successful NIM_MODIFY is a receipt, unlike merely owning the callback HWND.
    if let Err(e) = icon.set_tooltip(Some(TRAY_TITLE)) {
        app.remove_tray_by_id("studio");
        return Err(e);
    }
    Ok(())
}
fn request_desktop_tray(
    input: impl std::io::BufRead,
    mut output: impl std::io::Write,
) -> Result<(), String> {
    use std::io::BufRead;
    writeln!(output, "MCSTRAY1 register")
        .and_then(|_| output.flush())
        .map_err(|e| e.to_string())?;
    let mut line = String::new();
    input
        .take(64)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    if matches!(line.as_str(), "MCSTRAY1 ready\n" | "MCSTRAY1 ready\r\n") {
        Ok(())
    } else {
        Err("启动器未确认 Windows 托盘图标".into())
    }
}
fn desktop_tray() -> Result<device::TrayEvents, String> {
    if std::env::var("MYTHCOOL_SESSION_TRAY").as_deref() != Ok("1") {
        return Err("请通过启动双屏.cmd 启动桌面托盘".into());
    }
    // This single exchange finishes before WebView2 or the schedule client starts.
    let signals = device::TrayEvents::new()?;
    request_desktop_tray(std::io::stdin().lock(), std::io::stdout().lock())?;
    Ok(signals)
}
pub fn check_desktop_tray() -> Result<Value, String> {
    let signals = desktop_tray()?;
    let opened = signals.take_open();
    let quit = signals.take_quit();
    let consumed = !signals.take_open() && !signals.take_quit();
    Ok(
        json!({"ok":opened && quit && consumed,"pid":std::process::id(),"opened":opened,"quit":quit,"consumed":consumed}),
    )
}
fn initially_parked(smoke: bool, tray_only: bool, registered: bool) -> bool {
    smoke || (tray_only && registered)
}
#[derive(Default, Debug)]
struct Launch {
    smoke: bool,
    tray: bool,
    cpu: bool,
    play: Vec<Panel>,
}
fn launch_args(args: &[String]) -> Result<Launch, String> {
    let mut opts = Launch::default();
    let mut iter = args.iter();
    while let Some(a) = iter.next() {
        match a.as_str() {
            "--check-ui" if args.len() == 1 => opts.smoke = true,
            "--tray" if !opts.tray => opts.tray = true,
            "--cpu" if !opts.cpu => opts.cpu = true,
            "--play" if opts.play.is_empty() => {
                let panel = Panel::parse(iter.next().ok_or_else(crate::usage)?)?;
                opts.play = device::PANELS
                    .into_iter()
                    .filter(|&p| panel.is_none_or(|v| v == p))
                    .collect();
            }
            _ => return Err(crate::usage()),
        }
    }
    Ok(opts)
}
pub fn start(args: &[String]) -> Result<i32, String> {
    let Launch {
        smoke,
        tray: tray_only,
        cpu,
        play: initial_panels,
    } = launch_args(args)?;
    let instance = Lock::new(if smoke { "window-check" } else { "window" })?;
    let hub = Arc::new(Hub::new()?);
    let Ok(_instance) = instance.acquire(0) else {
        if !smoke {
            hub.request_show()?;
            if cpu || !initial_panels.is_empty() {
                return Err("控制台已经在运行，请在窗口内连接温度或开启播放".into());
            }
        }
        return Ok(0);
    };
    let state = Studio::open(hub, smoke)?;
    let setup = state.clone();
    let app=tauri::Builder::default()
 .plugin(tauri_plugin_dialog::init())
 .manage(state.clone())
 .invoke_handler(tauri::generate_handler![boot,pulse,cpu_connection,panels,power,thumbnail,dial_image,component_image,save_media,official_catalog,official_control,official_collect,resource_update,preview,frame,release_window,play,stop,save_profile,update_overlay,video_area,pick_media,sync_presets,task_status,save_tasks,reveal,show_official,ui_ready])
 .setup(move|app|{
  let app_handle=app.handle().clone();
  let mut desktop=None;
  let mut tray_owner="none";
  if !smoke{
   match tray(app) {
    Ok(())=>tray_owner="native",
    Err(native)=>match desktop_tray() {
      Ok(signals)=>{
        desktop=Some(signals);
        tray_owner="launcher";
        crate::log_event("startup",&json!({"ok":true,"step":"desktop-tray","nativeError":native.to_string()}));
      }
      Err(e)=>{
        let report=json!({"ok":false,"step":"create-tray","nativeError":native.to_string(),"error":e});
        crate::log_event("startup",&report);eprintln!("{report}");
      }
    }
   }
   setup.has_tray.store(tray_owner!="none",Ordering::Release);
  }
  let parked=initially_parked(smoke,tray_only,setup.has_tray.load(Ordering::Acquire));
  setup.parked.store(parked,Ordering::Release);
  if !parked {
    match create_window(&app_handle,&setup.base,smoke){
      Ok(window)=>if !smoke{reveal_window(&window)},
      Err(e)=>{
        let report=json!({"ok":false,"step":"create-window","error":e.to_string()});
        crate::log_event("startup",&report); eprintln!("{report}");app_handle.exit(4);return Ok(())
      }
    }
  }
  if !smoke {
   crate::log_event("startup",&json!({"ok":true,"tray":setup.has_tray.load(Ordering::Acquire),"trayOwner":tray_owner,"trayOnly":tray_only,"pid":std::process::id()}));
  }
  if smoke{let handle=app_handle.clone();thread::spawn(move||{thread::sleep(Duration::from_secs(40));handle.exit(5);});}
  if cpu {
    let ctl=setup.clone();
    thread::spawn(move||{
        let mut sensor=guard(&ctl.temperature);
        if ctl.leaving.load(Ordering::Acquire){return;}
        let result=sensor.start(&ctl.base);
        crate::log_event("startup",&json!({"step":"cpu","ok":result.is_ok(),"error":result.err()}));
    });
  }
  if !initial_panels.is_empty(){
    let owner=setup.clone();
    thread::spawn(move||{
        let catalog=guard(&owner.catalog).clone();
        let saved=guard(&owner.settings).clone();
        for panel in initial_panels{
            if owner.leaving.load(Ordering::Acquire){break}
            if let Err(error)=owner.players[panel.index()].start(panel,saved.get(panel).clone(),Mode::Screen,0,&catalog,owner.hub.clone(),owner.metrics.clone()){
                crate::log_event("player",&json!({"screen":panel,"message":error}));
            }
        }
    });
  }
  let read=setup.clone();
  thread::spawn(move||{
   let live=if smoke{None}else{crate::telemetry::Mapping::create()};
   let mut monitor=Monitor::new();thread::sleep(Duration::from_millis(300));let mut count=0;
   while !read.leaving.load(Ordering::Acquire){
    *guard(&read.metrics)=monitor.read();
    if let Some(ref live)=live{
        let metrics=guard(&read.metrics).clone();
        live.publish(&json!({"ok":true,"at":crate::now_ms(),"pid":std::process::id(),"version":env!("CARGO_PKG_VERSION"),
           "ui":{"window":app_handle.get_webview_window("main").is_some(),"parked":read.parked.load(Ordering::Acquire),"frames":read.desktop_frames.load(Ordering::Relaxed),"trayOwner":tray_owner},
           "metrics":metrics,"players":{"large":read.players[1].status(),"small":read.players[0].status()}}));
    }
    if count%5==0{*guard(&read.other)=device::competitors();}
    for _ in 0..5{
     if read.leaving.load(Ordering::Acquire){return}
     if desktop.as_ref().is_some_and(device::TrayEvents::take_quit){app_handle.exit(0);return}
     if !read.smoke&&(read.hub.show_requested() || desktop.as_ref().is_some_and(device::TrayEvents::take_open)){show(&app_handle);}
     if !read.smoke && read.hub.frames_requested(){
        let folder=read.base.join("data/previews");
        let mut frames=Vec::new();
        let mut errors=Vec::new();
        for p in device::PANELS {
            match read.players[p.index()].export_output(p,&folder) {
                Ok(v)=>frames.push(v),
                Err(e)=>errors.push(format!("{} {e}",p.name()))
            }
        }
        let value=json!({"ok":!frames.is_empty(),"pid":std::process::id(),"at":crate::now_ms(),"frames":frames,"errors":errors});
        let _=media::atomic(&folder.join("outputs.json"),&value);
     }
     thread::sleep(Duration::from_millis(200));
    }
    count+=1;
   }
  });
  Ok(())
 })
 .on_window_event(|win,e|{
  if let WindowEvent::CloseRequested{api,..}=e{
   let s=win.state::<Shared>();
   let _=s.official.control("close");
   if (s.smoke||s.has_tray.load(Ordering::Acquire))&&!s.leaving.load(Ordering::Acquire){
    api.prevent_close();
    if win.hide().is_ok(){
      s.parked.store(true,Ordering::Release);
      if let Some(view)=win.app_handle().get_webview_window("main"){
        let _=view.eval("window.dispatchEvent(new Event('studio-parked'))");
      }
    }
    // Physical displays keep playing in the tray. Stop desktop-only previews.
    for pl in &s.players{if pl.status().mode==Mode::Preview{pl.stop()}}
   }
  }
 })
 .build(tauri::generate_context!()).map_err(|e|e.to_string())?;
    let code = app.run_return(move |handle, event| match event {
        tauri::RunEvent::Ready if state.smoke => show(handle),
        tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } if (state.smoke || state.has_tray.load(Ordering::Acquire))
            && !state.leaving.load(Ordering::Acquire) =>
        {
            api.prevent_exit()
        }
        tauri::RunEvent::Exit => state.stop(),
        _ => {}
    });
    Ok(code)
}
#[cfg(test)]
mod launch_tests {
    use super::*;
    #[test]
    fn vendor_location_can_use_a_custom_drive_and_spaces() {
        assert_eq!(
            vendor_path(r"F:\Program Files\Myth.Cool", false),
            Some(PathBuf::from(r"F:\Program Files\Myth.Cool\MythCool.exe"))
        );
    }

    #[test]
    fn vendor_icon_and_executable_resolve_to_the_same_client() {
        let expected = Some(PathBuf::from(r"C:\Apps\Myth.Cool\MythCool.exe"));
        for value in [
            r"C:\Apps\Myth.Cool\res\desk.ico",
            r#""C:\Apps\Myth.Cool\MythCool.exe",0"#,
        ] {
            assert_eq!(vendor_path(value, true), expected);
        }
    }

    #[test]
    fn vendor_lookup_does_not_accept_commands_or_unrelated_paths() {
        for input in [
            r"\\server\dir\MythCool.exe",
            r"C:\MythCool.exe",
            r"C:\dir\..\dir\MythCool.exe",
            r"C:\dir\other.exe",
            r"C:\dir\MythCool.exe /main",
            r"relative\MythCool.exe",
            r"C:\dir\unknown\desk.ico",
        ] {
            assert!(vendor_path(input, true).is_none());
        }
    }

    #[test]
    fn tray_only_requires_a_receipt() {
        assert!(!initially_parked(false, true, false));
        assert!(!initially_parked(false, false, true));
        assert!(initially_parked(false, true, true));
        assert!(initially_parked(true, false, false));
    }
    #[test]
    fn desktop_tray_accepts_only_the_expected_reply() {
        for reply in ["MCSTRAY1 ready\n", "MCSTRAY1 ready\r\n"] {
            let mut out = Vec::new();
            request_desktop_tray(reply.as_bytes(), &mut out).unwrap();
            assert_eq!(out, b"MCSTRAY1 register\n");
        }
        for reply in [
            "",
            "MCSTRAY1 ready",
            "MCSTRAY1 failed\n",
            "MCSTRAY1 ready extra\n",
            "MCSTASK1 read\n",
            &"x".repeat(256),
        ] {
            assert!(request_desktop_tray(reply.as_bytes(), Vec::new()).is_err());
        }
    }
    fn parse(input: &str) -> Result<Launch, String> {
        launch_args(
            &input
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    }
    #[test]
    fn sensor_and_usb_must_be_explicit() {
        for args in ["", "--tray", "--check-ui"] {
            let l = parse(args).unwrap();
            assert!(!l.cpu && l.play.is_empty());
        }
        assert!(parse("--check-ui --cpu").is_err());
        assert!(parse("--play large --play small").is_err());
        assert!(parse("--cpu --play").is_err());
        let single = parse("--play large").unwrap();
        assert_eq!(single.play, vec![Panel::Large]);
        let all = parse("--cpu --play all").unwrap();
        assert!(all.cpu && all.play == device::PANELS);
    }
}
