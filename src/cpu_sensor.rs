//! The studio stays unelevated. Only the pinned, CPU-only reader can request UAC.
use crate::telemetry::Mapping;
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::Read,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::HANDLE,
        System::Threading::{CreateEventW, SetEvent},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_HIDE},
    },
};
const SENSOR: &str = r"Local\MythCool.Cpu.Sensors.v1";
const MAGIC: u32 = 0x3154434d;
const HASH: &str = include_str!("../tools/cpu-helper.sha256");
pub struct Sample {
    pub at: u64,
    pub temp: Option<f64>,
    pub source: &'static str,
    pub owner: u32,
}
fn decode(buf: &[u8; 512], now: u128) -> Option<Sample> {
    let u32at = |i: usize| u32::from_le_bytes(buf[i..i + 4].try_into().unwrap());
    let at = u64::from_le_bytes(buf[8..16].try_into().ok()?);
    if u32at(0) != MAGIC || !matches!(now.checked_sub(at.into()), Some(0..=4500)) || u32at(24) == 0
    {
        return None;
    }
    let milli = u32at(16);
    let code = u32at(20) as i32;
    let source = match code {
        0 => "正在初始化",
        -1 => "传感器连接失败",
        -2 => "未检测到有效的 CPU 温度",
        1 => "Core (Tctl/Tdie)",
        2 => "CPU Package",
        3 => "Tdie",
        4 => "Tctl",
        5 => "Core Average",
        6 => "Core Max",
        _ => return None,
    };
    let temp = if code > 0 {
        if !(1..=125000).contains(&milli) {
            return None;
        }
        Some(milli as f64 / 1000.)
    } else {
        None
    };
    Some(Sample {
        at,
        temp,
        source,
        owner: u32at(28),
    })
}
pub fn read() -> Option<Sample> {
    decode(&Mapping::snapshot::<512>(SENSOR, MAGIC)?, crate::now_ms())
}
#[derive(Default)]
pub struct Controller {
    event: Option<OwnedHandle>,
}
impl Controller {
    pub fn stop(&mut self) -> Result<(), String> {
        if let Some(event) = self.event.take() {
            unsafe { SetEvent(HANDLE(event.as_raw_handle())) }.map_err(|e| e.to_string())?;
            let start = Instant::now();
            while read().is_some_and(|s| s.owner == std::process::id()) {
                if start.elapsed() > Duration::from_secs(5) {
                    self.event = Some(event);
                    return Err("温度采集正在退出，请稍后检查".into());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }
        Ok(())
    }
    pub fn start(&mut self, base: &Path) -> Result<(), String> {
        let pid = std::process::id();
        if let Some(s) = read() {
            return if s.owner == pid && s.temp.is_some() {
                Ok(())
            } else {
                Err("CPU 采集程序正在运行或关闭中，请稍后再试".into())
            };
        }
        self.event.take();
        let folder = base.join("cpu");
        let helper = folder.join("MythCool-Cpu.exe");
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&helper)
            .map_err(|e| format!("CPU 组件未安装或无法打开。{e}"))?;
        if file.metadata().map_err(|e| e.to_string())?.len() > 20 * 1024 * 1024 {
            return Err("CPU 组件长度异常".into());
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let digest = format!("{:X}", Sha256::digest(bytes));
        if digest != HASH.trim() {
            return Err("CPU 组件校验失败，已取消启动".into());
        }
        let files = std::fs::read_dir(&folder).map_err(|e| e.to_string())?;
        for f in files {
            let f = f.map_err(|e| e.to_string())?;
            let name = f.file_name().to_string_lossy().to_ascii_lowercase();
            if !matches!(name.as_str(), "mythcool-cpu.exe" | "cpu-notices.txt") {
                return Err("CPU 目录内有未核验的文件，请使用发布包中的独立组件".into());
            }
        }
        let event_name = HSTRING::from(format!(r"Local\MythCool.Cpu.Stop.{pid}"));
        let handle =
            unsafe { CreateEventW(None, true, false, &event_name) }.map_err(|e| e.to_string())?;
        let event = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        let args = HSTRING::from(format!("--watch {pid}"));
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                &HSTRING::from(helper.as_os_str()),
                &args,
                &HSTRING::from(folder.as_os_str()),
                SW_HIDE,
            )
        };
        if result.0 as isize <= 32 {
            return Err("未取得 CPU 测温授权，其他监控保持运行".into());
        }
        self.event = Some(event);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if let Some(s) = read().filter(|s| s.owner == pid) {
                if s.temp.is_some() {
                    return Ok(());
                }
                if s.source == "传感器连接失败" {
                    let _ = self.stop();
                    return Err("CPU 测温组件初始化失败，请检查传感器和驱动可用性".into());
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let _ = self.stop();
        Err("未在 15 秒内获得有效的 CPU 温度，已停止本次采集".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn record(temp: i32, kind: i32) -> [u8; 512] {
        let mut b = [0; 512];
        b[..4].copy_from_slice(&MAGIC.to_le_bytes());
        b[8..16].copy_from_slice(&10000u64.to_le_bytes());
        b[16..20].copy_from_slice(&temp.to_le_bytes());
        b[20..24].copy_from_slice(&kind.to_le_bytes());
        b[24..28].copy_from_slice(&42u32.to_le_bytes());
        b
    }
    #[test]
    fn valid_package_sensor_and_precision() {
        let s = decode(&record(71875, 1), 10500).unwrap();
        assert_eq!(s.temp, Some(71.875));
        assert_eq!(s.source, "Core (Tctl/Tdie)");
        assert_eq!(
            decode(&record(51000, 2), 10500).unwrap().source,
            "CPU Package"
        );
    }
    #[test]
    fn discard_unavailable_corrupt_and_stale() {
        let b = record(52500, 1);
        assert!(decode(&b, 14501).is_none() && decode(&b, 9999).is_none());
        assert!(decode(&record(0, 0), 10000).unwrap().temp.is_none());
        for temp in [0, -1, 125001, i32::MAX] {
            assert!(decode(&record(temp, 1), 10000).is_none());
        }
        assert!(decode(&record(30000, 7), 10000).is_none());
        let mut wrong = b;
        wrong[0] = 0;
        assert!(decode(&wrong, 10000).is_none());
    }
}
