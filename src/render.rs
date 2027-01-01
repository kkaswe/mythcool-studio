//! A single rendering path shared by USB output and desktop previews.
mod float;
pub mod painter;
use crate::{device::Panel, media::Catalog, sensors::Metrics};
use base64::{engine::general_purpose::STANDARD, Engine};
pub use float::{Dock, FloatAlign, VideoArea};
use serde::{Deserialize, Serialize};
use std::{ffi::c_void, ptr};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::Gdi::*,
    },
};

#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Stretch,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum VideoVersion {
    #[default]
    Screen,
    Original,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    None,
    #[default]
    Strip,
    Clock,
    Dashboard,
    Meters,
    Rings,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Anchor {
    Top,
    #[default]
    Bottom,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Mint,
    Blue,
    Gold,
    Purple,
    White,
}
impl Accent {
    fn rgb(self) -> u32 {
        match self {
            Self::Mint => 0x80f0c4,
            Self::Blue => 0x77c8ff,
            Self::Gold => 0xffca79,
            Self::Purple => 0xd5adff,
            Self::White => 0xffffff,
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    Cpu,
    Gpu,
    Ram,
    GpuTemp,
    CpuTemp,
    GpuClock,
    Fan,
    Rx,
    Tx,
    DiskRead,
    DiskWrite,
    RamUsed,
    RamFree,
    Uptime,
}
impl Metric {
    pub const ALL: [Self; 14] = [
        Self::Cpu,
        Self::Gpu,
        Self::Ram,
        Self::GpuTemp,
        Self::CpuTemp,
        Self::GpuClock,
        Self::Fan,
        Self::Rx,
        Self::Tx,
        Self::DiskRead,
        Self::DiskWrite,
        Self::RamUsed,
        Self::RamFree,
        Self::Uptime,
    ];
    fn label(self, m: &Metrics) -> (&'static str, String, Option<f64>) {
        use Metric::*;
        let native = |x: Option<u32>, suffix: &str| {
            x.map(|n| format!("{n}{suffix}"))
                .unwrap_or_else(|| "--".into())
        };
        let pct = |x: Option<f64>| x.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "--".into());
        let speed = |x: Option<f64>| {
            x.map(|v| {
                if v < 10.0 {
                    format!("{v:.1} M")
                } else {
                    format!("{v:.0} M")
                }
            })
            .unwrap_or_else(|| "--".into())
        };
        match self {
            Cpu => ("CPU", pct(m.cpu), m.cpu),
            Gpu => ("GPU", native(m.gpu, "%"), m.gpu.map(f64::from)),
            Ram => ("RAM", pct(m.ram), m.ram),
            GpuTemp => ("GPU °C", native(m.gpu_temp, "°"), m.gpu_temp.map(f64::from)),
            CpuTemp => ("CPU °C", native(m.cpu_temp, "°"), m.cpu_temp.map(f64::from)),
            GpuClock => ("MHz", native(m.gpu_clock, ""), None),
            Fan => ("RPM", native(m.fan, ""), None),
            Rx => ("DOWN", speed(m.rx), None),
            Tx => ("UP", speed(m.tx), None),
            DiskRead => ("READ", speed(m.disk_read), None),
            DiskWrite => ("WRITE", speed(m.disk_write), None),
            RamUsed | RamFree => {
                let used = self == RamUsed;
                let gi = if used {
                    m.ram_used
                } else {
                    m.ram_total.zip(m.ram_used).map(|(t, u)| (t - u).max(0.0))
                };
                (
                    if used { "USED" } else { "FREE" },
                    gi.map(|v| format!("{v:.1} G"))
                        .unwrap_or_else(|| "--".into()),
                    None,
                )
            }
            Uptime => (
                "TIME",
                if m.at == 0 {
                    "--".into()
                } else {
                    format!("{}:{:02}", m.uptime / 3600, (m.uptime / 60) % 60)
                },
                None,
            ),
        }
    }
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    pub playlist: Vec<String>,
    pub video_version: VideoVersion,
    pub fit: Fit,
    pub fps: u8,
    pub rotation: u16,
    pub picture_seconds: u16,
    pub style: Style,
    pub accent: Accent,
    pub anchor: Anchor,
    pub metrics: Vec<Metric>,
    pub loop_one: bool,
    pub opacity: u8,
    pub float_dock: Dock,
    pub float_align: FloatAlign,
    pub float_scale: u8,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub painter: bool,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            playlist: vec![],
            video_version: VideoVersion::Screen,
            fit: Fit::Cover,
            fps: 12,
            rotation: 0,
            picture_seconds: 12,
            style: Style::Strip,
            accent: Accent::Mint,
            anchor: Anchor::Top,
            metrics: vec![Metric::Cpu, Metric::Gpu, Metric::Ram, Metric::GpuTemp],
            loop_one: false,
            opacity: 72,
            float_dock: Dock::Both,
            float_align: FloatAlign::Center,
            float_scale: 85,
            painter: false,
        }
    }
}
impl Profile {
    /// Only fields used by the decoder, queue or output timing require a restart.
    pub fn same_playback(&self, other: &Profile) -> bool {
        self.playlist == other.playlist
            && self.painter == other.painter
            && self.video_version == other.video_version
            && self.fit == other.fit
            && self.fps == other.fps
            && self.rotation == other.rotation
            && self.picture_seconds == other.picture_seconds
            && self.loop_one == other.loop_one
    }
    pub fn copy_overlay_from(&mut self, other: &Profile) {
        self.style = other.style;
        self.metrics.clone_from(&other.metrics);
        self.accent = other.accent;
        self.anchor = other.anchor;
        self.opacity = other.opacity;
        self.float_dock = other.float_dock;
        self.float_align = other.float_align;
        self.float_scale = other.float_scale;
    }
    pub fn screen_video(&self) -> bool {
        self.video_version == VideoVersion::Screen
    }
    pub fn check_for(&self, library: &Catalog, p: Panel) -> Result<(), String> {
        self.validate()?;
        for id in &self.playlist {
            library.playback_file(id, p, self.screen_video())?;
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=16).contains(&self.fps)
            || !(1..=3600).contains(&self.picture_seconds)
            || !matches!(self.rotation, 0 | 90 | 180 | 270)
            || self.opacity > 100
            || !(70..=115).contains(&self.float_scale)
        {
            return Err("帧率、画面角度、图片时长、透明度或浮窗大小超出范围".into());
        }
        if self.playlist.len() > 96
            || self
                .playlist
                .iter()
                .any(|id| id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()))
        {
            return Err("播放列表无效或超过 96 项".into());
        }
        if self.metrics.is_empty()
            || self.metrics.len() > Metric::ALL.len()
            || self
                .metrics
                .iter()
                .enumerate()
                .any(|(i, v)| self.metrics[..i].contains(v))
        {
            return Err("请选择 1 至 14 个不同的监控项目".into());
        }
        Ok(())
    }
    pub fn check(&self, library: &Catalog) -> Result<(), String> {
        self.validate()?;
        for id in &self.playlist {
            library.file(id)?;
        }
        Ok(())
    }
    pub fn filter(&self, p: Panel, source: &std::path::Path) -> String {
        let (w, h) = p.size();
        let rotation = match self.rotation {
            90 => "transpose=clock,",
            180 => "hflip,vflip,",
            270 => "transpose=cclock,",
            _ => "",
        };
        let resize=match self.fit{
   Fit::Cover=>format!("scale={w}:{h}:force_original_aspect_ratio=increase:flags=bilinear,crop={w}:{h}"),
   Fit::Contain=>format!("scale={w}:{h}:force_original_aspect_ratio=decrease:flags=bilinear,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=0x080c11"),
   Fit::Stretch=>format!("scale={w}:{h}:flags=bilinear"),
  };
        format!(
            "fps={},{}{}{},setsar=1,format=bgr24",
            self.fps,
            crate::media::alpha_filter(source),
            rotation,
            resize
        )
    }
}
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Settings {
    pub small: Profile,
    pub large: Profile,
}
impl Settings {
    pub fn get(&self, p: Panel) -> &Profile {
        match p {
            Panel::Small => &self.small,
            Panel::Large => &self.large,
        }
    }
    pub fn get_mut(&mut self, p: Panel) -> &mut Profile {
        match p {
            Panel::Small => &mut self.small,
            Panel::Large => &mut self.large,
        }
    }
    pub fn load(c: &Catalog) -> Result<Self, String> {
        let local = c.base.join("data/settings.json");
        let bundled = c.base.join("media/default-profiles.json");
        let path = if !local.exists() && bundled.is_file() {
            bundled
        } else {
            local
        };
        let mut result: Self = crate::media::json_read(&path)?;
        for p in crate::device::PANELS {
            let config = result.get_mut(p);
            config.validate()?;
            if !path.exists() {
                let preferred = if p == Panel::Large {
                    "海底世界"
                } else {
                    "手绘星夜"
                };
                if let Some(item) = c
                    .rows()
                    .find(|r| r.group == "背景" && r.name == preferred && r.available(p))
                    .or_else(|| c.rows().find(|r| r.group == "背景" && r.available(p)))
                {
                    config.playlist.push(item.id.clone())
                }
                if p == Panel::Large {
                    config.style = Style::Dashboard;
                    config.accent = Accent::Blue;
                    config.metrics.extend([
                        Metric::GpuClock,
                        Metric::RamUsed,
                        Metric::Rx,
                        Metric::Tx,
                    ]);
                }
            }
        }
        Ok(result)
    }
}

