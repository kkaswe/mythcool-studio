//! Screen identity, power and local IPC used by both the CLI and the desktop window.
use mythcool_device_core::{
    windows::{self as hid, PowerSession},
    ScreenKind,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::*,
        System::{Diagnostics::ToolHelp::*, Threading::*},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Small,
    Large,
}
pub const PANELS: [Panel; 2] = [Panel::Small, Panel::Large];
impl Panel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "MCVKA08",
            Self::Large => "MCVKC03",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Small => 0,
            Self::Large => 1,
        }
    }
    pub fn size(self) -> (usize, usize) {
        match self {
            Self::Small => (320, 240),
            Self::Large => (960, 360),
        }
    }
    pub fn kind(self) -> ScreenKind {
        match self {
            Self::Small => ScreenKind::Ms320x240,
            Self::Large => ScreenKind::Ms360x960,
        }
    }
    pub fn identify(k: ScreenKind) -> Result<Self, String> {
        PANELS
            .into_iter()
            .find(|p| p.kind() == k)
            .ok_or("未知的屏幕型号".into())
    }
    pub fn parse(key: &str) -> Result<Option<Self>, String> {
        match key.to_ascii_lowercase().as_str() {
            "small" | "mcvka08" => Ok(Some(Self::Small)),
            "large" | "mcvkc03" => Ok(Some(Self::Large)),
            "all" => Ok(None),
            _ => Err("屏幕必须为 small、large 或 all".into()),
        }
    }
}
fn native(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}
fn object(name: &str) -> HSTRING {
    HSTRING::from(format!("Local\\MythCoolStudio1-{name}"))
}
fn event(name: &str, manual: bool) -> Result<OwnedHandle, String> {
    let h =
        unsafe { CreateEventW(None, manual, false, &object(name)) }.map_err(|e| e.to_string())?;
    Ok(unsafe { OwnedHandle::from_raw_handle(h.0) })
}
fn signaled(e: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(native(e), 0) == WAIT_OBJECT_0 }
}
fn signal(e: &OwnedHandle, v: bool) -> Result<(), String> {
    unsafe {
        if v {
            SetEvent(native(e))
        } else {
            ResetEvent(native(e))
        }
    }
    .map_err(|e| e.to_string())
}
pub struct Lock {
    handle: OwnedHandle,
}
pub struct Guard<'a>(&'a Lock, std::marker::PhantomData<*mut ()>);
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(native(&self.0.handle));
        }
    }
}
impl Lock {
    pub fn new(name: &str) -> Result<Self, String> {
        let h = unsafe { CreateMutexW(None, false, &object(name)) }.map_err(|e| e.to_string())?;
        Ok(Self {
            handle: unsafe { OwnedHandle::from_raw_handle(h.0) },
        })
    }
    pub fn acquire(&self, ms: u32) -> Result<Guard<'_>, String> {
        match unsafe { WaitForSingleObject(native(&self.handle), ms) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Guard(self, std::marker::PhantomData)),
            WAIT_TIMEOUT => Err("正在执行另一项操作，请稍后再试".into()),
            _ => Err(std::io::Error::last_os_error().to_string()),
        }
    }
}
/// The interactive launcher can only request the two actions for its own process.
/// Separate event names keep a tray self-test from waking a running controller.
pub struct TrayEvents {
    open: OwnedHandle,
    quit: OwnedHandle,
}
impl TrayEvents {
    pub fn new() -> Result<Self, String> {
        let pid = std::process::id();
        Ok(Self {
            open: event(&format!("desktop-open-{pid}"), false)?,
            quit: event(&format!("desktop-quit-{pid}"), false)?,
        })
    }
    pub fn take_open(&self) -> bool {
        signaled(&self.open)
    }
    pub fn take_quit(&self) -> bool {
        signaled(&self.quit)
    }
}
pub struct Hub {
    pub transfer: Lock,
    suspended: [OwnedHandle; 2],
    changed: OwnedHandle,
    show: OwnedHandle,
    frame_export: OwnedHandle,
}
impl Hub {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            transfer: Lock::new("transfer")?,
            suspended: [event("off-small", true)?, event("off-large", true)?],
            changed: event("changed", false)?,
            show: event("show", false)?,
            frame_export: event("output-preview",false)?,
        })
    }
    pub fn suspended(&self, p: Panel) -> bool {
        signaled(&self.suspended[p.index()])
    }
    pub fn changed(&self) -> bool {
        signaled(&self.changed)
    }
    pub fn show_requested(&self) -> bool {
        signaled(&self.show)
    }
    pub fn request_show(&self) -> Result<(), String> {
        signal(&self.show, true)
    }
    pub fn request_frames(&self)->Result<(),String>{signal(&self.frame_export,true)}
    pub fn frames_requested(&self)->bool{signaled(&self.frame_export)}
    pub fn suspend(&self, p: Panel, v: bool) -> Result<(), String> {
        signal(&self.suspended[p.index()], v)
    }
    pub fn notify(&self) {
        let _ = signal(&self.changed, true);
    }
}
/// Process names only. Never take ownership of or terminate another application.
pub fn competitors() -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let Ok(raw) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return names;
        };
        let handle = OwnedHandle::from_raw_handle(raw.0);
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(native(&handle), &mut entry).is_err() {
            return names;
        }
        loop {
            let n = entry
                .szExeFile
                .iter()
                .position(|&ch| ch == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..n]);
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "mythcool.exe"
                    | "mythcool-controls.exe"
                    | "mythcool-lite.exe"
                    | "mythcool-lite-enhanced.exe"
                    | "mythcoolenhanced.exe"
                    | "mythcoollite-enhanced.exe"
            ) && !names.contains(&name)
            {
                names.push(name);
            }
            if Process32NextW(native(&handle), &mut entry).is_err() {
                break;
            }
        }
    }
    names
}

