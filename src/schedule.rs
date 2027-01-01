//! Work on the two existing daily Windows tasks. Never add a second timer.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const TASKS: [(&str, &str); 2] = [("MythCool-Screen-Off", "off"), ("MythCool-Screen-On", "on")];
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub name: String,
    pub time: String,
    pub enabled: bool,
    pub executable: String,
    pub arguments: String,
    pub here: bool,
    pub last_result: i32,
    pub catch_up: bool,
    pub wake: bool,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Status {
    pub off: Info,
    pub on: Info,
    pub backup: Option<String>,
}
#[derive(Deserialize, Debug, Clone)]
pub struct Change {
    pub off: String,
    pub on: String,
    pub enabled: bool,
}
pub fn minute(s: &str) -> Result<u16, String> {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit()) {
        return Err("时间应为 24 小时制 HH:MM".into());
    }
    let h = (b[0] - 48) * 10 + b[1] - 48;
    let m = (b[3] - 48) * 10 + b[4] - 48;
    if h > 23 || m > 59 {
        return Err("小时或分钟超出范围".into());
    }
    Ok((h as u16) * 60 + m as u16)
}
impl Change {
    pub fn validate(&self) -> Result<(), String> {
        if minute(&self.off)? == minute(&self.on)? {
            return Err("开屏与关屏时间不能相同".into());
        }
        Ok(())
    }
    pub fn should_be_on(&self, now: u16) -> Result<bool, String> {
        self.validate()?;
        let on = minute(&self.on)?;
        let off = minute(&self.off)?;
        Ok(if on < off {
            now >= on && now < off
        } else {
            now >= on || now < off
        })
    }
}
fn boundary(b: &str, t: &str) -> Result<String, String> {
    minute(t)?;
    let (date, time) = b.split_once('T').ok_or("原任务的起始日期无效")?;
    if date.len() != 10 || !date.chars().all(|c| c.is_ascii_digit() || c == '-') || time.len() < 5 {
        return Err("不支持的日期格式".into());
    }
    let z = time.find(['+', '-', 'Z']).map(|i| &time[i..]).unwrap_or("");
    if !matches!(z, "" | "+08:00") {
        return Err("仅支持本机时间或东八区定时".into());
    }
    Ok(format!("{date}T{t}:00{z}"))
}
fn same_exe(a: &str, b: &Path) -> bool {
    fn norm(s: &str) -> String {
        s.trim_matches('"')
            .trim_start_matches(r"\\?\")
            .replace('/', r"\")
            .to_lowercase()
    }
    norm(a) == norm(&b.to_string_lossy())
}
// Read only a single daily trigger and a single interactive action.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Def {
    principals: Principals,
    settings: Settings,
    triggers: Triggers,
    actions: Actions,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Principals {
    principal: Principal,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Principal {
    logon_type: String,
    run_level: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Settings {
    enabled: Option<bool>,
    wake_to_run: Option<bool>,
    start_when_available: Option<bool>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Triggers {
    calendar_trigger: Daily,
    #[serde(rename = "$value", default)]
    other: Vec<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Daily {
    start_boundary: String,
    end_boundary: Option<String>,
    random_delay: Option<String>,
    enabled: Option<bool>,
    schedule_by_day: Days,
    repetition: Option<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Days {
    days_interval: u8,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Actions {
    exec: Exec,
    #[serde(rename = "$value", default)]
    other: Vec<serde::de::IgnoredAny>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Exec {
    command: String,
    arguments: String,
}
struct Current {
    info: Info,
    xml: String,
}
fn decode(b: &[u8]) -> Result<String, String> {
    if b.starts_with(&[255, 254]) || b.get(1) == Some(&0) {
        let units = b
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect::<Vec<_>>();
        return String::from_utf16(&units)
            .map(|s| s.trim_start_matches('\u{feff}').to_owned())
            .map_err(|e| e.to_string());
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return Ok(s.trim_start_matches('\u{feff}').to_owned());
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            cp: u32,
            flags: u32,
            buf: *const u8,
            len: i32,
            out: *mut u16,
            max: i32,
        ) -> i32;
    }
    let mut wide = vec![0u16; b.len() + 1];
    let n = unsafe {
        MultiByteToWideChar(
            1,
            0,
            b.as_ptr(),
            b.len() as i32,
            wide.as_mut_ptr(),
            wide.len() as i32,
        )
    };
    if n == 0 {
        return Err("无法读取 Windows 任务文本编码".into());
    }
    Ok(String::from_utf16_lossy(&wide[..n as usize]))
}
fn scheduler(args: &[&str]) -> Result<String, String> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let mut dir = [0u16; 512];
    let n =
        unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut dir)) }
            as usize;
    if n == 0 || n >= dir.len() {
        return Err("系统目录不可用".into());
    }
    let cli = PathBuf::from(String::from_utf16_lossy(&dir[..n])).join("schtasks.exe");
    let o = Command::new(cli)
        .args(args)
        .stdin(Stdio::null())
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!(
            "Windows 任务计划程序未完成操作，{}",
            decode(&o.stderr)?.trim()
        ));
    }
    decode(&o.stdout)
}
fn parse(i: usize, xml: String, exe: &Path, last_result: i32) -> Result<Current, String> {
    let (name, arg) = TASKS[i];
    let data = &xml[xml.find("<Task ").ok_or("未读到任务 XML")?..];
    let def: Def = quick_xml::de::from_str(data).map_err(|e| format!("读取 {name} 失败，{e}"))?;
    let principal = def.principals.principal;
    if principal.logon_type != "InteractiveToken"
        || principal
            .run_level
            .as_deref()
            .is_some_and(|r| r != "LeastPrivilege")
    {
        return Err(format!("{name} 权限类型不匹配，未修改"));
    }
    let trigger = def.triggers.calendar_trigger;
    if trigger.schedule_by_day.days_interval != 1
        || !trigger.enabled.unwrap_or(true)
        || trigger
            .end_boundary
            .as_deref()
            .is_some_and(|s| !s.is_empty())
        || trigger
            .random_delay
            .as_deref()
            .is_some_and(|s| !matches!(s, "" | "PT0S"))
        || trigger.repetition.is_some()
        || !def.triggers.other.is_empty()
        || !def.actions.other.is_empty()
    {
        return Err("任务不是每日单次执行，已保护".into());
    }
    let time = trigger
        .start_boundary
        .get(11..16)
        .ok_or("开始时间无效")?
        .to_owned();
    boundary(&trigger.start_boundary, &time)?;
    let settings = def.settings;
    let executable = def.actions.exec.command;
    let arguments = def.actions.exec.arguments;
    let args: Vec<&str> = arguments.split_whitespace().collect();
    if args.first().copied() != Some(arg)
        || !(args.len() == 1
            || args.len() == 4
                && args[1] == "--scheduled"
                && minute(args[2]).is_ok()
                && minute(args[3]).is_ok())
    {
        return Err(format!("{name} 的启动参数有变，未修改"));
    }
    let info = Info {
        name: name.into(),
        time,
        enabled: settings.enabled.unwrap_or(true),
        here: same_exe(&executable, exe),
        executable,
        arguments,
        last_result,
        catch_up: settings.start_when_available.unwrap_or(false),
        wake: settings.wake_to_run.unwrap_or(false),
    };
    Ok(Current { info, xml })
}
fn read_cli(i: usize, exe: &Path) -> Result<Current, String> {
    let name = TASKS[i].0;
    let path = format!(r"\{name}");
    let xml = scheduler(&["/Query", "/TN", &path, "/XML"])?;
    let csv = scheduler(&["/Query", "/TN", &path, "/FO", "CSV", "/NH", "/V"])?;
    let result = csv
        .lines()
        .find(|l| l.contains(name))
        .and_then(|s| s.split("\",\"").nth(6))
        .and_then(|x| x.trim().parse::<i32>().ok())
        .unwrap_or(-1);
    parse(i, xml, exe, result)
}
fn backup(c: &[Current; 2], base: &Path) -> Result<PathBuf, String> {
    let dir = base
        .join("data")
        .join("task-backups")
        .join(crate::now_ms().to_string());
    fs::create_dir_all(&dir).map_err(|e| format!("定时任务未备份，取消更新。{e}"))?;
    for t in c {
        let bytes: Vec<u8> = std::iter::once(0xfeffu16)
            .chain(t.xml.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(dir.join(format!("{}.xml", t.info.name)), bytes).map_err(|e| e.to_string())?;
    }
    Ok(dir)
}
// Keep COM initialization off Tauri's STA and keep the complete transaction under the same mutex.
fn with_scheduler<T: Send + 'static>(
    work: impl FnOnce(windows::Win32::System::TaskScheduler::ITaskFolder) -> Result<T, String>
        + Send
        + 'static,
) -> Result<T, String> {
    use windows::{
        core::BSTR,
        Win32::System::{Com::*, TaskScheduler::*, Variant::VARIANT},
    };
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| format!("初始化 COM 失败，{e}"))?;
        let _com = Com;
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("创建任务服务失败，{e}"))?;
        let empty = VARIANT::default();
        service
            .Connect(&empty, &empty, &empty, &empty)
            .map_err(|e| format!("连接任务服务失败，{e}"))?;
        let folder = service
            .GetFolder(&BSTR::from(r"\"))
            .map_err(|e| format!("打开根目录失败，{e}"))?;
        work(folder)
    })
    .join()
    .map_err(|_| "任务计划程序线程异常".to_string())?
}
fn read(i: usize, exe: &Path) -> Result<Current, String> {
    let pair = with_scheduler(move |folder| unsafe {
        let task = folder
            .GetTask(&TASKS[i].0.into())
            .map_err(|e| format!("读取 {} 失败，{e}", TASKS[i].0))?;
        Ok((
            task.Xml()
                .map_err(|e| format!("读取定义失败，{e}"))?
                .to_string(),
            task.LastTaskResult()
                .map_err(|e| format!("读取执行结果失败，{e}"))?,
        ))
    });
    match pair {
        Ok((xml, result)) => parse(i, xml, exe, result),
        Err(e) => read_cli(i, exe).map_err(|c| format!("Windows 计划任务读取失败，{e}。{c}")),
    }
}
fn update(i: usize, info: &Info, prior: &Info, expected_xml: Option<String>) -> Result<(), String> {
    use windows::{
        core::{Interface, BSTR},
        Win32::{
            Foundation::{VARIANT_FALSE, VARIANT_TRUE},
            System::{TaskScheduler::*, Variant::VARIANT},
        },
    };
    let info = info.clone();
    let prior = prior.clone();
    with_scheduler(move |folder| unsafe {
        let name = BSTR::from(TASKS[i].0);
        let current = folder.GetTask(&name).map_err(|e| e.to_string())?;
        let xml = current.Xml().map_err(|e| e.to_string())?.to_string();
        let parsed = parse(i, xml, Path::new(&prior.executable), 0)?;
        if !matches_target(&parsed.info, &prior)
            || expected_xml.as_ref().is_some_and(|xml| xml != &parsed.xml)
        {
            return Err("任务已被其他程序修改，请刷新重试".into());
        }
        let def = current.Definition().map_err(|e| e.to_string())?;
        let trigger = def
            .Triggers()
            .and_then(|x| x.get_Item(1))
            .map_err(|e| e.to_string())?;
        let exec: IExecAction = def
            .Actions()
            .and_then(|x| x.get_Item(1))
            .and_then(|a| a.cast())
            .map_err(|e| e.to_string())?;
        let mut start = BSTR::default();
        trigger
            .StartBoundary(&mut start)
            .map_err(|e| e.to_string())?;
        let adjusted = boundary(&start.to_string(), &info.time)?;
        trigger
            .SetStartBoundary(&BSTR::from(adjusted.as_str()))
            .map_err(|e| e.to_string())?;
        exec.SetPath(&BSTR::from(info.executable.as_str()))
            .map_err(|e| e.to_string())?;
        exec.SetArguments(&BSTR::from(info.arguments.as_str()))
            .map_err(|e| e.to_string())?;
        def.Settings()
            .and_then(|s| {
                s.SetEnabled(if info.enabled {
                    VARIANT_TRUE
                } else {
                    VARIANT_FALSE
                })
            })
            .map_err(|e| e.to_string())?;
        let empty = VARIANT::default();
        folder
            .RegisterTaskDefinition(
                &name,
                &def,
                TASK_UPDATE.0,
                &empty,
                &empty,
                TASK_LOGON_INTERACTIVE_TOKEN,
                &empty,
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    })
}
fn matches_target(info: &Info, desired: &Info) -> bool {
    info.enabled == desired.enabled
        && info.time == desired.time
        && same_exe(&info.executable, Path::new(&desired.executable))
        && info.arguments == desired.arguments
        && info.wake == desired.wake
        && info.catch_up == desired.catch_up
}
// Use the same user-level PowerShell 7 manager as the standalone settings tool.
// No elevation or execution policy changes. Only the matching, bundled script is run.
fn pwsh_tool() -> Option<(PathBuf, PathBuf)> {
    let script = crate::root().ok()?.join("ScreenSchedule.ps1");
    if fs::read(&script).ok()?.as_slice() != include_bytes!("../tools/ScreenSchedule.ps1") {
        return None;
    }
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from)?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let powershell = [
        pf.join("WindowsApps/Microsoft.PowerShell_7.6.6.0_x64__8wekyb3d8bbwe/pwsh.exe"),
        pf.join("PowerShell/7/pwsh.exe"),
        local.join("Microsoft/WindowsApps/Microsoft.PowerShell_8wekyb3d8bbwe/pwsh.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())?;
    Some((powershell, script))
}
fn powershell(
    (powershell, script): (PathBuf, PathBuf),
    change: Option<&Change>,
) -> Result<Status, String> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let mut cmd = Command::new(powershell);
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-File"])
        .arg(&script);
    if let Some(c) = change {
        c.validate()?;
        cmd.args([
            "-Apply",
            "-OffAt",
            &c.off,
            "-OnAt",
            &c.on,
            "-State",
            if c.enabled { "enabled" } else { "disabled" },
        ]);
    }
    let out = cmd
        .stdin(Stdio::null())
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| format!("无法打开定时设置工具，{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        if change.is_some() {
            return Err(format!(
                "定时工具返回错误，请核验任务和备份。{}",
                err.trim().chars().take(600).collect::<String>()
            ));
        }
        return Err(format!(
            "PowerShell 7 未能读取这两条计划任务。{}",
            err.trim().chars().take(320).collect::<String>()
        ));
    }
    #[derive(Deserialize)]
    struct Reply {
        live: bool,
        schedule: Status,
    }
    let data: Reply = serde_json::from_slice(&out.stdout).map_err(|_| "定时工具未返回有效记录")?;
    if !data.live || data.schedule.off.name != TASKS[0].0 || data.schedule.on.name != TASKS[1].0 {
        return Err("定时工具的任务名称不匹配".into());
    }
    minute(&data.schedule.off.time)?;
    minute(&data.schedule.on.time)?;
    Ok(data.schedule)
}
// Optional, non-admin PowerShell launcher. This is a private request/response stream
// inherited from Start-Studio.ps1, with no listening port or persistent process.
pub(crate) static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn session(change: Option<&Change>) -> Result<Status, String> {
    use std::io::{BufRead, Read, Write};
    let _guard = SERIAL.lock().map_err(|_| "任务通道不可用")?;
    let request = if let Some(c) = change {
        c.validate()?;
        format!(
            "set {} {} {}",
            c.off,
            c.on,
            if c.enabled { "enabled" } else { "disabled" }
        )
    } else {
        "read".to_string()
    };
    {
        let mut out = std::io::stdout().lock();
        writeln!(out, "MCSTASK1 {request}")
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
    }
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .take(32768)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let reply: serde_json::Value =
        serde_json::from_str(line.trim()).map_err(|_| "Windows 定时工具未返回完整数据")?;
    if reply["live"] != true {
        return Err(reply["error"]
            .as_str()
            .unwrap_or("Windows 定时工具当前不可用")
            .to_string());
    }
    let mut status: Status =
        serde_json::from_value(reply["schedule"].clone()).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    for (i, current) in [&mut status.off, &mut status.on].into_iter().enumerate() {
        minute(&current.time)?;
        current.here = same_exe(&current.executable, &exe);
        if current.name != TASKS[i].0
            || current.wake
            || current.catch_up != (i == 1)
            || current.arguments.split_whitespace().next() != Some(TASKS[i].1)
        {
            return Err("定时工具返回了无法核验的任务".into());
        }
        if let Some(c) = change {
            if !current.here
                || current.enabled != c.enabled
                || current.time != if i == 0 { &c.off } else { &c.on }.as_str()
                || current.arguments != format!("{} --scheduled {} {}", TASKS[i].1, c.off, c.on)
            {
                return Err("两项定时与提交的设置不一致，请再次核验".into());
            }
        }
    }
    Ok(status)
}
pub fn access(change: Option<Change>) -> Result<Status, String> {
    if std::env::var("MYTHCOOL_SESSION_TASKS").as_deref() == Ok("1") {
        return session(change.as_ref());
    }
    if let Some(c) = &change {
        c.validate()?;
        // Never retry a failed write through a second backend.
        if with_scheduler(|_| Ok(())).is_err() {
            if let Some(tool) = pwsh_tool() {
                return powershell(tool, Some(c));
            }
        }
        return native_access(change);
    }
    match native_access(None) {
        Ok(v) => Ok(v),
        Err(e) => {
            if let Some(tool) = pwsh_tool() {
                return powershell(tool, None).map_err(|other| format!("{e} {other}"));
            }
            Err(e)
        }
    }
}
fn native_access(change: Option<Change>) -> Result<Status, String> {
    if let Some(opts) = &change {
        opts.validate()?
    }
    let mutex = crate::device::Lock::new("schedule")?;
    let _serial = mutex.acquire(15000)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = [read(0, &exe)?, read(1, &exe)?];
    let Some(opts) = change else {
        return Ok(Status {
            off: old[0].info.clone(),
            on: old[1].info.clone(),
            backup: None,
        });
    };
    let mut desired = [old[0].info.clone(), old[1].info.clone()];
    for (i, t) in desired.iter_mut().enumerate() {
        let file = Path::new(t.executable.trim_matches('"'))
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(file.as_str(), "mythcool-screen.exe" | "mythcool-rust.exe")
            || t.wake
            || t.catch_up != (i == 1)
        {
            return Err(format!("{} 原配置已更改，已保护", t.name));
        }
        t.time = if i == 0 {
            opts.off.clone()
        } else {
            opts.on.clone()
        };
        t.enabled = opts.enabled;
        t.executable = exe.to_string_lossy().to_string();
        t.arguments = format!("{} --scheduled {} {}", TASKS[i].1, opts.off, opts.on);
    }
    if (0..2).all(|i| matches_target(&old[i].info, &desired[i])) {
        return Ok(Status {
            off: old[0].info.clone(),
            on: old[1].info.clone(),
            backup: None,
        });
    }
    let backup = backup(&old, exe.parent().ok_or("无可用目录")?)?;
    let mut touched = vec![];
    let perform = (|| -> Result<Status, String> {
        for i in 0..2 {
            if read(i, &exe)?.xml != old[i].xml {
                return Err("任务已被其他程序修改，请刷新重试".into());
            }
            if matches_target(&old[i].info, &desired[i]) {
                continue;
            }
            update(i, &desired[i], &old[i].info, Some(old[i].xml.clone()))?;
            touched.push(i);
        }
        let a = read(0, &exe)?.info;
        let b = read(1, &exe)?.info;
        if !matches_target(&a, &desired[0]) || !matches_target(&b, &desired[1]) {
            return Err("任务回读校验失败".into());
        }
        Ok(Status {
            off: a,
            on: b,
            backup: Some(backup.display().to_string()),
        })
    })();
    if let Err(e) = perform {
        let mut failures = Vec::new();
        for i in touched.into_iter().rev() {
            let previous = &old[i].info;
            if update(i, previous, &desired[i], None).is_err()
                || !read(i, &exe).is_ok_and(|r| matches_target(&r.info, previous))
            {
                failures.push(previous.name.clone());
            }
        }
        if !failures.is_empty() {
            return Err(format!(
                "{e}。{} 回滚失败，备份位于 {}",
                failures.join("，"),
                backup.display()
            ));
        }
        return Err(format!("{e}。已保留原定时设置。"));
    }
    perform
}
pub fn view() -> serde_json::Value {
    use serde_json::json;
    let file = crate::root()
        .ok()
        .map(|p| p.join("data/schedule.snapshot.json"));
    match access(None) {
        Ok(status) => {
            let value = json!({"schedule":status,"at":crate::now_ms(),"live":true});
            if let Some(path) = file {
                let _ = crate::media::atomic(&path, &value);
            }
            value
        }
        Err(e) => {
            let mut value = file
                .as_ref()
                .and_then(|p| crate::media::json_read::<serde_json::Value>(p).ok())
                .filter(|v| v.is_object())
                .unwrap_or_else(|| json!({}));
            value["live"] = json!(false);
            value["error"] = json!(e);
            value
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn avoids_missed_wakeup_at_night() {
        let s = Change {
            on: "06:00".into(),
            off: "23:00".into(),
            enabled: true,
        };
        for (t, v) in [
            (0, false),
            (359, false),
            (360, true),
            (1379, true),
            (1380, false),
            (1439, false),
        ] {
            assert_eq!(s.should_be_on(t), Ok(v));
        }
    }
    #[test]
    fn handles_night_shift() {
        let s = Change {
            on: "22:15".into(),
            off: "06:15".into(),
            enabled: true,
        };
        assert!(s.should_be_on(0).unwrap());
        assert!(!s.should_be_on(375).unwrap());
        assert!(s.should_be_on(1335).unwrap());
    }
    #[test]
    fn invalid_times_are_rejected() {
        for t in [
            "23:60",
            "24:00",
            "23 00",
            "a1:30",
            "1:00",
            "０２:００",
            "00:00:00",
        ] {
            assert!(minute(t).is_err())
        }
        assert!(Change {
            off: "00:00".into(),
            on: "00:00".into(),
            enabled: true
        }
        .validate()
        .is_err());
    }
    #[test]
    fn keep_zone() {
        assert_eq!(
            boundary("2026-12-09T22:00:00+08:00", "23:00").unwrap(),
            "2026-12-09T23:00:00+08:00"
        );
        assert!(boundary("2026-12-09T22:00:00Z", "07:00").is_err());
    }
    #[test]
    fn parse_windows_xml() {
        let task = r#"<?xml version="1.0" encoding="UTF-16"?><Task xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task" version="1.3">
   <Principals><Principal id="User"><LogonType>InteractiveToken</LogonType></Principal></Principals>
   <Settings><Enabled>true</Enabled><StartWhenAvailable>true</StartWhenAvailable></Settings>
   <Triggers><CalendarTrigger><StartBoundary>2026-12-09T06:00:00+08:00</StartBoundary><ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger></Triggers>
   <Actions Context="User"><Exec><Command>E:\Test\MythCool-Rust.exe</Command><Arguments>on --scheduled 23:00 06:00</Arguments></Exec></Actions></Task>"#;
        let p = Path::new(r"E:\Test\MythCool-Rust.exe");
        let parsed = parse(1, task.into(), p, 0).unwrap();
        assert!(parsed.info.here && parsed.info.catch_up && parsed.info.enabled);
        assert!(parse(0, task.into(), p, 0).is_err());
        assert!(parse(1, task.replace("InteractiveToken", "ServiceAccount"), p, 0).is_err());
        assert!(parse(
            1,
            task.replace("</Triggers>", "<BootTrigger/></Triggers>"),
            p,
            0
        )
        .is_err());
    }
}