struct Surface {
    face: &'static str,
    dc: HDC,
    bmp: HBITMAP,
    prior: HGDIOBJ,
    mem: *mut c_void,
    w: usize,
    h: usize,
}
impl Surface {
    fn new(w: usize, h: usize) -> Result<Self, String> {
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err("无法创建文字绘制画布".into());
            }
            let mut mem = ptr::null_mut();
            let bmp = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut mem, None, 0) {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e.to_string());
                }
            };
            let prior = SelectObject(dc, HGDIOBJ(bmp.0));
            if mem.is_null() || prior.is_invalid() {
                let _ = DeleteDC(dc);
                let _ = DeleteObject(HGDIOBJ(bmp.0));
                return Err("监控画布初始化失败".into());
            }
            ptr::write_bytes(mem.cast::<u8>(), 0, w * h * 4);
            SetBkMode(dc, TRANSPARENT);
            Ok(Self {
                face: "Segoe UI",
                dc,
                bmp,
                prior,
                mem,
                w,
                h,
            })
        }
    }
    fn text(
        &mut self,
        s: &str,
        rect: (i32, i32, i32, i32),
        size: i32,
        weight: i32,
        color: u32,
        center: bool,
    ) {
        // DrawTextW must not receive a dangling zero-length slice for an unavailable GPU.
        if s.is_empty() || rect.2 <= 0 || rect.3 <= 0 {
            return;
        }
        let (mut text, (x, y, w, h)) = (s.encode_utf16().collect::<Vec<u16>>(), rect);
        let mut r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let c = (color & 255) << 16 | (color & 0xff00) | (color >> 16);
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                &HSTRING::from(self.face),
            );
            if font.is_invalid() {
                return;
            }
            let prev = SelectObject(self.dc, HGDIOBJ(font.0));
            SetTextColor(self.dc, COLORREF(c));
            DrawTextW(
                self.dc,
                &mut text,
                &mut r,
                DT_SINGLELINE
                    | DT_VCENTER
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { DT_LEFT },
            );
            SelectObject(self.dc, prev);
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
    }
    fn read(&self) -> &[u32] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.mem.cast::<u32>(), self.w * self.h)
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.prior);
            let _ = DeleteObject(HGDIOBJ(self.bmp.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Overlay {
    painter: bool,
    clock_sec: u128,
    w: usize,
    h: usize,
    idx: u128,
    layer: Vec<[u8; 4]>,
    ranges: Vec<(usize, usize)>,
    area: VideoArea,
    last_profile: Option<Profile>,
}
impl Overlay {
    pub fn new(panel: Panel) -> Self {
        let (w, h) = panel.size();
        Self {
            w,
            h,
            painter: false,
            clock_sec: 0,
            idx: u128::MAX,
            layer: vec![[0; 4]; w * h],
            ranges: vec![],
            area: VideoArea::Normal,
            last_profile: None,
        }
    }
    pub fn set_painter(&mut self, active: bool) {
        if self.painter != active {
            self.painter = active;
            self.last_profile = None;
            self.ranges.clear();
        }
    }
    pub fn set_area(&mut self, area: VideoArea) {
        if area != self.area {
            self.area = area;
            self.last_profile = None;
            self.ranges.clear();
        }
    }
    fn rect(&mut self, xywh: (i32, i32, i32, i32), r: i32, color: u32, alpha: u8) {
        let (x, y, w, h) = xywh;
        for dy in 0..h {
            for dx in 0..w {
                let (u, v) = (x + dx, y + dy);
                if u < 0 || v < 0 || u >= self.w as i32 || v >= self.h as i32 {
                    continue;
                }
                let xx = (r - dx.min(w - 1 - dx)).max(0);
                let yy = (r - dy.min(h - 1 - dy)).max(0);
                if xx * xx + yy * yy > r * r {
                    continue;
                }
                self.layer[v as usize * self.w + u as usize] =
                    [color as u8, (color >> 8) as u8, (color >> 16) as u8, alpha];
            }
        }
    }
    fn ring(&mut self, cx: i32, cy: i32, r: i32, stroke: i32, percent: Option<f64>, accent: u32) {
        use std::f64::consts::{FRAC_PI_2, TAU};
        let begin = (r - stroke) as f64;
        let end = r as f64;
        let sweep = percent.unwrap_or(0.).clamp(0., 100.) / 100. * TAU;
        for y in -r..=r {
            for x in -r..=r {
                let (i, j) = (cx + x, cy + y);
                if i < 0 || j < 0 || i >= self.w as i32 || j >= self.h as i32 {
                    continue;
                }
                let d = ((x * x + y * y) as f64).sqrt();
                let edge = (d - begin + 0.5).min(end - d + 0.5).clamp(0., 1.);
                if edge == 0. {
                    continue;
                }
                let a = ((y as f64).atan2(x as f64) + FRAC_PI_2).rem_euclid(TAU);
                let color = if a < sweep { accent } else { 0x384552 };
                let pixel = &mut self.layer[j as usize * self.w + i as usize];
                let prev = pixel[3] as f64 / 255.;
                let alpha = edge + (1. - edge) * prev;
                for (k, v) in pixel[..3].iter_mut().enumerate() {
                    let c = ((color >> (8 * k)) & 255) as f64;
                    *v = ((c * edge + f64::from(*v) * (1. - edge) * prev) / alpha).round() as u8;
                }
                pixel[3] = (alpha * 255.).round() as u8;
            }
        }
    }
    fn cache(&mut self, config: &Profile, m: &Metrics) -> Result<(), String> {
        let mut canvas = Surface::new(self.w, self.h)?;
        let (w, h) = (self.w as i32, self.h as i32);
        let large = w > 500;
        let accent = config.accent.rgb();
        let alpha = (u16::from(config.opacity) * 255 / 100) as u8;
        let t = crate::local_time();
        let clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let date = format!(
            "{:02} / {:02}  {}",
            t.wMonth,
            t.wDay,
            ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][t.wDayOfWeek as usize]
        );
        let bottom = config.anchor == Anchor::Bottom;
        self.layer.fill([0; 4]);
        self.ranges.clear();
        let bg = 0x07121a;
        if self.painter {
            self.paint_dial(&mut canvas, m, t)?;
        } else if self.area != VideoArea::Normal
            || (config.metrics.len() > 4 && !matches!(config.style, Style::None | Style::Clock))
        {
            self.draw_float(&mut canvas, config, m, &clock, &date);
        } else {
            match config.style {
                Style::None => return Ok(()),
                Style::Clock => {
                    let (tw, th, pad, size) = if large {
                        (242, 126, 24, 69)
                    } else {
                        (132, 74, 12, 39)
                    };
                    let x = pad;
                    let y = if bottom { h - th - pad } else { pad };
                    self.rect((x, y, tw, th), 12, bg, alpha);
                    canvas.text(&clock, (x, y, tw, th * 2 / 3), size, 650, 0xffffff, true);
                    canvas.text(
                        &date,
                        (x, y + th * 2 / 3 - 4, tw, th / 3),
                        if large { 21 } else { 13 },
                        600,
                        accent,
                        true,
                    );
                }
                Style::Meters => {
                    let gap = if large { 18 } else { 8 };
                    let gap_y = if large { 50 } else { 19 };
                    let height = (h - 2 * gap - 2 * gap_y) / 2;
                    for row in 0..2 {
                        let half = config.metrics.len().div_ceil(2);
                        let first = row * half;
                        let n = (config.metrics.len().saturating_sub(first)).min(half);
                        if n == 0 {
                            continue;
                        }
                        let y = if (row == 0) ^ bottom {
                            gap
                        } else {
                            h - gap - height
                        };
                        let width = (w - gap * (n as i32 + 1)) / n as i32;
                        for i in 0..n {
                            let left = gap + i as i32 * (width + gap);
                            let (label, value, fraction) = config.metrics[first + i].label(m);
                            self.rect(
                                (left, y, width, height),
                                if large { 14 } else { 8 },
                                bg,
                                alpha,
                            );
                            let pad = if large { 23 } else { 10 };
                            let bar = width - 2 * pad;
                            let title = if large { 22 } else { 12 };
                            let number = if large {
                                45
                            } else if value.len() > 6 {
                                21
                            } else {
                                27
                            };
                            if large {
                                canvas.text(
                                    label,
                                    (left + pad, y + 4, bar / 2, height - 27),
                                    title,
                                    650,
                                    accent,
                                    false,
                                );
                                canvas.text(
                                    &value,
                                    (left + width / 2 - 26, y + 4, width / 2 + 12, height - 27),
                                    number,
                                    650,
                                    0xf9fbff,
                                    true,
                                );
                            } else {
                                canvas.text(
                                    label,
                                    (left + pad, y + 8, bar, 17),
                                    title,
                                    650,
                                    accent,
                                    true,
                                );
                                canvas.text(
                                    &value,
                                    (left + 3, y + 25, width - 6, 35),
                                    number,
                                    700,
                                    0xf9fbff,
                                    true,
                                );
                            }
                            let segments = if large { 30 } else { 16 };
                            let by = y + height - if large { 29 } else { 19 };
                            let sh = if large { 10 } else { 6 };
                            if let Some(f) = fraction {
                                let active =
                                    (f.clamp(0., 100.) * segments as f64 / 100.).round() as i32;
                                for k in 0..segments {
                                    let x = left + pad + bar * k / segments;
                                    let width =
                                        (bar * (k + 1) / segments - bar * k / segments - 2).max(1);
                                    self.rect(
                                        (x, by, width, sh),
                                        1,
                                        if k < active { accent } else { 0x38434e },
                                        235,
                                    );
                                }
                            } else {
                                self.rect((left + pad, by, bar, 2), 1, accent, 185);
                            }
                        }
                    }
                }
                Style::Rings => {
                    let (cx, cy, r, thick) = if large {
                        (197, h / 2, 129, 12)
                    } else {
                        (86, h / 2, 68, 7)
                    };
                    let (label, value, fraction) = config.metrics[0].label(m);
                    self.rect(
                        (cx - r - 7, cy - r - 7, 2 * r + 15, 2 * r + 15),
                        r + 7,
                        bg,
                        alpha,
                    );
                    self.ring(cx, cy, r, thick, fraction, accent);
                    let rad_text = if large { r - 13 } else { r - 9 };
                    let font = if large {
                        if value.len() > 6 {
                            49
                        } else {
                            66
                        }
                    } else if value.len() > 5 {
                        25
                    } else {
                        33
                    };
                    let half_title = if large { 19 } else { 11 };
                    canvas.text(
                        label,
                        (cx - rad_text, cy - r / 2, rad_text * 2, half_title * 2),
                        if large { 23 } else { 13 },
                        650,
                        accent,
                        true,
                    );
                    canvas.text(
                        &value,
                        (cx - rad_text, cy - half_title - 5, rad_text * 2, font + 10),
                        font,
                        700,
                        0xf8ffff,
                        true,
                    );
                    let right = if large { 376 } else { 173 };
                    let width = w - right - if large { 34 } else { 10 };
                    let (clock_h, row_h, pad, space) = if large {
                        (85, 54, 16, 10)
                    } else {
                        (55, 37, 8, 6)
                    };
                    let n = config.metrics.len() as i32 - 1;
                    let block = clock_h + n * (row_h + space);
                    let y = (h - block) / 2;
                    let top = if bottom { y + n * (row_h + space) } else { y };
                    self.rect((right, top, width, clock_h), 10, bg, alpha);
                    if large {
                        canvas.text(
                            &clock,
                            (right + pad, top, width / 2, clock_h),
                            63,
                            650,
                            0xffffff,
                            true,
                        );
                        canvas.text(
                            &date,
                            (right + width / 2, top, width / 2 - pad, clock_h),
                            25,
                            600,
                            accent,
                            true,
                        );
                    } else {
                        canvas.text(&clock, (right, top + 1, width, 33), 28, 650, 0xffffff, true);
                        canvas.text(&date, (right, top + 33, width, 17), 11, 650, accent, true);
                    }
                    for (i, &metric) in config.metrics.iter().skip(1).enumerate() {
                        let (title, v, bar) = metric.label(m);
                        let yy = if bottom { y } else { y + clock_h + space }
                            + i as i32 * (row_h + space);
                        self.rect((right, yy, width, row_h), 8, bg, alpha);
                        let label_w = if large { 124 } else { 55 };
                        canvas.text(
                            title,
                            (right + pad, yy, label_w, row_h),
                            if large { 18 } else { 10 },
                            650,
                            accent,
                            false,
                        );
                        if large {
                            let x = right + pad + label_w;
                            let max = width - label_w - 2 * pad - 155;
                            self.rect((x, yy + row_h / 2 - 3, max, 6), 2, 0x364550, 205);
                            if let Some(percent) = bar {
                                let len =
                                    (percent.clamp(0., 100.) / 100. * max as f64).round() as i32;
                                if len > 0 {
                                    self.rect((x, yy + row_h / 2 - 3, len, 6), 2, accent, 250);
                                }
                            }
                        }
                        let value_width = if large {
                            150
                        } else {
                            width - pad * 2 - label_w
                        };
                        let size = if large {
                            28
                        } else if v.len() > 5 {
                            14
                        } else {
                            17
                        };
                        canvas.text(
                            &v,
                            (right + width - value_width - pad, yy, value_width, row_h),
                            size,
                            650,
                            0xffffff,
                            true,
                        );
                    }
                }
                Style::Strip | Style::Dashboard => {
                    let dash = config.style == Style::Dashboard;
                    let pad = if large { 20 } else { 9 };
                    let hh = if large {
                        if dash {
                            110
                        } else {
                            82
                        }
                    } else if dash {
                        69
                    } else {
                        51
                    };
                    let y = if bottom { h - hh - pad } else { pad };
                    let x = pad;
                    let width = w - pad * 2;
                    self.rect((x, y, width, hh), if large { 18 } else { 10 }, bg, alpha);
                    let lead = if dash && large { 200 } else { 0 };
                    if lead != 0 {
                        canvas.text(
                            &clock,
                            (x + 8, y + 5, lead - 16, 61),
                            53,
                            650,
                            0xffffff,
                            true,
                        );
                        canvas.text(&date, (x + 8, y + 64, lead - 16, 30), 17, 600, accent, true);
                    }
                    if dash && !large {
                        let yy = if bottom { pad } else { h - 55 - pad };
                        self.rect((x, yy, 104, 55), 10, bg, alpha);
                        canvas.text(&clock, (x, yy + 1, 104, 33), 28, 650, 0xffffff, true);
                        canvas.text(&date, (x, yy + 33, 104, 17), 11, 600, accent, true);
                    }
                    let n = config.metrics.len() as i32;
                    let col = (width - lead) / n.max(1);
                    for (i, &metric) in config.metrics.iter().enumerate() {
                        let (label, value, frac) = metric.label(m);
                        let left = x + lead + i as i32 * col;
                        if i > 0 || lead != 0 {
                            self.rect((left, y + hh / 4, 1, hh / 2), 0, 0x57646e, 144)
                        }
                        let title = if large { 18 } else { 11 };
                        let num = if large {
                            if dash {
                                35
                            } else {
                                32
                            }
                        } else if value.chars().count() > 5 {
                            16
                        } else {
                            20
                        };
                        let top = if large { 10 } else { 4 };
                        canvas.text(
                            label,
                            (left, y + top, col, title + 3),
                            title,
                            650,
                            accent,
                            true,
                        );
                        canvas.text(
                            &value,
                            (left + 2, y + top + title + 2, col - 4, num + 7),
                            num,
                            650,
                            0xf9fbff,
                            true,
                        );
                        if dash {
                            let bar = if large { col - 46 } else { col - 19 };
                            let bh = if large { 5 } else { 3 };
                            let bx = left + (col - bar) / 2;
                            let by = y + hh - if large { 21 } else { 12 };
                            self.rect((bx, by, bar, bh), 1, 0x344651, 210);
                            if let Some(v) = frac {
                                let fill = (bar as f64 * v.clamp(0., 100.) / 100.).round() as i32;
                                if fill > 0 {
                                    self.rect((bx, by, fill, bh), 1, accent, 245);
                                }
                            }
                        }
                    }
                }
            }
        }
        for (index, (&px, q)) in canvas.read().iter().zip(&mut self.layer).enumerate() {
            let fg = [px as u8, (px >> 8) as u8, (px >> 16) as u8];
            let coverage = *fg.iter().max().unwrap();
            if coverage == 0 {
                continue;
            }
            if self.painter && index % self.w >= 335 {
                *q = painter::ink(index % self.w, index / self.w, coverage);
                continue;
            }
            let old_a = q[3] as u32;
            let fg_a = coverage as u32;
            let a = fg_a + old_a * (255 - fg_a) / 255;
            for k in 0..3 {
                q[k] = ((fg[k] as u32 * 255 + q[k] as u32 * old_a * (255 - fg_a) / 255) / a)
                    .min(255) as u8;
            }
            q[3] = a as u8;
        }
        // Build these spans at sensor/clock cadence, then reuse them at video cadence.
        // Keep the two side margins separate even for a one-pixel protected gap.
        for (i, row) in self.layer.chunks_exact(self.w).enumerate() {
            let mut add = |lo: usize, hi: usize| {
                let base = i * self.w + lo;
                let (mut start, mut end) = (0, 0);
                for (x, px) in row[lo..hi].iter().enumerate() {
                    if px[3] == 0 {
                        continue;
                    }
                    // Very short gaps cost less to blend than to dispatch individually.
                    if end == 0 || x - end >= 10 {
                        if end > 0 {
                            self.ranges.push((base + start, base + end));
                        }
                        start = x;
                    }
                    end = x + 1;
                }
                if end > 0 {
                    self.ranges.push((base + start, base + end));
                }
            };
            match self.area {
                VideoArea::Normal => add(0, self.w),
                VideoArea::Sides(margin) => {
                    let width = margin.min(self.w / 2);
                    add(0, width);
                    add(self.w - width, self.w)
                }
            }
        }
        Ok(())
    }
    pub fn apply(&mut self, config: &Profile, m: &Metrics, bgr: &mut [u8]) -> Result<(), String> {
        if bgr.len() != self.w * self.h * 3 {
            return Err("视频帧尺寸不一致".into());
        }
        if !self.painter
            && (config.style == Style::None
                || matches!(self.area,VideoArea::Sides(m) if m<float::MIN_MARGIN))
        {
            return Ok(());
        }
        let tick = crate::now_ms() / 1000;
        let idx = if !self.painter && config.style == Style::Clock {
            crate::now_ms() / 1000
        } else {
            m.at
        };
        if self.idx != idx
            || self.last_profile.as_ref() != Some(config)
            || (self.painter && self.clock_sec != tick)
        {
            self.cache(config, m)?;
            self.clock_sec = tick;
            self.last_profile = Some(config.clone());
            self.idx = idx
        }
        for &(a, b) in &self.ranges {
            for (dst, src) in bgr[3 * a..3 * b].chunks_exact_mut(3).zip(&self.layer[a..b]) {
                let alpha = src[3] as u16;
                for j in 0..3 {
                    dst[j] =
                        ((src[j] as u16 * alpha + dst[j] as u16 * (255 - alpha) + 127) / 255) as u8;
                }
            }
        }
        Ok(())
    }
}
pub fn rotate_large(frame: &[u8], out: &mut [u8], w: usize, h: usize) {
    if w == 0 || h == 0 {
        return;
    }
    debug_assert_eq!(frame.len(), w * h * 3);
    debug_assert_eq!(out.len(), w * h * 3);
    // Four adjacent source pixels feed four sequential output rows. Retain the exact
    // clockwise order even on a non-standard width with fewer than four columns left.
    for (group, chunk) in out.chunks_exact_mut(12 * h).enumerate() {
        let (a, chunk) = chunk.split_at_mut(h * 3);
        let (b, chunk) = chunk.split_at_mut(h * 3);
        let (c, d) = chunk.split_at_mut(h * 3);
        let off = 12 * group;
        for (y, row) in frame.chunks_exact(3 * w).rev().enumerate() {
            let src = &row[off..off + 12];
            a[y * 3..y * 3 + 3].copy_from_slice(&src[0..3]);
            b[y * 3..y * 3 + 3].copy_from_slice(&src[3..6]);
            c[y * 3..y * 3 + 3].copy_from_slice(&src[6..9]);
            d[y * 3..y * 3 + 3].copy_from_slice(&src[9..12]);
        }
    }
    for x in (w / 4 * 4)..w {
        let pos = x * 3;
        for (dst, row) in out[pos * h..(pos + 3) * h]
            .chunks_exact_mut(3)
            .zip(frame.chunks_exact(3 * w).rev())
        {
            dst.copy_from_slice(&row[pos..pos + 3]);
        }
    }
}
/// Only for the desktop canvas. The USB packet and saved PNGs keep their original formats.
pub fn screen_pixels(panel: Panel, seq: u64, bgr: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = panel.size();
    if bgr.len() != 3 * w * h {
        return Err("桌面预览帧大小错误".into());
    }
    let mut out = Vec::with_capacity(12 + 4 * w * h);
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    for pixel in bgr.chunks_exact(3) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    Ok(out)
}
#[cfg(test)]
mod desktop_tests {
    use super::*;
    #[test]
    fn sparse_dial_matches_dense_compositing_exactly() {
        let cfg = Profile::default();
        let mut overlay = Overlay::new(Panel::Large);
        overlay.set_painter(true);
        let m = Metrics {
            at: 5,
            cpu_temp: Some(56),
            gpu_temp: Some(63),
            cpu: Some(17.0),
            gpu: Some(23),
            ..Default::default()
        };
        let mut reference = (0..960 * 360 * 3)
            .map(|k| (k % 256) as u8)
            .collect::<Vec<_>>();
        let mut result = reference.clone();
        overlay.apply(&cfg, &m, &mut result).unwrap();
        let count: usize = overlay.ranges.iter().map(|&(a, b)| b - a).sum();
        let baseline: usize = overlay
            .layer
            .chunks_exact(960)
            .filter_map(|row| {
                let first = row.iter().position(|p| p[3] != 0)?;
                let last = row.iter().rposition(|p| p[3] != 0)?;
                Some(last + 1 - first)
            })
            .sum();
        assert!(count > 0 && count < baseline);
        println!("dial spans {count} / {baseline}");
        for (dst, src) in reference.chunks_exact_mut(3).zip(&overlay.layer) {
            let a = u32::from(src[3]);
            for k in 0..3 {
                dst[k] =
                    ((u32::from(src[k]) * a + u32::from(dst[k]) * (255 - a) + 127) / 255) as u8;
            }
        }
        assert!(result == reference);
    }
    #[test]
    fn column_rotation_preserves_each_channel_and_edge_column() {
        for (w, h) in [(1, 1), (4, 3), (5, 7), (6, 5), (7, 5), (19, 2), (960, 360)] {
            let src = (0..w * h * 3)
                .map(|i| ((i * 37 + i / 17 + 2 * i / 5) % 256) as u8)
                .collect::<Vec<_>>();
            let mut dst = vec![0; src.len()];
            rotate_large(&src, &mut dst, w, h);
            for y in 0..h {
                for x in 0..w {
                    let s = (y * w + x) * 3;
                    let t = (x * h + h - 1 - y) * 3;
                    assert_eq!(src[s..s + 3], dst[t..t + 3]);
                }
            }
        }
    }
    #[test]
    fn desktop_uses_exact_opaque_rgba_with_dimensions_and_sequence() {
        for panel in [Panel::Large, Panel::Small] {
            let (w, h) = panel.size();
            let row = [1u8, 2, 3, 252, 253, 254];
            let pixels = row.repeat(w * h / 2);
            let output = screen_pixels(panel, 0x123456789, &pixels).unwrap();
            assert_eq!(output.len(), 12 + 4 * w * h);
            assert_eq!(&output[..8], &0x123456789u64.to_le_bytes());
            assert_eq!(&output[8..10], &(w as u16).to_le_bytes());
            assert_eq!(&output[10..12], &(h as u16).to_le_bytes());
            assert!(output[12..]
                .chunks_exact(8)
                .all(|c| c == [3, 2, 1, 255, 254, 253, 252, 255]));
            assert!(screen_pixels(panel, 1, &pixels[1..]).is_err());
        }
    }
}
pub fn png(panel: Panel, bgr: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h) = panel.size();
    if bgr.len() != w * h * 3 {
        return Err("画面尺寸异常".into());
    }
    let mut rgb = bgr.to_vec();
    for p in rgb.chunks_exact_mut(3) {
        p.swap(0, 2);
    }
    let mut buf = vec![];
    {
        let mut encoder = png::Encoder::new(&mut buf, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut w = encoder.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgb).map_err(|e| e.to_string())?;
    }
    Ok(buf)
}
pub fn png_url(panel: Panel, bgr: &[u8]) -> Result<String, String> {
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png(panel, bgr)?)
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotate_grid_clockwise() {
        let bgr: Vec<u8> = (1..=6).flat_map(|v| [v; 3]).collect();
        let mut rotated = vec![0; 18];
        rotate_large(&bgr, &mut rotated, 3, 2);
        assert_eq!(
            rotated.iter().step_by(3).copied().collect::<Vec<_>>(),
            vec![4, 1, 5, 2, 6, 3]
        );
    }
    #[test]
    fn bounds() {
        let mut p = Profile::default();
        assert!(p.validate().is_ok());
        p.fps = 17;
        assert!(p.validate().is_err());
        p.fps = 10;
        p.rotation = 45;
        assert!(p.validate().is_err());
        p.rotation = 0;
        p.metrics = vec![];
        assert!(p.validate().is_err());
    }
    #[test]
    fn unavailable_is_not_zero() {
        assert_eq!(Metric::GpuTemp.label(&Metrics::default()).1, "--");
    }
    #[test]
    fn ring_shows_actual_percentage_and_clamps_extremes() {
        let mut overlay = Overlay::new(Panel::Small);
        let mut count = |percent| {
            overlay.layer.fill([0; 4]);
            overlay.ring(99, 99, 60, 5, percent, 0xffffff);
            overlay
                .layer
                .iter()
                .filter(|v| v[0] > 200 && v[3] > 100)
                .count()
        };
        assert_eq!(count(None), 0);
        assert_eq!(count(Some(-1.)), 0);
        let full = count(Some(100.));
        assert!(full > 1000);
        assert_eq!(count(Some(110.)), full);
        assert!(count(Some(50.)).abs_diff(full / 2) < 10);
    }
    #[test]
    fn layouts_render_both_sizes_in_both_positions() {
        for p in crate::device::PANELS {
            let (w, h) = p.size();
            for style in [Style::Rings, Style::Meters, Style::Dashboard] {
                for anchor in [Anchor::Top, Anchor::Bottom] {
                    for n in 1..=4 {
                        let mut cfg = Profile {
                            style,
                            anchor,
                            ..Default::default()
                        };
                        cfg.metrics.truncate(n);
                        let mut frame = vec![0; w * h * 3];
                        Overlay::new(p)
                            .apply(&cfg, &Metrics::default(), &mut frame)
                            .unwrap();
                        assert!(frame.iter().any(|v| *v > 160));
                    }
                }
            }
        }
    }
}
