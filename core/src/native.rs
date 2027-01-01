//! Minimal Windows device-interface enumeration; all queries are read-only.
use std::{ffi::c_void, mem::size_of, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    a: u32,
    b: u16,
    c: u16,
    d: [u8; 8],
}
const HID: Guid = Guid {
    a: 0x4d1e55b2,
    b: 0xf16f,
    c: 0x11cf,
    d: [0x88, 0xcb, 0, 0x11, 0x11, 0, 0, 0x30],
};
const BULK: Guid = Guid {
    a: 0xe3fc78a8,
    b: 0xc15c,
    c: 0x4955,
    d: [0xac, 0xcd, 0xa7, 0x3f, 0x3e, 0xba, 0x16, 0x39],
};
const LIBUSB0: Guid = Guid {
    a: 0x20343a29,
    b: 0x6da1,
    c: 0x4db8,
    d: [0x8a, 0x3c, 0x16, 0xe7, 0x74, 0x05, 0x7b, 0xf5],
};
#[repr(C)]
struct Interface {
    size: u32,
    guid: Guid,
    flags: u32,
    reserved: usize,
}
#[repr(C)]
struct Info {
    size: u32,
    guid: Guid,
    node: u32,
    reserved: usize,
}
#[link(name = "setupapi")]
unsafe extern "system" {
    fn SetupDiGetClassDevsW(
        guid: *const Guid,
        enumerator: *const u16,
        window: *mut c_void,
        flags: u32,
    ) -> *mut c_void;
    fn SetupDiEnumDeviceInterfaces(
        set: *mut c_void,
        info: *const c_void,
        guid: *const Guid,
        index: u32,
        data: *mut Interface,
    ) -> i32;
    fn SetupDiGetDeviceInterfaceDetailW(
        set: *mut c_void,
        data: *const Interface,
        detail: *mut u8,
        size: u32,
        required: *mut u32,
        info: *mut Info,
    ) -> i32;
    fn SetupDiDestroyDeviceInfoList(set: *mut c_void) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn CreateSemaphoreW(
        security: *const c_void,
        initial: i32,
        max: i32,
        name: *const u16,
    ) -> *mut c_void;
    fn WaitForSingleObject(handle: *mut c_void, millis: u32) -> u32;
    fn ReleaseSemaphore(handle: *mut c_void, count: i32, previous: *mut i32) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}
pub struct ControlLease(*mut c_void);
impl ControlLease {
    pub fn acquire(_id: &str) -> Result<Self, String> {
        // Legacy libusb0 links cannot be mapped to a HID identity until their EDID is
        // read. Serialize this short control plane across both transports and panels.
        let name: Vec<u16> = "Local\\MythCoolMSControlV1\0".encode_utf16().collect();
        let handle = unsafe { CreateSemaphoreW(ptr::null(), 1, 1, name.as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if unsafe { WaitForSingleObject(handle, 1000) } != 0 {
            unsafe {
                CloseHandle(handle);
            }
            return Err("屏幕控制通道忙，拒绝交叉发送指令".into());
        }
        Ok(Self(handle))
    }
}
impl Drop for ControlLease {
    fn drop(&mut self) {
        unsafe {
            ReleaseSemaphore(self.0, 1, ptr::null_mut());
            CloseHandle(self.0);
        }
    }
}
pub fn system_dll(name: &str) -> Result<std::path::PathBuf, String> {
    let mut buffer = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), 512) } as usize;
    if n == 0 || n >= 512 {
        return Err("系统目录读取失败".into());
    }
    Ok(std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..n])).join(name))
}
#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Parent(parent: *mut u32, node: u32, flags: u32) -> u32;
    fn CM_Get_Device_IDW(node: u32, buffer: *mut u16, length: u32, flags: u32) -> u32;
}
fn ancestor(mut node: u32) -> Result<String, String> {
    for _ in 0..8 {
        let mut name = [0u16; 512];
        if unsafe { CM_Get_Device_IDW(node, name.as_mut_ptr(), 512, 0) } != 0 {
            return Err("读取 USB 父设备失败".into());
        }
        let s = String::from_utf16_lossy(&name[..name.iter().position(|&x| x == 0).unwrap_or(512)])
            .to_ascii_lowercase();
        if s.starts_with("usb\\vid_345f&pid_9132\\") {
            return Ok(s);
        }
        let mut parent = 0;
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != 0 {
            break;
        }
        node = parent;
    }
    Err("找不到匹配的 USB 复合父设备".into())
}
fn interfaces(guid: Guid) -> Result<Vec<(String, String)>, String> {
    let set = unsafe { SetupDiGetClassDevsW(&guid, ptr::null(), ptr::null_mut(), 0x12) };
    if set as isize == -1 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    struct Set(*mut c_void);
    impl Drop for Set {
        fn drop(&mut self) {
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
    let _guard = Set(set);
    let mut output = Vec::new();
    for index in 0..1024 {
        let mut interface = Interface {
            size: size_of::<Interface>() as u32,
            guid,
            flags: 0,
            reserved: 0,
        };
        if unsafe { SetupDiEnumDeviceInterfaces(set, ptr::null(), &guid, index, &mut interface) }
            == 0
        {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(259) {
                break;
            }
            return Err(e.to_string());
        }
        let mut info = Info {
            size: size_of::<Info>() as u32,
            guid,
            node: 0,
            reserved: 0,
        };
        let mut required = 0;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                set,
                &interface,
                ptr::null_mut(),
                0,
                &mut required,
                &mut info,
            );
        }
        if !(6..=65536).contains(&required) {
            return Err("设备接口路径长度无效".into());
        }
        let mut detail = vec![0u8; required as usize];
        detail[..4]
            .copy_from_slice(&(if size_of::<usize>() == 8 { 8u32 } else { 6u32 }).to_ne_bytes());
        if unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                set,
                &interface,
                detail.as_mut_ptr(),
                required,
                &mut required,
                &mut info,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let utf16: Vec<u16> = detail[4..]
            .chunks_exact(2)
            .map(|b| u16::from_ne_bytes([b[0], b[1]]))
            .take_while(|&x| x != 0)
            .collect();
        let path = String::from_utf16_lossy(&utf16);
        if path.to_ascii_lowercase().contains("vid_345f&pid_9132") {
            if let Ok(parent) = ancestor(info.node) {
                output.push((path, parent));
            }
        }
    }
    Ok(output)
}
pub fn bulk_for_hid(hid_path: &str) -> Result<String, String> {
    let hid = interfaces(HID)?;
    let parent = &hid
        .iter()
        .find(|(p, _)| p.eq_ignore_ascii_case(hid_path))
        .ok_or("HID 身份已消失")?
        .1;
    let mut all = interfaces(BULK)?;
    all.extend(interfaces(LIBUSB0)?);
    let mut matches: Vec<String> = all
        .into_iter()
        .filter(|(path, p)| p == parent && path.to_ascii_lowercase().contains("&mi_03"))
        .map(|(p, _)| p)
        .collect();
    matches.sort();
    matches.dedup();
    if matches.len() != 1 {
        return Err(format!(
            "同一 USB 父设备下应有一个 bulk 接口，实际 {} 个",
            matches.len()
        ));
    }
    Ok(matches[0].clone())
}