#[derive(Clone, Debug, Serialize)]
pub struct Device {
    pub id: String,
    pub model: String,
    pub chip: String,
    pub port: Option<u8>,
    pub enabled: Option<bool>,
    pub error: Option<String>,
    pub registers: BTreeMap<String, String>,
    #[serde(rename = "videoCommandConfirmed")]
    pub video_command_confirmed: Option<bool>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub ok: bool,
    pub action: String,
    pub exit: i32,
    pub panels: Vec<Device>,
    pub offline: Vec<String>,
    pub messages: Vec<String>,
}
impl Report {
    pub fn failed(action: &str, e: String) -> Self {
        Self {
            ok: false,
            action: action.to_string(),
            exit: 2,
            panels: vec![],
            offline: vec![],
            messages: vec![e],
        }
    }
}
fn select(
    identities: &[Option<Panel>],
    target: Option<Panel>,
) -> (Vec<Panel>, Vec<Panel>, Vec<Panel>) {
    let mut found = vec![];
    let mut missing = vec![];
    let mut rejected = vec![];
    for p in PANELS {
        if target.is_some_and(|v| v != p) {
            continue;
        }
        match identities.iter().filter(|x| **x == Some(p)).count() {
            0 => missing.push(p),
            1 => found.push(p),
            _ => rejected.push(p),
        }
    }
    (found, missing, rejected)
}
pub fn run(hub: &Hub, action: &str, target: Option<Panel>) -> Report {
    match operate(hub, action, target) {
        Ok(result) => result,
        Err(e) => Report::failed(action, e),
    }
}
fn operate(hub: &Hub, action: &str, target: Option<Panel>) -> Result<Report, String> {
    let request = match action {
        "off" => Some(false),
        "on" => Some(true),
        "status" | "probe" => None,
        _ => return Err("未知的控制命令".into()),
    };
    let _lock = hub.transfer.acquire(21000)?;
    let mut sessions = Vec::new();
    let mut ids = hid::connected_ids()?;
    ids.sort();
    ids.dedup();
    let mut out = Report {
        ok: true,
        action: action.into(),
        exit: 0,
        panels: vec![],
        offline: vec![],
        messages: vec![],
    };
    for id in ids {
        let mut dev = Device {
            id: id.clone(),
            model: String::new(),
            chip: String::new(),
            port: None,
            enabled: None,
            error: None,
            registers: BTreeMap::new(),
            video_command_confirmed: None,
        };
        let result = (|| -> Result<(Panel, PowerSession), String> {
            let mut s = PowerSession::open(&id)?;
            dev.chip = "MS912C".into();
            dev.port = Some(6);
            let p = Panel::identify(s.panel()?.kind)?;
            dev.model = p.name().into();
            Ok((p, s))
        })();
        match result {
            Ok((p, s)) => sessions.push((Some(p), Some(s), dev)),
            Err(err) => {
                dev.error = Some(err);
                sessions.push((None, None, dev));
            }
        }
    }
    let identities = sessions.iter().map(|s| s.0).collect::<Vec<_>>();
    let (found, missing, rejected) = select(&identities, target);
    for p in missing {
        out.offline.push(p.name().into());
        out.messages
            .push(format!("{} 未连接或未通过识别", p.name()));
    }
    if found.is_empty() {
        out.exit = 2
    }
    for (panel, session, mut dev) in sessions {
        if let (Some(p), Some(mut s)) = (panel, session) {
            if target.is_some_and(|t| t != p) {
                continue;
            }
            let result = (|| -> Result<(), String> {
                if rejected.contains(&p) {
                    return Err("同型号设备重复，无法唯一定位，已跳过".into());
                }
                if let Some(on) = request {
                    if !on {
                        hub.suspend(p, true)?;
                    }
                    s.set_panel_power(p.kind(), on)?;
                    if p == Panel::Small {
                        dev.video_command_confirmed = Some(true);
                    }
                    if on {
                        hub.suspend(p, false)?;
                    }
                }
                dev.enabled = Some(s.enabled()?);
                if request.is_some() && dev.enabled != request {
                    return Err("操作后的状态与请求不一致".into());
                }
                if action == "probe" {
                    dev.registers = s.diagnostics()?;
                }
                Ok(())
            })();
            if let Err(e) = result {
                dev.error = Some(e);
            }
        }
        if let Some(e) = &dev.error {
            if panel.is_some() || target.is_none() {
                out.exit = out.exit.max(1);
            }
            out.messages.push(format!(
                "{} 操作失败，{e}",
                if dev.model.is_empty() {
                    "未识别设备"
                } else {
                    &dev.model
                }
            ));
        } else {
            let state = if dev.enabled == Some(true) {
                "开启"
            } else {
                "关闭"
            };
            let ack = if dev.video_command_confirmed.is_some() {
                "，视频输出命令已确认"
            } else {
                ""
            };
            out.messages.push(format!("{} 屏闸{state}{ack}", dev.model));
        }
        out.panels.push(dev);
    }
    if request.is_some() {
        hub.notify()
    }
    out.ok = out.exit == 0;
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use Panel::*;
    #[test]
    fn one_offline_does_not_block_other() {
        assert_eq!(
            select(&[Some(Small)], None),
            (vec![Small], vec![Large], vec![])
        );
        assert_eq!(
            select(&[Some(Small)], Some(Large)),
            (vec![], vec![Large], vec![])
        );
    }
    #[test]
    fn duplicates_are_skipped_independently() {
        assert_eq!(
            select(&[Some(Large), None, Some(Small), Some(Small)], None),
            (vec![Large], vec![], vec![Small])
        );
    }
    #[test]
    fn reject_ambiguous_target() {
        assert!(Panel::parse("larger").is_err());
        assert_eq!(Panel::parse("mcvka08"), Ok(Some(Small)));
    }
}
