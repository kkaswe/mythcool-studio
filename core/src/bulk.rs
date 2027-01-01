//! libusb-win32 public ABI. Uses the existing system driver; no bundled DLL or reset.
use libloading::Library;
use std::{
    ffi::{c_char, c_void},
    ptr,
};
#[repr(C, packed)]
struct Device {
    next: *mut c_void,
    previous: *mut c_void,
    filename: [u8; 512],
    bus: *mut c_void,
    descriptor: [u8; 18],
    configuration: *mut c_void,
    platform: *mut c_void,
    number: u8,
    children_count: u8,
    children: *mut c_void,
}
type Close = unsafe extern "C" fn(*mut c_void) -> i32;
type Write = unsafe extern "C" fn(*mut c_void, i32, *const c_char, i32, i32) -> i32;
type Control = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32, *mut u8, i32, i32) -> i32;
#[repr(C, packed)]
struct Bus {
    next: *mut Bus,
    previous: *mut Bus,
    dirname: [u8; 512],
    devices: *mut Device,
    location: u32,
    root: *mut Device,
}
static ENUMERATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub struct BulkChannel {
    _library: Library,
    _device: Box<Device>,
    handle: *mut c_void,
    close: Close,
    write: Write,
}
// handle and its boxed descriptor move together; one worker owns all I/O.
unsafe impl Send for BulkChannel {}
impl BulkChannel {
    pub fn open(hid_path: &str) -> Result<Self, String> {
        let expected = crate::windows::PowerSession::open(hid_path)?.read_edid()?;
        let library = unsafe { Library::new(crate::native::system_dll("libusb0.dll")?) }
            .map_err(|e| format!("现有 libusb0.dll 不可用：{e}"))?;
        unsafe {
            let init = library
                .get::<unsafe extern "C" fn()>(b"usb_init\0")
                .map_err(|e| e.to_string())?;
            let open = *library
                .get::<unsafe extern "C" fn(*mut Device) -> *mut c_void>(b"usb_open\0")
                .map_err(|e| e.to_string())?;
            let close = *library
                .get::<Close>(b"usb_close\0")
                .map_err(|e| e.to_string())?;
            let write = *library
                .get::<Write>(b"usb_bulk_write\0")
                .map_err(|e| e.to_string())?;
            let claim = *library
                .get::<unsafe extern "C" fn(*mut c_void, i32) -> i32>(b"usb_claim_interface\0")
                .map_err(|e| e.to_string())?;
            let control = *library
                .get::<Control>(b"usb_control_msg\0")
                .map_err(|e| e.to_string())?;
            init();
            let paths = match crate::native::bulk_for_hid(hid_path) {
                Ok(path) => vec![format!("{path}--0x345f-0x9132").into_bytes()],
                Err(_) => {
                    for other in crate::windows::connected_ids()? {
                        if !other.eq_ignore_ascii_case(hid_path)
                            && crate::windows::PowerSession::open(&other)?.read_edid()? == expected
                        {
                            return Err("多个 HID 接口共享相同 EDID，旧驱动无法唯一关联；拒绝按枚举顺序选择".into());
                        }
                    }
                    // Older vendor libusb0 drivers register DOS links rather than PnP interfaces.
                    // Enumerate actual driver links, then compare the ENTIRE EDID through each
                    // control channel. Never pair by index, VID/PID, serial or model alone.
                    let _guard = ENUMERATION.lock().map_err(|e| e.to_string())?;
                    let find_busses = library
                        .get::<unsafe extern "C" fn() -> i32>(b"usb_find_busses\0")
                        .map_err(|e| e.to_string())?;
                    let find_devices = library
                        .get::<unsafe extern "C" fn() -> i32>(b"usb_find_devices\0")
                        .map_err(|e| e.to_string())?;
                    let get_busses = library
                        .get::<unsafe extern "C" fn() -> *mut Bus>(b"usb_get_busses\0")
                        .map_err(|e| e.to_string())?;
                    if find_busses() < 0 || find_devices() < 0 {
                        return Err("libusb0 设备枚举失败".into());
                    }
                    let mut bus = get_busses();
                    let mut paths = Vec::new();
                    let mut budget = 4096;
                    while !bus.is_null() && budget > 0 {
                        budget -= 1;
                        let mut dev = (*bus).devices;
                        while !dev.is_null() && budget > 0 {
                            budget -= 1;
                            let descriptor = (*dev).descriptor;
                            if descriptor[8..12] == [0x5f, 0x34, 0x32, 0x91] {
                                let name = (*dev).filename;
                                let n = name
                                    .iter()
                                    .position(|&b| b == 0)
                                    .ok_or("libusb0 路径未终止")?;
                                paths.push(name[..n].to_vec());
                            }
                            dev = (*dev).next.cast();
                        }
                        bus = (*bus).next;
                    }
                    if budget == 0 {
                        return Err("libusb0 枚举列表超过安全上限".into());
                    }
                    paths
                }
            };
            let mut matches = Vec::new();
            for path in paths {
                if path.len() >= 512 {
                    continue;
                }
                let mut device = Box::new(Device {
                    next: ptr::null_mut(),
                    previous: ptr::null_mut(),
                    filename: [0; 512],
                    bus: ptr::null_mut(),
                    descriptor: [0; 18],
                    configuration: ptr::null_mut(),
                    platform: ptr::null_mut(),
                    number: 0,
                    children_count: 0,
                    children: ptr::null_mut(),
                });
                device.filename[..path.len()].copy_from_slice(&path);
                let handle = open(&mut *device);
                if handle.is_null() {
                    continue;
                }
                if matches_edid(control, handle, &expected) {
                    matches.push((device, handle));
                } else {
                    close(handle);
                }
            }
            if matches.len() != 1 {
                for (_, handle) in matches {
                    close(handle);
                }
                return Err(
                    "无法唯一匹配 HID 与 bulk 的完整 EDID；设备占用、身份重复或断开，拒绝推流"
                        .into(),
                );
            }
            let (device, handle) = matches.pop().unwrap();
            let channel = Self {
                _library: library,
                _device: device,
                handle,
                close,
                write,
            };
            let mut descriptor = [0u8; 18];
            let n = control(
                handle,
                0x80,
                6,
                0x0100,
                0,
                descriptor.as_mut_ptr(),
                18,
                1000,
            );
            if n != 18
                || descriptor[0] != 18
                || descriptor[1] != 1
                || descriptor[8..12] != [0x5f, 0x34, 0x32, 0x91]
            {
                return Err("bulk 标准描述符与绑定的显示设备不一致".into());
            }
            let result = claim(handle, 3);
            if result != 0 {
                return Err(format!("无法声明显示接口 3：{result}"));
            }
            Ok(channel)
        }
    }
    pub fn send(&mut self, packet: &[u8]) -> Result<(), String> {
        for chunk in packet.chunks(0x80000) {
            let n = unsafe {
                (self.write)(
                    self.handle,
                    4,
                    chunk.as_ptr().cast(),
                    chunk.len() as i32,
                    1000,
                )
            };
            if n != chunk.len() as i32 {
                return Err(format!("bulk 帧写入不完整：{n}/{}", chunk.len()));
            }
        }
        let zero = [0u8; 1];
        let n = unsafe { (self.write)(self.handle, 4, zero.as_ptr().cast(), 0, 1000) };
        if n != 0 {
            return Err(format!("bulk 帧结束 ZLP 失败：{n}"));
        }
        Ok(())
    }
}
unsafe fn matches_edid(control: Control, handle: *mut c_void, expected: &[u8]) -> bool {
    let Ok(_lease) = crate::native::ControlLease::acquire("bulk-edid") else {
        return false;
    };
    let mut descriptor = [0u8; 18];
    if unsafe {
        control(
            handle,
            0x80,
            6,
            0x0100,
            0,
            descriptor.as_mut_ptr(),
            18,
            1000,
        )
    } != 18
        || descriptor[8..12] != [0x5f, 0x34, 0x32, 0x91]
    {
        return false;
    }
    // B5 selects a documented read address; there are no writes or init commands.
    let mut edid = Vec::with_capacity(128);
    for offset in (0..128u16).step_by(4) {
        let address = 0xc000 + offset;
        let [hi, lo] = address.to_be_bytes();
        let mut report = [0xb5, hi, lo, 0, 0, 0, 0, 0];
        if unsafe { control(handle, 0x21, 9, 0x0300, 0, report.as_mut_ptr(), 8, 1000) } != 8 {
            return false;
        }
        report = [0; 8];
        if unsafe { control(handle, 0xa1, 1, 0x0300, 0, report.as_mut_ptr(), 8, 1000) } != 8
            || report[..3] != [0xb5, hi, lo]
        {
            return false;
        }
        edid.extend_from_slice(&report[3..7]);
    }
    edid == expected
}
impl Drop for BulkChannel {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
        }
    }
}
