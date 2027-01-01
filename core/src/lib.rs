//! Independent implementation; no private repository or vendor binary linked.
//! Discovery never initializes a panel, sends a frame, or changes power.
#[cfg(windows)]
pub mod bulk;
#[cfg(windows)]
mod native;
pub mod protocol;
#[cfg(windows)]
pub mod windows;

use serde::Serialize;
use std::{fmt, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ScreenKind {
    Ms360x960,
    Ms320x240,
    MsUnknown,
    Vk640x480,
}
impl ScreenKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Ms360x960 => "MS 机箱屏 360×960",
            Self::Ms320x240 => "MS 屏幕 320×240",
            Self::MsUnknown => "MS 屏幕（面板规格尚未核验）",
            Self::Vk640x480 => "VK 水冷屏（本地核心尚未适配）",
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ScreenSpec {
    pub kind: ScreenKind,
    pub glass_w: u32,
    pub glass_h: u32,
    pub stream_w: u32,
    pub stream_h: u32,
    pub rotate_cw: u32,
    pub bytes_per_pixel: u32,
    pub src_pix_fmt: &'static str,
    pub max_fps: u32,
}
impl ScreenSpec {
    // UI fallback only; never used to authorize hardware writes.
    pub const VK_DEFAULT: Self = Self {
        kind: ScreenKind::Vk640x480,
        glass_w: 640,
        glass_h: 480,
        stream_w: 640,
        stream_h: 480,
        rotate_cw: 0,
        bytes_per_pixel: 2,
        src_pix_fmt: "bgr565le",
        max_fps: 30,
    };
    pub const MS_UNKNOWN: Self = Self {
        kind: ScreenKind::MsUnknown,
        glass_w: 0,
        glass_h: 0,
        stream_w: 0,
        stream_h: 0,
        rotate_cw: 0,
        bytes_per_pixel: 3,
        src_pix_fmt: "bgr24",
        max_fps: 16,
    };
    pub const MS_360: Self = Self {
        kind: ScreenKind::Ms360x960,
        glass_w: 960,
        glass_h: 360,
        stream_w: 360,
        stream_h: 960,
        rotate_cw: 90,
        bytes_per_pixel: 3,
        src_pix_fmt: "bgr24",
        max_fps: 16,
    };
    pub const MS_320: Self = Self {
        kind: ScreenKind::Ms320x240,
        glass_w: 320,
        glass_h: 240,
        stream_w: 320,
        stream_h: 240,
        rotate_cw: 0,
        bytes_per_pixel: 3,
        src_pix_fmt: "bgr24",
        max_fps: 16,
    };
}
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct DevicePresence {
    pub ms_online: bool,
    pub vk_online: bool,
}
#[derive(Debug, Clone, Serialize)]
pub struct DeviceCandidate {
    pub id: String,
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub interface: i32,
    pub serial: Option<String>,
    pub product: Option<String>,
    pub manufacturer: Option<String>,
    pub spec: ScreenSpec,
    pub stream_supported: bool,
    pub power_supported: bool,
    pub reason: String,
    pub fingerprint: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct ProbeResult {
    pub selected: DeviceCandidate,
    pub candidates: Vec<DeviceCandidate>,
    pub presence: DevicePresence,
}
#[derive(Debug)]
pub enum ProbeError {
    AccessDenied(i32),
    DriverMissing(String),
    NotFound,
    Io(String),
}
impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied(n) => write!(f, "设备访问失败 ({n})"),
            Self::DriverMissing(s) | Self::Io(s) => f.write_str(s),
            Self::NotFound => f.write_str("没有检测到显示设备"),
        }
    }
}
impl std::error::Error for ProbeError {}
pub trait Diag: Send + Sync {
    fn log(&self, _message: &str) {}
}
pub struct Noop;
impl Diag for Noop {}
pub trait ScreenDevice: Send {
    fn spec(&self) -> &ScreenSpec;
    fn arm(&mut self) -> Result<(), String>;
    fn push_frame(&mut self, frame: &[u8]) -> Result<(), String>;
    fn abort_arm(&mut self);
    fn close(&mut self);
    fn is_timing_verified(&self) -> bool;
}
impl<T: ScreenDevice + ?Sized> ScreenDevice for Box<T> {
    fn spec(&self) -> &ScreenSpec {
        (**self).spec()
    }
    fn arm(&mut self) -> Result<(), String> {
        (**self).arm()
    }
    fn push_frame(&mut self, f: &[u8]) -> Result<(), String> {
        (**self).push_frame(f)
    }
    fn abort_arm(&mut self) {
        (**self).abort_arm()
    }
    fn close(&mut self) {
        (**self).close()
    }
    fn is_timing_verified(&self) -> bool {
        (**self).is_timing_verified()
    }
}
pub fn enumerate() -> Result<Vec<DeviceCandidate>, ProbeError> {
    #[cfg(windows)]
    {
        windows::enumerate_hid()
    }
    #[cfg(not(windows))]
    {
        Err(ProbeError::DriverMissing("此后端仅支持 Windows".into()))
    }
}
pub fn probe_all(preferred: Option<&str>) -> Result<ProbeResult, ProbeError> {
    let candidates = enumerate()?;
    select_candidates(candidates, preferred)
}
pub fn select_candidates(
    candidates: Vec<DeviceCandidate>,
    preferred: Option<&str>,
) -> Result<ProbeResult, ProbeError> {
    if candidates.is_empty() {
        return Err(ProbeError::NotFound);
    }
    let selected = match preferred {
        Some(id) => candidates
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| ProbeError::Io("已选择的屏幕断开；不会自动切换到另一块屏幕".into()))?,
        None if candidates.len() == 1 => &candidates[0],
        None if candidates
            .iter()
            .filter(|d| d.spec.kind == ScreenKind::Ms360x960 && d.stream_supported)
            .count()
            == 1
            && candidates.iter().all(|d| d.stream_supported) =>
        {
            candidates
                .iter()
                .find(|d| d.spec.kind == ScreenKind::Ms360x960)
                .unwrap()
        }
        None => {
            return Err(ProbeError::Io(
                "检测到多块屏幕，需要按设备身份绑定，不能默认选择第一块".into(),
            ))
        }
    }
    .clone();
    let presence = DevicePresence {
        ms_online: candidates
            .iter()
            .any(|d| d.vid == 0x345f && d.pid == 0x9132),
        vk_online: candidates
            .iter()
            .any(|d| d.vid == 0x374a && d.pid == 0xa021),
    };
    Ok(ProbeResult {
        selected,
        candidates,
        presence,
    })
}
pub fn open_candidate(
    candidate: &DeviceCandidate,
    _diag: Arc<dyn Diag>,
) -> Result<Box<dyn ScreenDevice>, ProbeError> {
    if !candidate.stream_supported {
        return Err(ProbeError::Io(candidate.reason.clone()));
    }
    #[cfg(windows)]
    {
        windows::MsDevice::open(candidate)
            .map(|d| Box::new(d) as Box<dyn ScreenDevice>)
            .map_err(ProbeError::Io)
    }
    #[cfg(not(windows))]
    {
        Err(ProbeError::DriverMissing("Windows backend required".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(id: &str) -> DeviceCandidate {
        DeviceCandidate {
            id: id.into(),
            path: id.into(),
            vid: 0x345f,
            pid: 0x9132,
            interface: 0,
            serial: None,
            product: None,
            manufacturer: None,
            spec: ScreenSpec::MS_UNKNOWN,
            stream_supported: false,
            power_supported: false,
            reason: "unverified".into(),
            fingerprint: String::new(),
        }
    }
    #[test]
    fn two_identical_usb_ids_are_not_one_device() {
        let ds = vec![candidate("port-a"), candidate("port-b")];
        assert!(select_candidates(ds.clone(), None).is_err());
        assert_eq!(
            select_candidates(ds, Some("port-b")).unwrap().selected.id,
            "port-b"
        );
    }
    #[test]
    fn unplug_does_not_retarget_other_screen() {
        assert!(select_candidates(vec![candidate("port-b")], Some("port-a")).is_err());
    }
    #[test]
    fn unknown_device_never_arms() {
        assert!(open_candidate(&candidate("port-a"), Arc::new(Noop)).is_err());
    }
}
