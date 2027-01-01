#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod collection;
mod cpu_sensor;
mod device;
mod gallery;
mod media;
mod official;
mod panel_media;
mod presets;
mod render;
mod schedule;
mod sensors;
mod stream;
mod telemetry;
mod updates;
use device::{Hub, Panel};
use serde_json::{json, Value};
use std::{
    env, fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis()
}
fn local_time() -> windows::Win32::Foundation::SYSTEMTIME {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }
}
fn root() -> Result<PathBuf, String> {
    env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(PathBuf::from)
        .ok_or("无程序目录".into())
}
fn log_event(name: &str, value: &Value) {
    use std::io::Write;
    if let Ok(folder) = root().map(|p| p.join("data")) {
        let _ = fs::create_dir_all(&folder);
        let path = folder.join(format!("{name}.jsonl"));
        if path.metadata().is_ok_and(|m| m.len() > 1536 * 1024) {
            let _ = fs::rename(&path, folder.join(format!("{name}-previous.jsonl")));
        }
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{}", json!({"at":now_ms(),"event":value}));
        }
    }
}
fn usage() -> String {
    "MythCool-Rust.exe [status|probe|on|off] [--screen small|large|all] [--json]\nMythCool-Rust.exe official-list --screen small|large [--json]\nMythCool-Rust.exe official-download --screen small|large <素材编号...> [--json]\nMythCool-Rust.exe videos --screen small|large [--json]\nMythCool-Rust.exe import --screen small|large <本地媒体绝对路径> [--json]\nMythCool-Rust.exe schedule [set 23:00 06:00 enabled|disabled] [--json]\nMythCool-Rust.exe live|metrics|library|sync-presets|rebuild-thumbs|selftest|dial31-preview|cpu-test [--json]\nMythCool-Rust.exe display-test --screen small|large|all [--cpu] [--json]\nMythCool-Rust.exe [--tray] [--play small|large|all] [--cpu]\n无参数启动控制台，--cpu 单独授权读取 CPU 温度，--check-ui 运行只读界面自检".into()
}
fn cli(args: &[String]) -> Result<(i32, Value), String> {
    let a: Vec<_> = args
        .iter()
        .map(String::as_str)
        .filter(|&s| s != "--json")
        .collect();
    match a.as_slice() {
        ["live"] => Ok((0, telemetry::live()?)),
        ["--check-tray"] => {
            let report = app::check_desktop_tray()?;
            Ok((if report["ok"] == true { 0 } else { 1 }, report))
        }
        ["save-media", "--screen", name, key] => {
            let p = Panel::parse(name)?.ok_or("请指定一块屏幕，small 或 large")?;
            let catalog = media::Catalog::load(&root()?)?;
            Ok((0, collection::save(&catalog, p, key)?))
        }
        ["official-list", "--screen", name] => {
            let p=Panel::parse(name)?.ok_or("请选择 large 或 small")?;
            Ok((0,official::Session::default().list(&media::Catalog::load(&root()?)?,p)))
        }
        ["official-download", "--screen", name, keys @ ..] => {
            let p=Panel::parse(name)?.ok_or("请选择 large 或 small")?;
            let keys=keys.iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let mut report=official::Session::default().run(&root()?,"download",p,&keys)?;
            if let Some(obj)=report.as_object_mut(){
                for name in ["items","gallery","listing"]{obj.remove(name);}
            }
            Ok((if report["ok"]==true{0}else{1},report))
        }
        ["new-packs"] => Ok((0, updates::scan(&media::Catalog::load(&root()?)?)?)),
        ["import-new", ids @ ..] => {
            let lock = device::Lock::new("library")?;
            let _guard = lock.acquire(10000)?;
            let mut catalog = media::Catalog::load(&root()?)?;
            let selection = ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            Ok((0, updates::apply(&mut catalog, &selection)?))
        }
        ["check-source"] => Ok((0, updates::online(&root()?, "check", "")?)),
        ["export-frames"] => {
            let live = telemetry::live()?;
            let start = now_ms();
            let task = Hub::new()?;
            task.request_frames()?;
            let result = root()?.join("data/previews/outputs.json");
            for _ in 0..80 {
                std::thread::sleep(Duration::from_millis(100));
                if let Ok(reply) = media::json_read::<Value>(&result) {
                    if reply["pid"] == live["pid"]
                        && reply["at"].as_u64().is_some_and(|v| v as u128 >= start)
                    {
                        return Ok((if reply["ok"] == true { 0 } else { 1 }, reply));
                    }
                }
            }
            Err("未等到运行中的控制台导出画面，请检查安装目录和播放状态".into())
        }
        ["import", "--screen", key, path] => {
            let panel = Panel::parse(key)?.ok_or("请指定导入目标屏幕")?;
            let lock = device::Lock::new("library")?;
            let _guard = lock.acquire(10000)?;
            let mut c = media::Catalog::load(&root()?)?;
            let (id, added) = c.import(std::path::Path::new(path), panel)?;
            Ok((0, json!({"ok":true,"panel":panel,"id":id,"added":added})))
        }
        ["cpu-test"] => {
            let mut control = cpu_sensor::Controller::default();
            let lock = device::Lock::new("temperature-test")?;
            let _guard = lock.acquire(0)?;
            control.start(&root()?)?;
            let mut monitor = sensors::Monitor::new();
            let mut samples = vec![];
            let mut ok = true;
            for _ in 0..6 {
                let m = monitor.read();
                ok &= m.cpu_reader_owned && m.cpu_temp_exact.is_some();
                samples.push(json!({"at":m.cpu_temp_at,"cpu":m.cpu_name,"value":m.cpu_temp_exact,"source":m.cpu_temp_source}));
                std::thread::sleep(Duration::from_millis(1050));
            }
            control.stop()?;
            let closed = cpu_sensor::read().is_none();
            ok &= closed;
            Ok((
                if ok { 0 } else { 1 },
                json!({"ok":ok,"samples":samples,"closed":closed}),
            ))
        }
        ["display-test", "--screen", panel, rest @ ..] if rest.is_empty() || rest == ["--cpu"] => {
            let report = stream::display_test(Panel::parse(panel)?, !rest.is_empty())?;
            Ok((if report["ok"] == true { 0 } else { 1 }, report))
        }
        ["selftest"] => Ok((0, stream::selftest(&media::Catalog::load(&root()?)?)?)),
        ["dial31-preview"] => Ok((
            0,
            stream::preview_painter(&media::Catalog::load(&root()?)?)?,
        )),
        ["rebuild-thumbs"] => {
            let lock = device::Lock::new("library")?;
            let _guard = lock.acquire(10000)?;
            let n = media::Catalog::load(&root()?)?.rebuild_thumbs()?;
            Ok((0, json!({"ok":true,"rebuilt":n})))
        }
        ["sync-presets"] => {
            let lock = device::Lock::new("library")?;
            let _guard = lock.acquire(10000)?;
            let mut c = media::Catalog::load(&root()?)?;
            let r = presets::sync(&mut c)?;
            Ok((if r["ok"] == true { 0 } else { 1 }, r))
        }
        ["videos", "--screen", name] => {
            let p = Panel::parse(name)?.ok_or("请指定一块屏幕，small 或 large")?;
            let c = media::Catalog::load(&root()?)?;
            let settings = render::Settings::load(&c)?;
            Ok((0, c.video_list(p, settings.get(p))?))
        }
        ["library"] => {
            let c = media::Catalog::load(&root()?)?;
            let count = c.check()?;
            Ok((
                0,
                json!({"ok":true,"verified":count,"panelVideos":c.variant_count(),"items":c.list(),"warnings":c.warnings}),
            ))
        }
        ["metrics"] => Ok((
            0,
            json!({"ok":true,"metrics":sensors::snapshot(),"competing":device::competitors()}),
        )),
        ["schedule", rest @ ..] => {
            let change = match rest {
                [] => None,
                ["set", off, on, enabled @ ("enabled" | "disabled")] => Some(schedule::Change {
                    off: off.to_string(),
                    on: on.to_string(),
                    enabled: *enabled == "enabled",
                }),
                _ => return Err(usage()),
            };
            if change.is_none() {
                let mut v = schedule::view();
                let live = v["live"] == true;
                v["ok"] = json!(live);
                return Ok((if live { 0 } else { 3 }, v));
            }
            let status = schedule::access(change)?;
            let v = json!({"ok":true,"live":true,"at":now_ms(),"schedule":status});
            media::atomic(&root()?.join("data/schedule.snapshot.json"), &v)?;
            Ok((0, v))
        }
        ["help" | "--help" | "-h"] => Ok((0, json!({"ok":true,"messages":[usage()]}))),
        [action @ ("status" | "probe" | "on" | "off"), rest @ ..] => {
            let mut target = None;
            match rest {
                [] => {}
                ["--screen", t] => target = Panel::parse(t)?,
                ["--scheduled", off, on] if matches!(*action, "on" | "off") => {
                    let times = schedule::Change {
                        off: off.to_string(),
                        on: on.to_string(),
                        enabled: true,
                    };
                    let t = local_time();
                    if times.should_be_on(t.wHour * 60 + t.wMinute)? != (*action == "on") {
                        let value = json!({"ok":true,"exit":0,"action":action,"panels":[],"skipped":true,"messages":["已错过对应时段，未发出命令"]});
                        log_event("power", &value);
                        return Ok((0, value));
                    }
                }
                _ => return Err(usage()),
            }
            let result = device::run(&Hub::new()?, action, target);
            let value = json!(result);
            if matches!(*action, "on" | "off") {
                log_event("power", &value);
            }
            Ok((result.exit, value))
        }
        _ => Err(usage()),
    }
}
fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty()
        || args == ["--check-ui"]
        || matches!(
            args.first().map(String::as_str),
            Some("--tray" | "--cpu" | "--play")
        )
    {
        let prior = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log_event(
                "startup",
                &json!({"ok":false,"step":"gui","error":info.to_string()}),
            );
            prior(info);
        }));
        match app::start(&args) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                let r = json!({"ok":false,"error":e});
                log_event("startup", &r);
                eprintln!("{r}");
                std::process::exit(4)
            }
        }
    } else {
        let (exit, output) =
            cli(&args).unwrap_or_else(|e| (3, json!({"ok":false,"exit":3,"messages":[e]})));
        if args.iter().any(|s| s == "--json") {
            println!("{output}");
        } else if let Some(msgs) = output["messages"].as_array() {
            for msg in msgs {
                println!("{}", msg.as_str().unwrap_or(""));
            }
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&output).unwrap_or_default()
            );
        }
        std::process::exit(exit);
    }
}
