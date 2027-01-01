//! Built-in previews are reference material. Only backgrounds without sample readings enter the player.
use crate::{
    media::{self, Catalog, Temp},
    presets,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) const PREFIX: &str = "windows/pages/img/src/";
pub(crate) const TITLES: [&str; 32] = [
    "彩色仪表",
    "赤焰",
    "黑白刻度",
    "蓝图",
    "像素数据",
    "夜城",
    "紫色边框",
    "琥珀仪表",
    "双弧",
    "双环",
    "飞行员",
    "三色圆环",
    "玫红波轮",
    "温度刻度",
    "像素天空",
    "霓虹斜纹",
    "青色边框",
    "桃红边框",
    "倾斜卡片",
    "青色面板",
    "青绿光圈",
    "时钟双环",
    "星轨",
    "白色点阵",
    "星云",
    "机械翻牌",
    "漫画字",
    "黑白进度",
    "紫色桌面",
    "樱色桌面",
    "手绘画室",
    "星夜画架",
];
const BACKGROUNDS: [(&str, &str); 18] = [
    ("assets/img/water/img_bg03.png", "蓝色星夜"),
    ("assets/img/water/img_bg01.png", "云端小猫"),
    ("assets/img/water/img_bg02.webp", "月上云海"),
    ("assets/img/water/img_coldbg.png", "蓝紫渐变"),
    ("assets/img/monitor/City.webp", "霓虹夜城"),
    ("assets/img/monitorBack/bg_no1.webp", "浅色渐变"),
    ("assets/img/monitorBack/bg_no2.webp", "暮色渐变"),
    ("assets/img/monitorBack/bg_no3.webp", "春樱"),
    ("assets/img/monitorBack/bg.png", "暗色机械"),
    ("assets/img/monitorBack/img_no3_bg.png", "青蓝仪表底图"),
    ("assets/img/monitorBack/img_no4_bg.png", "紫红仪表底图"),
    ("assets/img/monitorBack/FallFlower/img_bg.webp", "落樱"),
    ("assets/img/monitorBack/FallFlower2/img_bg.webp", "紫色肖像"),
    ("assets/img/monitorBack/FallFlower3/img_bg.webp", "星月"),
    ("entry/VK3DScreen/imgs/VK001.webp", "海洋 · VK001"),
    ("entry/VK3DScreen/imgs/VK002.webp", "深海 · VK002"),
    ("entry/VK3DScreen/imgs/VK003.webp", "森林 · VK003"),
    ("entry/VK3DScreen/imgs/VK004.webp", "礼物 · VK004"),
];
pub(crate) fn role(sub: &str) -> Option<(u32, &'static str)> {
    let path = Path::new(sub.strip_prefix("waterSkin/assets/img/")?);
    if path.components().count() != 1
        || !matches!(media::ext(path).as_str(), "webp" | "jpg" | "png")
    {
        return None;
    }
    let (index, kind) = match path.file_stem()?.to_str()?.split_once('_') {
        Some((i, "1")) => (i, "thumb"),
        Some((i, "90deg")) => (i, "portrait"),
        Some(_) => return None,
        None => (
            path.file_stem()?.to_str()?,
            if path.to_str()? == "29.png" {
                "alternate"
            } else {
                "cover"
            },
        ),
    };
    let number = index.parse::<u32>().ok()?;
    if number == 0 || number > 999 {
        return None;
    }
    Some((number, kind))
}
fn example(sub: &str) -> bool {
    let Some(n) = sub.strip_prefix("assets/img/monitorBack/") else {
        return false;
    };
    (n.ends_with("_preview.png") && n.contains("img_monitoring_")) || n == "yltb.png"
}
pub(crate) fn is_display_file(entry:&str)->bool{
    let Some(name)=entry.strip_prefix(PREFIX)else{return false};
    role(name).is_some()||example(name)||BACKGROUNDS.iter().any(|(s,_)|*s==name)
    || (name.starts_with("assets/vedio/")&&name.ends_with(".mp4"))
}
pub(crate) fn reference(c: &Catalog, entry: &str, kind: &str, data: &[u8]) -> Result<Value, String> {
    if data.len() > 8 * 1024 * 1024
        || !(data.starts_with(b"\x89PNG\r\n\x1a\n")
            || data.starts_with(&[255, 216, 255])
            || data.starts_with(b"RIFF") && data.get(8..12) == Some(&b"WEBP"[..]))
    {
        return Err(format!("表盘预览不是有效图像 {entry}"));
    }
    let name = Path::new(entry)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("预设图名称无效")?;
    let hash = media::sha(data);
    let filename = if kind == "monitor" {
        format!("监控示例/{}-{}", &hash[..10], name)
    } else {
        name.to_string()
    };
    let mut file = format!("表盘图鉴/{filename}");
    let prior = c.base.join("media").join(&file);
    if prior.is_file() && media::digest(&prior)?!=hash{
        file=format!("表盘图鉴/新增/{}-{name}",&hash[..16]);
    }
    let dest = c.base.join("media").join(&file);
    if !dest.is_file() || media::digest(&dest)? != hash {
        let tmp = Temp::new(dest.parent().ok_or("无法创建预览目录")?, "tmp")?;
        tmp.put(data)?;
        fs::rename(&tmp.0, &dest).map_err(|e| e.to_string())?;
    }
    Ok(json!({"file":file,"entry":entry,"bytes":data.len(),"sha256":hash,"kind":kind}))
}
pub fn sync(c: &mut Catalog, ver: &str, source: &Path) -> Result<(Value, usize), String> {
    if fs::metadata(source).map_err(|e| e.to_string())?.len() > 320 * 1024 * 1024 {
        return Err("客户端资源包过大".into());
    }
    let data = fs::read(source).map_err(|e| e.to_string())?;
    let package_hash = media::sha(&data);
    let entries = presets::entries(&data)?;
    let mut dials = BTreeMap::<u32, BTreeMap<String, Value>>::new();
    let mut examples = Vec::new();
    let mut total = 0;
    for (entry, bytes) in &entries {
        let Some(sub) = entry.strip_prefix(PREFIX) else {
            continue;
        };
        let part = role(sub);
        if part.is_none() && !example(sub) {
            continue;
        }
        total += bytes.len();
        if total > 128 * 1024 * 1024 {
            return Err("预览图片总量过大".into());
        }
        if let Some((dial, kind)) = part {
            let view = reference(c, entry, kind, bytes)?;
            dials.entry(dial).or_default().insert(kind.into(), view);
        } else {
            examples.push(reference(c, entry, "monitor", bytes)?);
        }
    }
    let views = dials
        .into_iter()
        .filter(|(_, v)| v.contains_key("cover"))
        .map(|(dial, images)| {
            let title = TITLES.get(dial as usize - 1).copied().unwrap_or("预设表盘");
            json!({"dial":dial,"title":title,"images":images})
        })
        .collect::<Vec<_>>();
    if views.is_empty() {
        return Err("该版本没有找到公开可读的表盘预览，保留原有图鉴".into());
    }
    let mut added = 0;
    let mut ids = Vec::new();
    for (path, title) in BACKGROUNDS {
        let key = format!("{PREFIX}{path}");
        let Some(bytes) = entries.get(&key) else {
            continue;
        };
        let hash = media::sha(bytes);
        let existing = c.rows().find(|r| r.sha256 == hash).map(|r| r.id.clone());
        if let Some(id) = existing {
            if c.file(&id)
                .is_ok_and(|p| media::digest(&p).is_ok_and(|v| v == hash))
            {
                ids.push(id);
                continue;
            }
        }
        let tmp = Temp::new(&c.base.join("data/tmp"), &media::ext(Path::new(path)))?;
        tmp.put(bytes)?;
        let source = json!({"origin":"installed-client","package":"webapp.gpk","version":ver,
    "entry":key,"entrySha256":hash,"packageSha256":package_hash});
        let (id, is_new) = c.ingest(&tmp.0, title, "屏幕底图", source, true)?;
        ids.push(id);
        added += is_new as usize;
    }
    // The product uses the spelling "vedio" in both the 630 and 1109 releases.
    let mut videos = Vec::new();
    for (entry, bytes) in &entries {
        let Some(name) = entry
            .strip_prefix(PREFIX)
            .and_then(|p| p.strip_prefix("assets/vedio/"))
        else {
            continue;
        };
        if !name.to_ascii_lowercase().ends_with(".mp4") {
            continue;
        }
        let hash = media::sha(bytes);
        let prior = c
            .rows()
            .find(|r| r.source["entrySha256"] == hash && r.source["origin"] != "official-cdn")
            .map(|r| (r.id.clone(), r.sha256.clone()));
        if let Some((id, stored)) = prior {
            if let Ok(file) = c.file(&id) {
                if media::digest(&file)? != stored {
                    return Err(format!("原有视频 {id} 已改变，未覆盖"));
                }
                videos.push(id);
                continue;
            }
        }
        let raw = Temp::new(&c.base.join("data/tmp"), "mp4")?;
        raw.put(bytes)?;
        let silent = media::video_only(&c.base, &raw.0)?;
        let source = json!({"origin":"installed-client","package":"webapp.gpk","version":ver,
            "entry":entry,"entrySha256":hash,"packageSha256":package_hash,"videoOnly":true});
        let title = match name.rsplit('/').next().unwrap_or(name) {
            "vedio1.mp4" => "海底世界",
            "Rocky_Battle.mp4" => "洛奇之战",
            "LittleLizard.mp4" => "小蜥蜴",
            "kill1.mp4" => "烈焰骷髅",
            "kill2.mp4" => "寒冰之刃",
            "glasscrash.mp4" => "玻璃碎裂",
            other => other.trim_end_matches(".mp4"),
        };
        let group = if name.starts_with("KillSpecialEffects/") {
            "特效"
        } else {
            "背景"
        };
        let (id, new) = c.ingest(&silent.0, title, group, source, true)?;
        videos.push(id);
        added += new as usize;
    }
    let mut result = json!({"views":views,"backgrounds":ids,"videos":videos,"monitorExamples":examples,"package":"webapp.gpk",
  "version":ver,"sha256":package_hash,"origin":"installed-client","networkDownloads":0});
    let old=get(&c.base);
    for (group,key) in [("views","dial"),("monitorExamples","sha256"),("videos",""),("backgrounds","")]{
        if let (Some(before), Some(after))=(old[group].as_array(),result[group].as_array_mut()){
            for row in before{
                let existing=after.iter_mut().find(|r|if key.is_empty(){**r==*row}else{r[key]==row[key]});
                match existing{
                    Some(r) if group=="views"=>{
                        if let(Some(current),Some(previous))=(r["images"].as_object_mut(),row["images"].as_object()){
                            for(k,v) in previous{current.entry(k.clone()).or_insert_with(||v.clone());}
                        }
                    },
                    None=>after.push(row.clone()),
                    _=>{}
                }
            }
        }
    }
    if let Some(rows)=result["views"].as_array_mut(){rows.sort_by_key(|v|v["dial"].as_u64())}
    media::atomic(&c.base.join("media/gallery.json"), &result)?;
    Ok((result, added))
}
pub fn get(base: &Path) -> Value {
    media::json_read::<Value>(&base.join("media/gallery.json")).unwrap_or_default()
}
pub fn reference_row(base: &Path, dial: u32, kind: &str) -> Result<(Value,std::path::PathBuf),String> {
    if !matches!(kind, "thumb" | "cover" | "portrait" | "alternate" | "monitor") {
        return Err("未知的预览类型".into());
    }
    let gallery = get(base);
    let r=if kind=="monitor"{
        gallery["monitorExamples"].get(dial as usize).ok_or("没有该监控示例")?
    }else{
    let row = gallery["views"]
        .as_array()
        .and_then(|v| v.iter().find(|r| r["dial"].as_u64() == Some(dial as u64)))
        .ok_or("没有该表盘编号")?;
    &row["images"][kind]
    };
    let filename = r["file"].as_str().ok_or("没有这个方向的表盘图")?;
    let file = media::rel(
        &base.join("media/表盘图鉴"),
        filename.strip_prefix("表盘图鉴/").ok_or("表盘图路径无效")?,
    )?;
    if fs::metadata(&file).map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
        return Err("文件过大".into());
    }
    if r["sha256"]!=media::digest(&file)?{return Err("预览图校验失败".into())}
    Ok((r.clone(),file))
}
pub fn image(base:&Path,dial:u32,kind:&str)->Result<String,String>{
    let (r,file)=reference_row(base,dial,kind)?;
    let mime = match media::ext(&file).as_str() {
        "webp" => "webp",
        "jpg" => "jpeg",
        "png" => "png",
        _ => return Err("不支持的预览图".into()),
    };
    if fs::metadata(&file).map_err(|e| e.to_string())?.len() > 8 * 1024 * 1024 {
        return Err("文件过大".into());
    }
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    if r["sha256"] != media::sha(&bytes) {
        return Err("表盘预览文件已改变，请重新同步".into());
    }
    Ok(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dials_not_wallpapers() {
        assert_eq!(
            role("waterSkin/assets/img/31_90deg.webp"),
            Some((31, "portrait"))
        );
        assert_eq!(role("waterSkin/assets/img/31.webp"), Some((31, "cover")));
        assert_eq!(role("waterSkin/assets/img/29.png"), Some((29, "alternate")));
        assert_eq!(role("waterSkin/assets/img/29_1.png"), Some((29, "thumb")));
        assert_eq!(role("waterSkin/assets/img/0_1.png"), None);
        assert_eq!(role("waterSkin/assets/img/../1.png"), None);
        assert_eq!(role("waterSkin/assets/img/2_1.html"), None);
        assert!(!example("assets/img/monitorBack/bg_no1.webp"));
        assert!(example(
            "assets/img/monitorBack/FallFlower/img_monitoring_03_preview.png"
        ));
    }
}
