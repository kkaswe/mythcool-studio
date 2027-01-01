//! Offline content discovery and opt-in official distribution checks.
//! No URL, path, program name or command line is accepted from the WebView.
use crate::{
    gallery,
    media::{self, Catalog},
    presets, schedule,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, Read, Write},
    path::{Path, PathBuf},
};

fn fingerprint(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn request(action: &str, revision: &str) -> Result<String, String> {
    match (action, revision) {
        ("check", "") => Ok("MCSLIB1 check".into()),
        ("fetch", s) if s.len() == 10 && s.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(format!("MCSLIB1 fetch {s}"))
        }
        _ => Err("请先检查并选择新版本".into()),
    }
}
pub fn online(_base: &Path, action: &str, revision: &str) -> Result<Value, String> {
    let msg = request(action, revision)?;
    if std::env::var("MYTHCOOL_SESSION_RESOURCES").as_deref() != Ok("1") {
        return Err("联网检查需要使用启动双屏.cmd 打开的控制台。离线浏览和保存不受影响。".into());
    }
    let _guard = schedule::SERIAL.lock().map_err(|_| "启动器通道不可用")?;
    {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{msg}")
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
    }
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .take(16384)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "未收到官方更新信息")?;
    if v["ok"] != true {
        return Err(v["error"].as_str().unwrap_or("联网检查未完成").into());
    }
    Ok(v)
}
struct Candidate {
    path: PathBuf,
    version: String,
    dial: Option<u32>,
    source: &'static str,
    count: usize,
    bytes: u64,
}
fn known_hashes(c: &Catalog) -> Result<BTreeSet<String>, String> {
    let mut h = BTreeSet::new();
    let preset = media::json_read::<Value>(&c.base.join("media/presets.json"))?;
    let old = gallery::get(&c.base);
    if let Some(s) = old["sha256"].as_str() {
        h.insert(s.to_string());
    }
    if let Some(packages) = preset["packages"].as_array() {
        for p in packages {
            if let Some(s) = p["sha256"].as_str() {
                h.insert(s.to_string());
            }
        }
    }
    let offline = media::json_read::<Value>(&c.base.join("media/offline.json"))?;
    if let Some(rows) = offline["knownWebapps"].as_array() {
        h.extend(rows.iter().filter_map(|v| v.as_str().map(str::to_owned)))
    }
    let accepted = media::json_read::<Vec<String>>(&c.base.join("data/accepted-packs.json"))?;
    h.extend(accepted);
    Ok(h)
}
fn known_media(c: &Catalog) -> BTreeSet<String> {
    let mut content = BTreeSet::new();
    for a in c.rows() {
        content.insert(a.sha256.clone());
        if let Some(h) = a.source["entrySha256"].as_str() {
            content.insert(h.to_string());
        }
    }
    let g = gallery::get(&c.base);
    for v in g["views"].as_array().into_iter().flatten() {
        if let Some(r) = v["images"].as_object() {
            for i in r.values() {
                if let Some(s) = i["sha256"].as_str() {
                    content.insert(s.to_string());
                }
            }
        }
    }
    for m in g["monitorExamples"].as_array().into_iter().flatten() {
        if let Some(s) = m["sha256"].as_str() {
            content.insert(s.to_string());
        }
    }
    content
}
fn candidates(c: &Catalog) -> Result<BTreeMap<String, Candidate>, String> {
    let mut h = known_hashes(c)?;
    let existing = known_media(c);
    let mut items = Vec::new();
    if let Ok((installed, app)) = presets::installed() {
        for (id, version, path) in installed {
            items.push((Some(id), version, path, "本机客户端", None));
        }
        if let Some((version, path)) = app {
            items.push((None, version, path, "本机客户端", None));
        }
    }
    let origin = c.base.join("data/official");
    let index = media::json_read::<Value>(&origin.join("index.json"))?;
    for row in index["files"].as_array().into_iter().flatten().take(128) {
        let Some(sha) = row["sha256"].as_str().filter(|s| fingerprint(s)) else {
            continue;
        };
        if h.contains(sha) {
            continue;
        }
        let Some(name) = row["name"].as_str() else {
            continue;
        };
        let num = if name == "webapp" {
            None
        } else if let Some(n) = name
            .strip_prefix("dial")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|n| *n > 0 && *n <= 99999)
        {
            Some(n)
        } else {
            continue;
        };
        let ver = row["version"].as_str().unwrap_or_default();
        if ver.split('.').count() != 4 || !ver.split('.').all(|s| s.parse::<u32>().is_ok()) {
            continue;
        }
        let path = media::rel(&origin, &format!("{sha}.gpk"))?;
        items.push((num, ver.to_owned(), path, "官方新版", Some(sha.to_string())));
    }
    let mut results = BTreeMap::new();
    for (dial, version, path, source, expected) in items.into_iter().take(192) {
        let size = path.metadata().map_err(|e| e.to_string())?.len();
        if !(16..=320 * 1024 * 1024).contains(&size) {
            continue;
        }
        let hash = media::digest(&path)?;
        if let Some(v) = expected {
            if hash != v {
                return Err("本地缓存校验未通过，请重新检查官方包".into());
            }
        }
        if !h.insert(hash.clone()) {
            continue;
        }
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        let entries = presets::entries(&data)?;
        let count = entries
            .iter()
            .filter(|(k, v)| {
                (dial.is_some() || gallery::is_display_file(k))
                    && !existing.contains(&media::sha(v))
            })
            .count();
        if count == 0 {
            continue;
        }
        results.insert(
            hash,
            Candidate {
                path,
                version,
                dial,
                source,
                count,
                bytes: size,
            },
        );
    }
    Ok(results)
}
pub fn scan(c: &Catalog) -> Result<Value, String> {
    let rows=candidates(c)?.iter().map(|(hash,v)|json!({
        "id":hash,"dial":v.dial,"source":v.source,"version":v.version,"count":v.count,"bytes":v.bytes
    })).collect::<Vec<_>>();
    Ok(json!({"ok":true,"items":rows,"networkDownloads":0}))
}
fn selection(ids: &[String]) -> Result<(), String> {
    if ids.is_empty()
        || ids.len() > 96
        || ids.iter().any(|s| !fingerprint(s))
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err("请勾选有效的新资源，最多 96 项".into());
    }
    Ok(())
}
pub fn apply(c: &mut Catalog, ids: &[String]) -> Result<Value, String> {
    selection(ids)?;
    let available = candidates(c)?;
    let mut kinds = BTreeSet::new();
    for hash in ids {
        let candidate = available.get(hash).ok_or("资源已变化，请重新扫描")?;
        if !kinds.insert(candidate.dial) {
            return Err("同一表盘或内置库请选择一个版本".into());
        }
    }
    let path = c.base.join("media/presets.json");
    let accepted = c.base.join("data/accepted-packs.json");
    let mut used = media::json_read::<Vec<String>>(&accepted)?;
    let mut packs = media::json_read::<Value>(&path)?;
    if !packs.is_object() {
        packs = json!({"packages":[]});
    }
    if !packs["packages"].is_array() {
        packs["packages"] = json!([]);
    }
    let mut added = 0;
    for hash in ids {
        let v = &available[hash];
        if media::digest(&v.path)? != *hash {
            return Err("下载文件已被更改，请重新扫描".into());
        }
        if let Some(n) = v.dial {
            let (mut pack, count) = presets::extract(c, n, &v.version, &v.path)?;
            if v.source == "官方新版" {
                pack["origin"] = json!("official-release");
            }
            let list = packs["packages"].as_array_mut().ok_or("包清单无效")?;
            list.retain(|p| p["dial"] != n);
            list.push(pack);
            list.sort_by_key(|r| r["dial"].as_u64());
            packs["count"] = json!(list
                .iter()
                .filter_map(|r| r["assets"].as_array())
                .map(Vec::len)
                .sum::<usize>());
            added += count;
        } else {
            let (new_gallery, count) = gallery::sync(c, &v.version, &v.path)?;
            for (key, field) in [
                ("referenceCount", "views"),
                ("backgroundCount", "backgrounds"),
                ("builtInVideoCount", "videos"),
            ] {
                packs[key] = json!(new_gallery[field].as_array().map_or(0, Vec::len));
            }
            added += count;
        }
        packs["ok"] = json!(true);
        packs["added"] = json!(added);
        media::atomic(&path, &packs)?;
        used.push(hash.clone());
        media::atomic(&accepted, &used)?;
    }
    Ok(
        json!({"ok":true,"added":added,"packs":ids.len(),"items":c.list(),"presets":packs,
      "gallery":gallery::get(&c.base),"layouts":presets::compositions(c,&packs)}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_fixed_operations_and_revision_numbers() {
        assert!(request("check", "").is_ok());
        assert!(request("fetch", "1794188735").is_ok());
        for bad in [
            "",
            "https://example.net/",
            "../0000001",
            "1794188735\n",
            "123456789A",
        ] {
            assert!(request("fetch", bad).is_err());
        }
        assert!(request("install", "1").is_err());
        assert!(request("check", "1").is_err());
    }
    #[test]
    fn only_checked_hashes_no_paths_or_repeats() {
        let a = "a".repeat(64);
        assert!(selection(&[a.clone()]).is_ok());
        assert!(selection(&[]).is_err());
        assert!(selection(&[a.clone(), a]).is_err());
        assert!(selection(&["../x.gpk".into()]).is_err());
    }
}
