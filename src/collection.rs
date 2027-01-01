//! Material details are addressed by catalog keys only. Preview and save never change a player.
use crate::{
    device::{Lock, Panel},
    gallery,
    media::{self, Catalog, Temp},
    presets,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn components(base: &Path) -> Value {
    let v = media::json_read::<Value>(&base.join("media/监控预设与来源.json")).unwrap_or_default();
    v["files"].clone()
}
fn component(base: &Path, index: usize) -> Result<(Value, PathBuf), String> {
    let files = components(base);
    let row = files.get(index).ok_or("组件编号无效")?;
    let name = row["file"]
        .as_str()
        .and_then(|x| x.strip_prefix("组件/"))
        .ok_or("组件目录无效")?;
    let path = media::rel(&base.join("media/组件"), name)?;
    if path.metadata().map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024
        || row["sha256"] != media::digest(&path)?
    {
        return Err("组件文件校验失败".into());
    }
    Ok((row.clone(), path))
}
pub fn component_image(base: &Path, index: usize) -> Result<String, String> {
    let (_, path) = component(base, index)?;
    let mime = match media::ext(&path).as_str() {
        "gif" => "gif",
        "png" => "png",
        "svg" => "svg+xml",
        _ => return Err("不可预览的组件".into()),
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(fs::read(path).map_err(|e| e.to_string())?)
    ))
}
pub fn saved_dir(base: &Path, p: Panel) -> PathBuf {
    let (w, h) = p.size();
    base.join("data/已保存")
        .join(format!("{}_{w}x{h}", p.name()))
}
fn clean(name: &str) -> String {
    name.chars()
        .filter(|ch| !ch.is_control() && !r#"<>:"/\|?*"#.contains(*ch))
        .take(48)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_owned()
}
fn commit(path: &Path, dir: &Path, name: &str, ext: &str) -> Result<(PathBuf, bool), String> {
    if !matches!(ext, "mp4" | "gif" | "png" | "gpk" | "svg" | "json") {
        return Err("不支持的保存格式".into());
    }
    let hash = media::digest(path)?;
    let stem = format!("{}-{}", clean(name), &hash[..8]);
    let dest = dir.join(format!("{stem}.{ext}"));
    if dest.try_exists().map_err(|e| e.to_string())? {
        let old = media::rel(
            dir,
            dest.file_name()
                .and_then(|n| n.to_str())
                .ok_or("保存文件名无效")?,
        )?;
        if media::digest(&old)? == hash {
            return Ok((old, false));
        }
        return Err("同名文件已被修改，已保留原文件".into());
    }
    let tmp = Temp::new(dir, "part")?;
    fs::copy(path, &tmp.0).map_err(|e| e.to_string())?;
    if media::digest(&tmp.0)? != hash {
        return Err("复制校验失败".into());
    }
    // hard_link atomically publishes the verified copy without replacing an existing file.
    if fs::hard_link(&tmp.0, &dest).is_err() {
        let mut input = fs::File::open(&tmp.0).map_err(|e| e.to_string())?;
        let mut out = fs::File::create_new(&dest).map_err(|e| e.to_string())?;
        if let Err(e) = std::io::copy(&mut input, &mut out).and_then(|_| out.sync_all()) {
            drop(out);
            let _ = fs::remove_file(&dest);
            return Err(e.to_string());
        }
    }
    Ok((dest, true))
}
fn fitted(
    c: &Catalog,
    p: Panel,
    input: &Path,
    dir: &Path,
    title: &str,
) -> Result<(PathBuf, bool), String> {
    let ext = media::ext(input);
    let fmt = if media::still(input) {
        "png"
    } else if ext == "gif" {
        "gif"
    } else {
        "mp4"
    };
    let (w, h) = p.size();
    let saved = Temp::new(dir, fmt)?;
    let mut cmd = media::decoder(&c.base, input)?;
    let vf=format!("scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1");
    cmd.arg("-i").arg(input).args([
        "-map",
        "0:v:0",
        "-an",
        "-sn",
        "-dn",
        "-map_metadata",
        "-1",
        "-vf",
        &vf,
    ]);
    match fmt {
        "png" => {
            cmd.args(["-frames:v", "1", "-c:v", "png"]);
        }
        "gif" => {
            cmd.args(["-loop", "0", "-t", "180"]);
        }
        _ => {
            cmd.args([
                "-c:v",
                "libx264",
                "-threads",
                "2",
                "-preset",
                "veryfast",
                "-crf",
                "20",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ]);
        }
    }
    cmd.arg("-n").arg(&saved.0);
    media::run(cmd, 240)?;
    commit(&saved.0, dir, title, fmt)
}
fn integer(n: &str) -> Result<u32, String> {
    n.parse::<u32>().map_err(|_| "素材编号无效".into())
}
pub fn save(c: &Catalog, p: Panel, key: &str) -> Result<Value, String> {
    let lock = Lock::new("export-media")?;
    let _guard = lock.acquire(1500)?;
    let (w, h) = p.size();
    let dir = saved_dir(&c.base, p);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let checked = fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    if !checked.starts_with(fs::canonicalize(&c.base).map_err(|e| e.to_string())?) {
        return Err("保存目录超出程序目录".into());
    }
    let mut original = false;
    let (path, created) = match key.split(':').collect::<Vec<_>>().as_slice() {
        ["asset", id] => {
            let a = c.get(id)?;
            if !a.available(p) {
                return Err("此素材不属于当前屏幕".into());
            }
            let file = c.playback_file(id, p, true)?;
            if let Some(cut) = c.cut(p, id) {
                if media::digest(&file)? != cut.sha256 {
                    return Err("屏幕版视频校验未通过".into());
                }
                commit(&file, &dir, &a.name, "mp4")?
            } else {
                if media::digest(&file)? != a.sha256 {
                    return Err("原素材校验未通过".into());
                }
                if a.source["origin"] == "official-cdn" && (a.width as usize, a.height as usize) == (w, h) {
                    commit(&file, &dir, &a.name, &media::ext(&file))?
                } else {
                    fitted(c, p, &file, &dir, &a.name)?
                }
            }
        }
        ["view", n, kind] if matches!(*kind, "cover" | "portrait" | "alternate" | "monitor") => {
            let id = integer(n)?;
            if *kind != "monitor" {
                let views = gallery::get(&c.base);
                if views["views"].as_array().into_iter().flatten()
                    .any(|r| r["dial"] == id && !crate::official::visible(r,p)) {
                    return Err("请先为本屏选择这款表盘样图。".into());
                }
            }
            let (_, input) = gallery::reference_row(&c.base, id, kind)?;
            let label = if *kind == "monitor" {
                format!("监控样图 {:02}", id + 1)
            } else {
                format!("表盘 {id:02} 样图 {kind}")
            };
            fitted(c, p, &input, &dir, &label)?
        }
        ["dial", n] => {
            let id = integer(n)?;
            let packs = media::json_read::<Value>(&c.base.join("media/presets.json"))?;
            let row = packs["packages"]
                .as_array()
                .and_then(|rows| rows.iter().find(|r| r["dial"] == id))
                .ok_or("这款仅提供样图")?;
            let file = row["rawFile"]
                .as_str()
                .and_then(|x| x.strip_prefix("客户端表盘包/"))
                .ok_or("没有本地表盘包")?;
            let path = media::rel(&c.base.join("media/客户端表盘包"), file)?;
            if media::ext(&path) != "gpk" || row["sha256"] != media::digest(&path)? {
                return Err("表盘包校验未通过".into());
            }
            let (file, created) = commit(&path, &dir, &format!("表盘 {id:02} 原包"), "gpk")?;
            if let Some((_, mut layout)) = presets::compositions(c, &packs)
                .into_iter()
                .find(|s| s.0 == id)
            {
                if p == Panel::Small {
                    layout.painter = false;
                }
                let doc = json!({"screen":p.name(),"width":w,"height":h,"dial":id,"profile":layout,"package":file.file_name().and_then(|s|s.to_str()),"sha256":row["sha256"]});
                let tmp = Temp::new(&dir, "json")?;
                tmp.put(&serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?)?;
                commit(&tmp.0, &dir, &format!("表盘 {id:02} {w}x{h} 布局"), "json")?;
            }
            original = true;
            (file, created)
        }
        ["part", n] => {
            let (row, input) = component(&c.base, integer(n)? as usize)?;
            let ext = media::ext(&input);
            if !matches!(ext.as_str(), "gif" | "png" | "svg") {
                return Err("不支持的组件格式".into());
            }
            original = true;
            commit(&input, &dir, row["name"].as_str().unwrap_or("组件"), &ext)?
        }
        _ => return Err("请选择有效的离线素材".into()),
    };
    Ok(
        json!({"ok":true,"key":key,"created":created,"panel":p,"model":p.name(),"original":original,
              "file":path.file_name().and_then(|s|s.to_str()),"directory":dir,"size":[w,h],"bytes":fs::metadata(&path).map_err(|e|e.to_string())?.len()}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_is_not_a_selection() {
        assert!(integer("../29").is_err());
        assert_eq!(clean("../a:*?\\b|\"<x>."), "abx");
        assert_ne!(
            saved_dir(Path::new("abc"), Panel::Small),
            saved_dir(Path::new("abc"), Panel::Large)
        );
    }
    #[test]
    fn same_copy_is_idempotent_and_preserves_edits() {
        let base = std::env::temp_dir().join(format!(
            "studio-save-test-{}-{}",
            std::process::id(),
            crate::now_ms()
        ));
        let tmp = Temp::new(&base, "png").unwrap();
        tmp.put(b"one").unwrap();
        let (path, added) = commit(&tmp.0, &base, "item", "png").unwrap();
        assert!(added);
        assert!(!commit(&tmp.0, &base, "item", "png").unwrap().1);
        fs::write(&path, b"edit").unwrap();
        assert!(commit(&tmp.0, &base, "item", "png").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"edit");
        assert!(commit(&tmp.0, &base, "item", "exe").is_err());
        fs::remove_file(path).unwrap();
        drop(tmp);
        media::remove_empty_test_dir(base);
    }
}
