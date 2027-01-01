use super::{catalog, Bundle, Item, Kind, Session};
use crate::{
    device::Panel,
    gallery,
    media::{self, Catalog, Temp},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{fs, path::Path};

fn temporary(base: &Path, item: &Item, bundle: &Bundle) -> Result<Temp, String> {
    let ext = media::ext(Path::new(&item.relative));
    if !matches!(ext.as_str(), "mp4" | "webp" | "png" | "jpg") {
        return Err("不支持该文件类型".into());
    }
    let file = Temp::new(&base.join("data/tmp"), &ext)?;
    file.put(bundle.data(item)?)?;
    Ok(file)
}
fn data_url(ext: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > 1024 * 1024 {
        return Err("缩略图过大".into());
    }
    let mime = match ext {
        "png" => "png",
        "webp" => "webp",
        "jpg" => "jpeg",
        _ => return Err("图像类型无效".into()),
    };
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}
pub(super) fn previews(base: &Path, session: &Session, bundle: &Bundle) -> Result<Value, String> {
    let rows = catalog();
    let mut out = json!({});
    for (i, item) in rows.iter().enumerate() {
        session.check()?;
        session.report("正在生成预览", i, rows.len());
        let url = match item.kind {
            Kind::Sample(n) => {
                let (name, data) = bundle
                    .entries
                    .iter()
                    .find(|(entry, _)| {
                        entry.strip_prefix(gallery::PREFIX).and_then(gallery::role)
                            == Some((n, "thumb"))
                    })
                    .ok_or("缺少表盘缩略图")?;
                data_url(&media::ext(Path::new(name)), data)?
            }
            Kind::Face(..) => data_url(&media::ext(Path::new(&item.relative)), bundle.data(item)?)?,
            Kind::Video(..) => {
                // On explicit preview only. FFmpeg needs a seekable MP4 even
                // for a single JPEG. Both scratch files are RAII temporaries.
                if !base.join("bin/ffmpeg.exe").is_file() {
                    continue;
                }
                let input = temporary(base, item, bundle)?;
                let thumb = Temp::new(&base.join("data/tmp"), "jpg")?;
                let mut cmd = media::decoder(base, &input.0)?;
                cmd.arg("-i")
                    .arg(&input.0)
                    .args([
                        "-ss",
                        super::poster_time(&item.key).ok_or("找不到视频预览位置")?,
                        "-map",
                        "0:v:0",
                        "-an",
                        "-sn",
                        "-dn",
                        "-frames:v",
                        "1",
                        "-vf",
                        "scale=360:-2",
                        "-q:v",
                        "4",
                        "-n",
                    ])
                    .arg(&thumb.0);
                media::run(cmd, 20)?;
                data_url("jpg", &fs::read(&thumb.0).map_err(|e| e.to_string())?)?
            }
        };
        out[&item.key] = json!(url);
    }
    Ok(out)
}

fn sample(
    c: &Catalog,
    views: &mut Value,
    p: Panel,
    n: u32,
    item: &Item,
    bundle: &Bundle,
) -> Result<(), String> {
    let mut next = views.clone();
    if next.is_null() {
        next = json!({"views":[]})
    }
    if !next.is_object() {
        return Err("本地表盘图鉴格式错误，已保留原文件。".into());
    }
    if next["views"].is_null() {
        next["views"] = json!([])
    }
    let list = next["views"].as_array_mut().ok_or("本地表盘列表格式错误")?;
    let before = list.iter().position(|v| v["dial"] == n);
    let mut row = before.map(|i| list[i].clone()).unwrap_or_else(|| {
        json!({
            "dial":n,"title":item.title,"images":{},"panels":[],"origin":"official-cdn",
            "version":bundle.source.version
        })
    });
    if !row["images"].is_object() {
        return Err("本地表盘图像记录无效".into());
    }
    if let Some(panels) = row.get_mut("panels") {
        let list = panels.as_array_mut().ok_or("本地表盘屏幕记录无效")?;
        if !list.iter().any(|v| v == p.name()) {
            list.push(json!(p.name()))
        }
    }
    for (entry, data) in &bundle.entries {
        let Some((dial, kind)) = entry.strip_prefix(gallery::PREFIX).and_then(gallery::role) else {
            continue;
        };
        if dial != n {
            continue;
        }
        let existing = &row["images"][kind];
        if !existing.is_null() && existing["sha256"] != media::sha(data) {
            return Err("已有不同版本的表盘图，未覆盖。".into());
        }
        row["images"][kind] = gallery::reference(c, entry, kind, data)?;
    }
    if !row["images"]["cover"].is_object() {
        return Err("该表盘缺少标准图".into());
    }
    if let Some(i) = before {
        list[i] = row
    } else {
        list.push(row)
    }
    list.sort_by_key(|r| r["dial"].as_u64());
    media::atomic(&c.base.join("media/gallery.json"), &next)?;
    *views = next;
    Ok(())
}

fn filter(p: Panel, video: bool) -> String {
    let (w, h) = p.size();
    if video {
        // Preserve the full video. The player can draw monitors in the side
        // panels without obscuring the image. Small clips are padded vertically.
        format!("fps=12,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},setsar=1")
    }
}
pub(super) fn install(
    c: &mut Catalog,
    views: &mut Value,
    p: Panel,
    item: &Item,
    bundle: &Bundle,
    session: &Session,
) -> Result<(), String> {
    if let Kind::Sample(n) = item.kind {
        return sample(c, views, p, n, item, bundle);
    }
    let input = temporary(&c.base, item, bundle)?;
    let video = matches!(item.kind, Kind::Video(..));
    let output = Temp::new(&c.base.join("data/tmp"), if video { "mp4" } else { "png" })?;
    let mut cmd = media::decoder(&c.base, &input.0)?;
    cmd.args(["-v", "error", "-xerror", "-i"])
        .arg(&input.0)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-map_metadata",
            "-1",
            "-vf",
            &filter(p, video),
        ]);
    if video {
        cmd.args([
            "-c:v",
            "libx264",
            "-threads",
            "2",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ]);
    } else {
        cmd.args(["-frames:v", "1", "-c:v", "png"]);
    }
    cmd.arg("-n").arg(&output.0);
    media::run(cmd, 100)?;
    session.check()?;
    let mut provenance = json!({"origin":"official-cdn","officialKey":item.key,
        "entry":item.path(),"entrySha256":media::sha(bundle.data(item)?),"package":"webapp.gpk",
        "packageSha256":bundle.source.hash,"version":bundle.source.version,"panels":[p.name()]});
    let group = match item.kind {
        Kind::Video(w, h) => {
            provenance["sourceWidth"] = json!(w);
            provenance["sourceHeight"] = json!(h);
            provenance["videoOnly"] = json!(true);
            "官方视频"
        }
        Kind::Face(style, accent) => {
            let metrics = if p == Panel::Small {
                json!(["cpu", "cpuTemp"])
            } else {
                json!(["cpu", "cpuTemp", "gpu", "gpuTemp", "ram", "fan"])
            };
            provenance["liveFace"] = json!({"style":style,"accent":accent,"metrics":metrics});
            "实时表盘"
        }
        Kind::Sample(_) => unreachable!(),
    };
    // Refuse a conflicting existing import instead of reassigning it to a
    // different screen or silently changing the user's media.
    let hash = media::digest(&output.0)?;
    if let Some(old) = c.rows().find(|a| a.sha256 == hash) {
        if old.source["officialKey"] != item.key || !old.available(p) {
            return Err(format!("相同画面已在「{}」中，未改变原有归属。", old.name));
        }
    }
    c.ingest(&output.0, item.title, group, provenance, true)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_does_not_crop_clips() {
        for p in [Panel::Small, Panel::Large] {
            let (w, h) = p.size();
            let f = filter(p, true);
            assert!(f.contains(&format!("pad={w}:{h}")));
            assert!(!f.contains("crop"));
            assert!(filter(p, false).contains(&format!("crop={w}:{h}")));
        }
    }
}
