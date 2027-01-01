//! The poller owns all native counter and ADL handles on one thread.
use libloading::os::windows::Library;
use serde::Serialize;
use std::{
    collections::HashMap,
    ffi::c_void,
    path::PathBuf,
    ptr,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::FILETIME,
        NetworkManagement::IpHelper::*,
        System::{Memory::*, Performance::*, SystemInformation::*, Threading::GetSystemTimes},
    },
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub at: u128,
    pub cpu_name: String,
    pub gpu_name: String,
    pub cpu: Option<f64>,
    pub gpu: Option<u32>,
    pub ram: Option<f64>,
    pub ram_used: Option<f64>,
    pub ram_total: Option<f64>,
    pub gpu_temp: Option<u32>,
    pub cpu_temp: Option<u32>,
    pub cpu_clock: Option<u32>,
    pub cpu_temp_exact: Option<f64>,
    pub cpu_temp_source: Option<String>,
    pub cpu_temp_at: Option<u64>,
    pub cpu_reader_owned: bool,
    pub gpu_clock: Option<u32>,
    pub fan: Option<u32>,
    pub rx: Option<f64>,
    pub tx: Option<f64>,
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
    pub network: String,
    pub uptime: u64,
}
fn cpu_times() -> Option<[u64; 3]> {
    let (mut i, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.ok()?;
    Some([i, k, u].map(|f| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64))
}
fn pct(prev: [u64; 3], cur: [u64; 3]) -> Option<f64> {
    let idle = cur[0].checked_sub(prev[0])?;
    let total = cur[1].checked_sub(prev[1])? + cur[2].checked_sub(prev[2])?;
    (total > 0 && idle <= total).then(|| round(100.0 * (total - idle) as f64 / total as f64))
}
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
struct Network {
    index: u32,
    name: String,
    rx: u64,
    tx: u64,
}
fn network() -> Vec<Network> {
    let mut rows = vec![];
    unsafe {
        let mut table = ptr::null_mut();
        if GetIfTable2(&mut table).0 != 0 || table.is_null() {
            return rows;
        }
        let n = (*table).NumEntries as usize;
        if n < 16384 {
            let data =
                std::slice::from_raw_parts(ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(), n);
            for x in data {
                if x.OperStatus.0 != 1
                    || !matches!(x.Type, 6 | 71)
                    || x.InterfaceAndOperStatusFlags._bitfield & 1 == 0
                {
                    continue;
                }
                let len = x
                    .Alias
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(x.Alias.len());
                rows.push(Network {
                    index: x.InterfaceIndex,
                    name: String::from_utf16_lossy(&x.Alias[..len]),
                    rx: x.InOctets,
                    tx: x.OutOctets,
                });
            }
        }
        FreeMibTable(table.cast());
    }
    rows
}
struct Disk {
    query: PDH_HQUERY,
    clock: Option<PDH_HCOUNTER>,
    read: PDH_HCOUNTER,
    write: PDH_HCOUNTER,
}
impl Disk {
    fn new() -> Option<Self> {
        let mut q = PDH_HQUERY::default();
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                return None;
            }
            let mut disk = Self {
                query: q,
                clock: None,
                read: PDH_HCOUNTER::default(),
                write: PDH_HCOUNTER::default(),
            };
            for (p, h) in [
                (r"\PhysicalDisk(_Total)\Disk Read Bytes/sec", &mut disk.read),
                (
                    r"\PhysicalDisk(_Total)\Disk Write Bytes/sec",
                    &mut disk.write,
                ),
            ] {
                if PdhAddEnglishCounterW(q, &HSTRING::from(p), 0, h) != 0 {
                    return None;
                }
            }
            let mut freq = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(
                q,
                &HSTRING::from(r"\Processor Information(_Total)\Processor Frequency"),
                0,
                &mut freq,
            ) == 0
            {
                disk.clock = Some(freq);
            }
            PdhCollectQueryData(q);
            Some(disk)
        }
    }
    fn sample(&self, m: &mut Metrics) {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return;
            }
            if let Some(h) = self.clock {
                let mut x = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, None, &mut x) == 0
                    && x.CStatus <= 1
                {
                    let rate = x.Anonymous.doubleValue;
                    if (1.0..=20000.0).contains(&rate) {
                        m.cpu_clock = Some(rate.round() as u32)
                    }
                }
            }
            for (h, v) in [
                (self.read, &mut m.disk_read),
                (self.write, &mut m.disk_write),
            ] {
                let mut x = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(h, PDH_FMT_DOUBLE, None, &mut x) == 0
                    && x.CStatus <= 1
                {
                    let n = x.Anonymous.doubleValue;
                    if n.is_finite() && n >= 0.0 {
                        *v = Some(round(n / 1048576.0));
                    }
                }
            }
        }
    }
}
impl Drop for Disk {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

// Public ADL2 read-only API, loaded only from Windows' native system directory.
#[repr(C)]
#[derive(Clone, Copy)]
struct Adapter {
    size: i32,
    index: i32,
    udid: [u8; 256],
    bus: i32,
    device: i32,
    function: i32,
    vendor: i32,
    name: [u8; 256],
    display: [u8; 256],
    present: i32,
    exists: i32,
    driver: [u8; 256],
    ext: [u8; 256],
    pnp: [u8; 256],
    os_index: i32,
}
type Context = *mut c_void;
type Alloc = unsafe extern "C" fn(i32) -> *mut c_void;
type Create = unsafe extern "C" fn(Alloc, i32, *mut Context) -> i32;
type Destroy = unsafe extern "C" fn(Context) -> i32;
type Count = unsafe extern "C" fn(Context, *mut i32) -> i32;
type Info = unsafe extern "C" fn(Context, *mut Adapter, i32) -> i32;
type Query = unsafe extern "C" fn(Context, i32, *mut i32) -> i32;
static ALLOCATIONS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static ADL_GUARD: Mutex<()> = Mutex::new(());
unsafe extern "C" fn allocate(len: i32) -> *mut c_void {
    if !(1..=16777216).contains(&len) {
        return ptr::null_mut();
    }
    let Ok(heap) = GetProcessHeap() else {
        return ptr::null_mut();
    };
    let Ok(mut allocations) = ALLOCATIONS.lock() else {
        return ptr::null_mut();
    };
    let p = HeapAlloc(heap, HEAP_ZERO_MEMORY, len as usize);
    if !p.is_null() {
        allocations.push(p as usize)
    }
    p
}
struct Amd {
    ctx: Context,
    adapters: Vec<(i32, String)>,
    query: Query,
    destroy: Destroy,
    _lib: Library,
    _lock: std::sync::MutexGuard<'static, ()>,
}
impl Drop for Amd {
    fn drop(&mut self) {
        unsafe {
            if !self.ctx.is_null() {
                (self.destroy)(self.ctx);
            }
            if let (Ok(heap), Ok(mut a)) = (GetProcessHeap(), ALLOCATIONS.lock()) {
                for p in a.drain(..) {
                    let _ = HeapFree(heap, HEAP_FLAGS(0), Some(p as *mut c_void));
                }
            }
        }
    }
}
impl Amd {
    fn load() -> Option<Self> {
        let lock = ADL_GUARD.try_lock().ok()?;
        unsafe {
            let mut buffer = [0u16; 512];
            let n = GetSystemDirectoryW(Some(&mut buffer)) as usize;
            if n == 0 || n >= buffer.len() {
                return None;
            }
            let file = PathBuf::from(String::from_utf16_lossy(&buffer[..n])).join("atiadlxx.dll");
            if !file.is_file() {
                return None;
            }
            let lib = Library::load_with_flags(file, 0x100 | 0x800).ok()?;
            let create = *lib.get::<Create>(b"ADL2_Main_Control_Create\0").ok()?;
            let destroy = *lib.get::<Destroy>(b"ADL2_Main_Control_Destroy\0").ok()?;
            let count = *lib
                .get::<Count>(b"ADL2_Adapter_NumberOfAdapters_Get\0")
                .ok()?;
            let info = *lib.get::<Info>(b"ADL2_Adapter_AdapterInfo_Get\0").ok()?;
            let query = *lib.get::<Query>(b"ADL2_New_QueryPMLogData_Get\0").ok()?;
            let mut amd = Self {
                ctx: ptr::null_mut(),
                adapters: vec![],
                query,
                destroy,
                _lib: lib,
                _lock: lock,
            };
            if create(allocate, 1, &mut amd.ctx) != 0 || amd.ctx.is_null() {
                return None;
            }
            let mut num = 0;
            if count(amd.ctx, &mut num) != 0 || !(1..=64).contains(&num) {
                return None;
            }
            let size = std::mem::size_of::<Adapter>() as i32;
            let mut adapters = vec![std::mem::zeroed::<Adapter>(); num as usize];
            for a in &mut adapters {
                a.size = size;
            }
            if info(amd.ctx, adapters.as_mut_ptr(), num * size) != 0 {
                return None;
            }
            let mut buses = Vec::new();
            for a in adapters {
                if a.present == 0 || buses.contains(&a.bus) {
                    continue;
                }
                buses.push(a.bus);
                let end = a.name.iter().position(|&b| b == 0).unwrap_or(256);
                let name = String::from_utf8_lossy(&a.name[..end]).trim().to_owned();
                amd.adapters.push((a.index, name));
            }
            amd.adapters.sort_by_key(|a| !a.1.contains("RX "));
            Some(amd)
        }
    }
    fn sample(&self, m: &mut Metrics) {
        for (index, name) in &self.adapters {
            let mut raw = [0i32; 513];
            raw[0] = std::mem::size_of_val(&raw) as i32;
            if unsafe { (self.query)(self.ctx, *index, raw.as_mut_ptr()) } != 0 {
                continue;
            }
            let value = |i: usize, max: i32| {
                let x = raw[2 + 2 * i];
                (raw[1 + 2 * i] != 0 && (0..=max).contains(&x)).then_some(x as u32)
            };
            m.cpu_temp = m.cpu_temp.or_else(|| value(32, 125).filter(|&v| v > 0));
            if m.gpu_name.is_empty() && (value(19, 100).is_some() || value(8, 125).is_some()) {
                m.gpu_name = name.clone();
                m.gpu = value(19, 100);
                m.gpu_temp = value(8, 125).filter(|&v| v > 0);
                m.gpu_clock = value(1, 10000);
                m.fan = value(14, 30000);
            }
        }
    }
}
pub struct Monitor {
    cpu: String,
    previous: Option<[u64; 3]>,
    network: HashMap<u32, (u64, u64)>,
    instant: Instant,
    disk: Option<Disk>,
    amd: Option<Amd>,
}
impl Monitor {
    pub fn new() -> Self {
        let cpu = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
            .and_then(|k| k.get_value::<String, _>("ProcessorNameString"))
            .unwrap_or_default()
            .trim()
            .to_owned();
        let mut obj = Self {
            cpu,
            previous: None,
            network: HashMap::new(),
            instant: Instant::now(),
            disk: Disk::new(),
            amd: Amd::load(),
        };
        let _ = obj.read();
        obj
    }
    pub fn read(&mut self) -> Metrics {
        let mut m = Metrics {
            at: crate::now_ms(),
            cpu_name: self.cpu.clone(),
            uptime: unsafe { GetTickCount64() } / 1000,
            ..Default::default()
        };
        let new = cpu_times();
        m.cpu = self.previous.zip(new).and_then(|(p, n)| pct(p, n));
        self.previous = new;
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() && mem.ullTotalPhys > 0 {
            let used = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
            m.ram = Some(round(100.0 * used as f64 / mem.ullTotalPhys as f64));
            m.ram_used = Some(round(used as f64 / 1073741824.0));
            m.ram_total = Some(round(mem.ullTotalPhys as f64 / 1073741824.0));
        }
        let elapsed = self.instant.elapsed().as_secs_f64();
        self.instant = Instant::now();
        let mut next = HashMap::new();
        let mut busiest = None;
        for iface in network() {
            if let Some(&(d, u)) = self.network.get(&iface.index) {
                if elapsed > 0.05 && iface.rx >= d && iface.tx >= u {
                    let (rx, tx) = (iface.rx - d, iface.tx - u);
                    if busiest.is_none_or(|b| rx + tx > b) {
                        busiest = Some(rx + tx);
                        m.network = iface.name;
                        m.rx = Some(round(rx as f64 / elapsed / 1048576.0));
                        m.tx = Some(round(tx as f64 / elapsed / 1048576.0));
                    }
                }
            }
            next.insert(iface.index, (iface.rx, iface.tx));
        }
        self.network = next;
        if let Some(disk) = &self.disk {
            disk.sample(&mut m)
        }
        if let Some(amd) = &self.amd {
            amd.sample(&mut m)
        }
        if let Some(t) = m.cpu_temp {
            m.cpu_temp_source = Some("AMD ADL".into());
            m.cpu_temp_exact = Some(t as f64);
            m.cpu_temp_at = Some(m.at as u64);
        }
        if let Some(s) = crate::cpu_sensor::read() {
            m.cpu_reader_owned = s.owner == std::process::id();
            if let Some(degrees) = s.temp {
                m.cpu_temp = Some(degrees.round() as u32);
                m.cpu_temp_exact = Some(degrees);
                m.cpu_temp_source = Some(format!("LibreHardwareMonitor · {}", s.source));
                m.cpu_temp_at = Some(s.at);
            } else if m.cpu_temp.is_none() {
                m.cpu_temp_source = Some(s.source.to_string());
            }
        }
        m
    }
}
pub fn snapshot() -> Metrics {
    let mut monitor = Monitor::new();
    std::thread::sleep(Duration::from_millis(670));
    monitor.read()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_delta() {
        assert_eq!(pct([1, 2, 3], [3, 5, 4]), Some(50.));
        assert_eq!(pct([1, 2, 3], [1, 2, 3]), None);
        assert_eq!(pct([5, 20, 30], [1, 3, 4]), None);
    }
    #[test]
    fn correct_adl_layout() {
        assert_eq!(std::mem::size_of::<Adapter>(), 1572);
    }
}
