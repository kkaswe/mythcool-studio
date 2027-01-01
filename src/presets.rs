//! Imports visible display media from skin packs saved by the official client.
//! Only regular entries with zipped:0 are supported. No code or active content is loaded.
use crate::media::{self, Catalog, Temp};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
const APP: &str = "bd41175b47bf495092afff37c016a8e3";
fn u32le(b: &[u8], i: usize) -> Result<usize, String> {
    let a: [u8; 4] = b
        .get(i..i + 4)
        .ok_or("表盘包文件头不完整")?
        .try_into()
        .map_err(|_| "无效数值")?;
    Ok(u32::from_le_bytes(a) as usize)
}
fn node<'a>(
    header: &Value,
    bytes: &'a [u8],
    dir: &str,
    out: &mut BTreeMap<String, &'a [u8]>,
    depth: u8,
) -> Result<(), String> {
    if depth > 22 || out.len() > 2000 {
        return Err("包目录超出限制".into());
    }
    let files = header["files"].as_object().ok_or("表盘目录不存在")?;
    for (key, item) in files {
        if key.is_empty()
            || key == ".."
            || key == "."
            || key.contains([':', '\\', '/', '\0'])
            || key.len() > 240
        {
            return Err("表盘资源名称无效".into());
        }
        if item.get("files").is_some() {
            node(item, bytes, &format!("{dir}{key}/"), out, depth + 1)?;
            continue;
        }
        if item["zipped"].as_u64() != Some(0)
            || !media::EXTENSIONS.contains(&media::ext(Path::new(key)).as_str())
        {
            continue;
        }
        let offset = item["offset"]
            .as_str()
            .and_then(|x| x.parse::<usize>().ok())
            .or_else(|| item["offset"].as_u64().map(|x| x as usize))
            .ok_or("表盘资源偏移量无效")?;
        let size = item["size"].as_u64().ok_or("资源大小无效")? as usize;
        if size == 0 || size > 256 * 1024 * 1024 {
            return Err("表盘素材大小超过限制".into());
        }
        let end = offset.checked_add(size).ok_or("资源长度溢出")?;
        let frame = bytes.get(offset..end).ok_or("表盘还没有下载完整")?;
        out.insert(format!("{dir}{key}"), frame);
    }
    Ok(())
}
pub(crate) fn entries(bytes: &[u8]) -> Result<BTreeMap<String, &[u8]>, String> {
    let base = 8 + u32le(bytes, 4)?;
    let length = u32le(bytes, 12)?;
    if length > 4 * 1024 * 1024 || base < length + 16 || base > bytes.len() {
        return Err("表盘包索引无效".into());
    }
    let header: Value = serde_json::from_slice(bytes.get(16..16 + length).ok_or("表盘目录不完整")?)
        .map_err(|e| e.to_string())?;
    let mut out = BTreeMap::new();
    node(&header, &bytes[base..], "", &mut out, 0)?;
    Ok(out)
}
fn dial_number(f: &Path) -> Option<u32> {
    let file = f.file_name()?.to_str()?.to_ascii_lowercase();
    let num = file.strip_prefix("dial")?.strip_suffix(".gpk")?;
    if num.len() > 5 || !num.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    num.parse().ok()
}
type Installed = (Vec<(u32, String, PathBuf)>, Option<(String, PathBuf)>);
fn version(s: &str) -> Vec<u32> {
    s.split('.').filter_map(|n| n.parse().ok()).collect()
}
pub(crate) fn installed() -> Result<Installed, String> {
    let mut out = BTreeSet::new();
    let mut app = None::<(String, PathBuf)>;
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("找不到本机应用目录")?
        .join("MythCool/Apps")
        .join(APP);
    for v in fs::read_dir(&root)
        .map_err(|e| format!("无法读取官方表盘目录，{e}"))?
        .flatten()
    {
        let name = v.file_name().to_string_lossy().into_owned();
        if name.split('.').count() != 4
            || !name.split('.').all(|n| n.parse::<u32>().is_ok())
            || !v.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        for p in fs::read_dir(v.path()).map_err(|e| e.to_string())?.flatten() {
            if !p.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            if p.file_name() == "webapp.gpk"
                && app
                    .as_ref()
                    .is_none_or(|(prior, _)| version(&name) > version(prior))
            {
                app = Some((name.clone(), p.path()))
            }
            if let Some(num) = dial_number(&p.path()) {
                out.insert((num, name.clone(), p.path()));
            }
        }
    }
    let mut ordered = out.into_iter().collect::<Vec<_>>();
    ordered.sort_by_key(|(n, v, _)| (*n, std::cmp::Reverse(version(v))));
    Ok((ordered, app))
}
fn archive(base: &Path, num: u32, data: &[u8], hash: &str) -> Result<String, String> {
    let group = "客户端表盘包";
    let dir = base.join("media").join(group);
    let name = format!("dial{num}.gpk");
    let primary = dir.join(&name);
    let name = if primary.exists() && media::digest(&primary)? != hash {
        format!("dial{num}-{}.gpk", &hash[..16])
    } else {
        name
    };
    let target = dir.join(&name);
    if !target.exists() {
        let tmp = Temp::new(&dir, "part")?;
        tmp.put(data)?;
        if media::digest(&tmp.0)? != hash {
            return Err("表盘包副本校验失败".into());
        }
        fs::rename(&tmp.0, &target).map_err(|e| e.to_string())?;
    }
    if media::digest(&target)? != hash {
        return Err("同名的本地文件已修改，未覆盖".into());
    }
    Ok(format!("{group}/{name}"))
}
pub(crate) fn extract(c: &mut Catalog, num: u32, ver: &str, path: &Path) -> Result<(Value, usize), String> {
    let length = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if length > 320 * 1024 * 1024 {
        return Err("单个表盘包过大".into());
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() as u64 != length {
        return Err("表盘包大小发生变化，请等下载完成后重试".into());
    }
    let hash = media::sha(&data);
    let mut ids = Vec::new();
    let mut added = 0;
    let mut expanded = 0;
    for (entry, contents) in entries(&data)? {
        expanded += contents.len();
        if expanded > 512 * 1024 * 1024 {
            return Err("素材总量超出限制".into());
        }
        let name = Path::new(&entry);
        let ext = media::ext(name);
        let original = media::sha(contents);
        let prior = c
            .rows()
            .find(|r| r.source["entrySha256"].as_str() == Some(&original) || r.sha256 == original)
            .filter(|r| c.file(&r.id).is_ok())
            .map(|r| r.id.clone());
        let id = if let Some(id) = prior {
            if media::digest(&c.file(&id)?)? != c.get(&id)?.sha256 {
                return Err(format!("素材 {id} 的内容已改变，请先检查本地文件"));
            }
            id
        } else {
            let dir = c.base.join("data/tmp");
            let raw = Temp::new(&dir, &ext)?;
            raw.put(contents)?;
            let mut source = json!({"origin":"installed-client","package":format!("dial{num}.gpk"),"version":ver,"packageSha256":hash,"entry":entry,"entrySha256":original});
            let is_image = media::still(name);
            let is_gif = ext == "gif";
            let mut video = None;
            if !is_image && !is_gif {
                let silent = media::video_only(&c.base, &raw.0)?;
                source["videoOnly"] = json!(true);
                video = Some(silent);
            }
            let group = if is_gif {
                "表盘动图"
            } else if is_image {
                "表盘图层"
            } else {
                "背景"
            };
            let stem = name.file_stem().unwrap_or_default().to_string_lossy();
            let label = match stem.as_ref() {
                "fgcp_bg" => "手绘画室背景".to_string(),
                "fgsl_img_01" => "星夜前景".to_string(),
                "fgcp_img_01" => "横向组件".into(),
                "fgcp_img_02" => "纵向组件".into(),
                _ => stem.replace("fgcp_img_bg_", "装饰图层 "),
            };
            let title = format!("表盘 {num} · {label}");
            let (id, is_new) = c.ingest(
                video.as_ref().map(|f| &f.0).unwrap_or(&raw.0),
                &title,
                group,
                source,
                true,
            )?;
            added += is_new as usize;
            id
        };
        let a = c.get(&id)?;
        ids.push(json!({"id":id,"file":a.file,"originalEntry":entry,"entrySha256":original,"sha256":a.sha256,
     "width":a.width,"height":a.height,"duration":a.duration,"type":if ext=="gif"{"gif"}else if media::still(name){"image"}else{"video"}}));
    }
    if ids.is_empty() {
        return Err("没有可识别的公开媒体条目".into());
    }
    let raw = archive(&c.base, num, &data, &hash)?;
    Ok((
        json!({"dial":num,"package":format!("dial{num}.gpk"),"rawFile":raw,"version":ver,"sha256":hash,"bytes":length,"origin":"installed-client","assets":ids}),
        added,
    ))
}
/// User-selectable desktop layouts. They do not execute the vendor's scripts.
pub fn compositions(c: &Catalog, source: &Value) -> Vec<(u32, crate::render::Profile)> {
    use crate::render::{Accent, Anchor, Fit, Profile, Style};
    let mut out = Vec::new();
    let Some(packages) = source["packages"].as_array() else {
        return out;
    };
    for (num, entry, style, accent) in [
        (28, "/fcjdt.gif", Style::Meters, Accent::White),
        (31, "/fgcp_bg.webp", Style::Rings, Accent::Mint),
        (32, "/fgsl_bg.mp4", Style::Dashboard, Accent::Gold),
    ] {
        let Some(items) = packages
            .iter()
            .find(|v| v["dial"] == num)
            .and_then(|v| v["assets"].as_array())
        else {
            continue;
        };
        let Some(id) = items
            .iter()
            .find(|r| {
                r["originalEntry"]
                    .as_str()
                    .is_some_and(|s| s.ends_with(entry))
            })
            .and_then(|v| v["id"].as_str())
        else {
            continue;
        };
        let cfg = Profile {
            playlist: vec![id.to_owned()],
            painter: num == 31,
            style,
            accent,
            anchor: if num == 32 {
                Anchor::Bottom
            } else {
                Anchor::Top
            },
            loop_one: true,
            fit: if num == 28 { Fit::Contain } else { Fit::Cover },
            opacity: if num == 28 { 97 } else { 73 },
            ..Default::default()
        };
        if cfg.check(c).is_ok() {
            out.push((num, cfg))
        }
    }
    out
}
pub fn sync(c: &mut Catalog) -> Result<Value, String> {
    let (files, app) = installed()?;
    let previous_count = c.rows().count();
    let mut packages = Vec::new();
    let mut added = 0;
    let mut errors = Vec::new();
    for (num, ver, p) in files {
        if packages.iter().any(|item: &Value| item["dial"] == num) {
            continue;
        }
        match extract(c, num, &ver, &p) {
            Ok((row, count)) => {
                added += count;
                packages.push(row);
            }
            Err(e) => errors.push(format!("表盘 {num} {e}")),
        }
    }
    let mut gallery = crate::gallery::get(&c.base);
    if let Some((ver, path)) = app {
        match crate::gallery::sync(c, &ver, &path) {
            Ok((value, extra)) => {
                gallery = value;
                added += extra;
            }
            Err(e) => errors.push(format!("表盘图鉴 {e}")),
        }
    }
    // Each completed asset is committed independently. Count it even if a
    // later file from the same client package fails and needs a retry.
    if !errors.is_empty() {
        added = c.rows().count().saturating_sub(previous_count);
    }
    let count = packages
        .iter()
        .filter_map(|p| p.get("assets").and_then(|a| a.as_array()).map(|v| v.len()))
        .sum::<usize>();
    let result = json!({"ok":errors.is_empty(),"packages":packages,"count":count,"added":added,"errors":errors,
       "referenceCount":gallery["views"].as_array().map_or(0,Vec::len),"backgroundCount":gallery["backgrounds"].as_array().map_or(0,Vec::len),
       "builtInVideoCount":gallery["videos"].as_array().map_or(0,Vec::len),
       "source":"官方客户端内置素材及本机已下载的表盘包","networkDownloads":0});
    media::atomic(&c.base.join("media/presets.json"), &result)?;
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn make(key: &str, size: u64, zipped: bool) -> Vec<u8> {
        let h = serde_json::to_vec(
            &json!({"files":{key:{"offset":"0","size":size,"zipped":if zipped{1}else{0}}}}),
        )
        .unwrap();
        let mut d = vec![0; 16];
        d[4..8].copy_from_slice(&((h.len() + 8) as u32).to_le_bytes());
        d[12..16].copy_from_slice(&(h.len() as u32).to_le_bytes());
        d.extend(h);
        d.extend([1, 2, 3]);
        d
    }
    #[test]
    fn bounded_plain_assets() {
        assert_eq!(
            entries(&make("x.gif", 3, false)).unwrap()["x.gif"],
            [1, 2, 3]
        );
        assert!(entries(&make("../x.gif", 3, false)).is_err());
        assert!(entries(&make("video.mp4", 5, false)).is_err());
        assert!(entries(&make("file.js", 3, false)).unwrap().is_empty());
        assert!(entries(&make("file.gif", 3, true)).unwrap().is_empty());
        assert!(entries(&[0, 1, 2, 3, 4]).is_err());
    }
    #[test]
    fn only_presets() {
        assert_eq!(dial_number(Path::new("dial28.gpk")), Some(28));
        assert_eq!(dial_number(Path::new("webapp.gpk")), None);
    }
    #[test]
    fn numeric_release_order() {
        assert!(version("1.1.37.1109") > version("1.1.9.9999"));
    }
    #[test]
    fn raw_packages_are_deduplicated_and_never_overwrite() {
        let dir = std::env::temp_dir().join(format!(
            "studio-raw-{}-{}",
            std::process::id(),
            crate::now_ms()
        ));
        let data = make("image.gif", 3, false);
        let other = make("skin.webp", 3, false);
        let p1 = archive(&dir, 10, &data, &media::sha(&data)).unwrap();
        assert_eq!(p1, archive(&dir, 10, &data, &media::sha(&data)).unwrap());
        let p2 = archive(&dir, 10, &other, &media::sha(&other)).unwrap();
        assert_ne!(p1, p2);
        for (file, expected) in [(p1, data), (p2, other)] {
            let p = dir.join("media").join(file);
            assert_eq!(fs::read(&p).unwrap(), expected);
            fs::remove_file(&p).unwrap();
        }
        media::remove_empty_test_dir(dir.join("media/客户端表盘包"));
        media::remove_empty_test_dir(dir.join("media"));
        media::remove_empty_test_dir(dir);
    }
}
