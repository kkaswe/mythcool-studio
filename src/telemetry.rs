//! Read-only snapshots for local tools. No sockets, disk polling or writable RPC.
use serde_json::Value;
use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    sync::atomic::{fence, AtomicU32, Ordering},
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::INVALID_HANDLE_VALUE, System::Memory::*},
};
const LIVE: &str = r"Local\MythCool.Studio.Live.v1";
const SIZE: usize = 16384;
const MAGIC: u32 = 0x314c434d;
pub struct Mapping {
    ptr: MEMORY_MAPPED_VIEW_ADDRESS,
    _handle: OwnedHandle,
}
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.ptr);
        }
    }
}
impl Mapping {
    fn open(name: &str, bytes: usize, writable: bool) -> Option<Self> {
        unsafe {
            let name = HSTRING::from(name);
            let (handle, flags) = if writable {
                (
                    CreateFileMappingW(
                        INVALID_HANDLE_VALUE,
                        None,
                        PAGE_READWRITE,
                        0,
                        bytes as u32,
                        &name,
                    )
                    .ok()?,
                    FILE_MAP_WRITE,
                )
            } else {
                (
                    OpenFileMappingW(FILE_MAP_READ.0, false, &name).ok()?,
                    FILE_MAP_READ,
                )
            };
            let owned = OwnedHandle::from_raw_handle(handle.0);
            let ptr = MapViewOfFile(handle, flags, 0, 0, bytes);
            if ptr.Value.is_null() {
                return None;
            }
            Some(Self {
                ptr,
                _handle: owned,
            })
        }
    }
    pub fn snapshot<const N: usize>(name: &str, magic: u32) -> Option<[u8; N]> {
        if N < 8 || N % 4 != 0 {
            return None;
        }
        let m = Self::open(name, N, false)?;
        let words = unsafe { std::slice::from_raw_parts(m.ptr.Value.cast::<AtomicU32>(), N / 4) };
        for _ in 0..3 {
            let seq = words[1].load(Ordering::Acquire);
            if seq == 0 || seq % 2 != 0 || words[0].load(Ordering::Relaxed) != magic {
                continue;
            }
            let mut data = [0u8; N];
            for (src, bytes) in words.iter().zip(data.chunks_exact_mut(4)) {
                bytes.copy_from_slice(&src.load(Ordering::Relaxed).to_le_bytes());
            }
            fence(Ordering::SeqCst);
            if seq == words[1].load(Ordering::Acquire) {
                return Some(data);
            }
        }
        None
    }
    pub fn create() -> Option<Self> {
        Self::open(LIVE, SIZE, true)
    }
    pub fn publish(&self, value: &Value) {
        let Ok(data) = serde_json::to_vec(value) else {
            return;
        };
        if data.len() > SIZE - 12 {
            return;
        }
        let words =
            unsafe { std::slice::from_raw_parts(self.ptr.Value.cast::<AtomicU32>(), SIZE / 4) };
        let odd = words[1].load(Ordering::Relaxed).wrapping_add(1) | 1;
        words[1].store(odd, Ordering::SeqCst);
        words[0].store(MAGIC, Ordering::Relaxed);
        words[2].store(data.len() as u32, Ordering::Relaxed);
        for (w, bytes) in words[3..].iter().zip(data.chunks(4)) {
            let mut block = [0; 4];
            block[..bytes.len()].copy_from_slice(bytes);
            w.store(u32::from_le_bytes(block), Ordering::Relaxed);
        }
        words[1].store(odd.wrapping_add(1), Ordering::Release);
    }
}
pub fn live() -> Result<Value, String> {
    let buf = Mapping::snapshot::<SIZE>(LIVE, MAGIC).ok_or("未检测到正在运行的 1.2 控制台")?;
    let len = u32::from_le_bytes(buf[8..12].try_into().unwrap()) as usize;
    let data = buf[12..].get(..len).ok_or("控制台状态长度无效")?;
    let value: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let at = value["at"].as_u64().ok_or("缺少采样时间")? as u128;
    if !matches!(crate::now_ms().checked_sub(at), Some(0..=6000)) {
        return Err("控制台采样已过期".into());
    }
    Ok(value)
}
