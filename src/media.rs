use crate::{device::Panel, panel_media::Cuts};
use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

pub const EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "m4v", "webm", "gif", "png", "jpg", "jpeg", "webp", "bmp",
];
pub fn ext(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
pub fn still(p: &Path) -> bool {
    matches!(ext(p).as_str(), "jpg" | "jpeg" | "bmp" | "png" | "webp")
}
/// USB BGR frames and JPEG thumbnails cannot carry alpha. Blend transparent pixels
/// onto black before resizing to keep the invisible GIF palette out of the image.
pub fn alpha_filter(path: &Path) -> &'static str {
    if matches!(ext(path).as_str(), "gif" | "png" | "webp") {
        "format=gbrap,premultiply=inplace=1,"
    } else {
        ""
    }
}
fn make_thumb(base: &Path, input: &Path, output: &Path, source: &Value) -> Result<String, String> {
    let mut cmd = decoder(base, input)?;
    if let Some(at) = source["officialKey"].as_str().and_then(crate::official::poster_time) {
        cmd.args(["-ss", at]);
    }
    let filter = format!(
        "{}scale=480:320:force_original_aspect_ratio=decrease:force_divisible_by=2",
        alpha_filter(input)
    );
    cmd.arg("-i")
        .arg(input)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-vf",
            &filter,
            "-q:v",
            "3",
            "-y",
        ])
        .arg(output);
    let info = run(cmd, 18)?;
    if !output.is_file() {
        return Err("未能生成缩略图".into());
    }
    Ok(info)
}
pub fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn video_only(base: &Path, raw: &Path) -> Result<Temp, String> {
    let silent = Temp::new(&base.join("data/tmp"), "mp4")?;
    let mut command = decoder(base, raw)?;
    command
        .args(["-v", "error", "-i"])
        .arg(raw)
        .args([
            "-map",
            "0:v:0",
            "-c:v",
            "copy",
            "-an",
            "-sn",
            "-dn",
            "-map_metadata",
            "-1",
            "-movflags",
            "+faststart",
            "-y",
        ])
        .arg(&silent.0);
    run(command, 65)?;
    Ok(silent)
}
pub fn digest(path: &Path) -> Result<String, String> {
    let mut stream = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    std::io::copy(&mut stream, &mut h).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", h.finalize()))
}
pub fn rel(root: &Path, file: &str) -> Result<PathBuf, String> {
    let p = Path::new(file);
    if file.is_empty()
        || file.contains(':')
        || p.components().any(|x| !matches!(x, Component::Normal(_)))
    {
        return Err("素材路径无效".into());
    }
    let file = root.join(p);
    if !file.is_file() {
        return Err(format!("找不到 {}", p.display()));
    }
    let base = fs::canonicalize(root).map_err(|e| e.to_string())?;
    if !fs::canonicalize(&file)
        .map_err(|e| e.to_string())?
        .starts_with(base)
    {
        return Err("素材超出本地目录".into());
    }
    Ok(file)
}
static NEXT: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
pub(crate) fn remove_empty_test_dir(p:impl AsRef<Path>){
    // Windows may finish a DeleteFile only when the last indexing handle closes.
    // Never recurse or remove other entries. A persistent failure is still a test failure.
    let p=p.as_ref();
    for _ in 0..40{
        match fs::remove_dir(p) {
            Ok(())=>return,
            Err(e) if matches!(e.raw_os_error(),Some(145|32|5))=>std::thread::sleep(Duration::from_millis(25)),
            Err(e)=>panic!("Could not clean test directory {}: {e}",p.display())
        }
    }
    fs::remove_dir(p).unwrap();
}
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new(dir: &Path, extension: &str) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!(
            ".studio-{}-{}-{}.{}",
            std::process::id(),
            crate::now_ms(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            extension
        ));
        Ok(Self(path))
    }
    pub fn put(&self, data: &[u8]) -> Result<(), String> {
        let mut f = fs::File::create_new(&self.0).map_err(|e| e.to_string())?;
        f.write_all(data)
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub fn atomic<T: Serialize>(file: &Path, v: &T) -> Result<(), String> {
    let temp = Temp::new(file.parent().ok_or("路径错误")?, "tmp")?;
    temp.put(&serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?)?;
    fs::rename(&temp.0, file).map_err(|e| format!("写入 {} 失败，{e}", file.display()))
}
pub fn json_read<T: serde::de::DeserializeOwned + Default>(file: &Path) -> Result<T, String> {
    match fs::read(file) {
        Ok(raw) => {
            serde_json::from_slice(&raw).map_err(|e| format!("{} 格式错误，{e}", file.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.to_string()),
    }
}
/// Arguments go directly to ffmpeg.exe. No shell, URLs, playlist files, or external demuxers.
pub fn decoder(base: &Path, input: &Path) -> Result<Command, String> {
    let file = base.join("bin/ffmpeg.exe");
    if !file.is_file() {
        return Err("缺少 bin/ffmpeg.exe，请保留完整程序目录".into());
    }
    if !input.is_file() || !EXTENSIONS.contains(&ext(input).as_str()) {
        return Err("请选择支持的本地视频、动图或图片".into());
    }
    let mut c = Command::new(file);
    c.creation_flags(0x08000000).stdin(Stdio::null()).current_dir(base)
  .args(["-nostdin","-hide_banner","-nostats","-threads","2","-filter_threads","1","-protocol_whitelist","file,pipe",
         "-format_whitelist","mov,mp4,m4a,3gp,3g2,mj2,avi,matroska,webm,gif,image2,png_pipe,jpeg_pipe,mjpeg,webp_pipe,bmp_pipe"]);
    Ok(c)
}
pub fn run(mut cmd: Command, timeout: u64) -> Result<String, String> {
    let mut child = cmd
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stream = child.stderr.take().ok_or("无法读取解码器状态")?;
    let reader = std::thread::spawn(move || {
        let mut data = vec![];
        let mut s = stream.take(65536);
        let _ = s.read_to_end(&mut data);
        String::from_utf8_lossy(&data).into_owned()
    });
    let limit = Instant::now() + Duration::from_secs(timeout);
    let status = loop {
        match child.try_wait() {
            Ok(Some(code)) => break code,
            Ok(None) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err("解码超时或执行失败".into());
            }
        }
    };
    let info = reader.join().map_err(|_| "解码器读取错误")?;
    if !status.success() {
        return Err(format!(
            "无法解码，{}",
            info.lines()
                .rev()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(270)
                .collect::<String>()
        ));
    }
    Ok(info)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub name: String,
    pub group: String,
    pub file: String,
    pub thumb: String,
    pub sha256: String,
    pub bytes: u64,
    pub source: Value,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub fps: Option<f64>,
    pub codec: String,
    #[serde(default)]
    pub decode_verified: bool,
}
impl Asset {
    pub fn summary(&self) -> Value {
        json!({"id":self.id,"name":self.name,"group":self.group,"width":self.width,"height":self.height,
   "duration":self.duration,"bytes":self.bytes,"fps":self.fps,"codec":self.codec,"file":self.file,
   "package":self.source.get("package"),"kind":if self.group=="本地导入"{"user"}else{"official"}})
    }
}
#[derive(Clone)]
pub struct Catalog {
    pub base: PathBuf,
    pub cuts: Cuts,
    pub builtin: Vec<Asset>,
    pub extra: Vec<Asset>,
    pub warnings: Vec<String>,
}
impl Catalog {
    pub fn load(base: &Path) -> Result<Self, String> {
        let folder = base.join("media");
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let mut catalog = Self {
            base: base.to_owned(),
            cuts: Cuts::default(),
            builtin: json_read(&folder.join("catalog.json"))?,
            extra: json_read(&folder.join("additional.json"))?,
            warnings: Vec::new(),
        };
        let mut warnings = Vec::new();
        for r in catalog.rows() {
            if !r.id.chars().all(|c| c.is_ascii_hexdigit()) || r.id.len() != 16 {
                return Err("素材编号格式错误".into());
            }
            if rel(&folder, &r.file).is_err() {
                warnings.push(format!("{} 文件丢失", r.name));
            }
        }
        catalog.warnings = warnings;
        catalog.load_cuts();
        Ok(catalog)
    }
    pub fn rows(&self) -> impl Iterator<Item = &Asset> {
        self.builtin.iter().chain(self.extra.iter())
    }
    pub fn get(&self, id: &str) -> Result<&Asset, String> {
        self.rows()
            .find(|r| r.id == id)
            .ok_or_else(|| "未找到这条素材".into())
    }
    pub fn file(&self, id: &str) -> Result<PathBuf, String> {
        let f = rel(&self.base.join("media"), &self.get(id)?.file)?;
        if EXTENSIONS.contains(&ext(&f).as_str()) {
            Ok(f)
        } else {
            Err("格式不受支持".into())
        }
    }
    pub fn thumb(&self, id: &str) -> Result<String, String> {
        self.jpeg(&self.get(id)?.thumb)
    }
    pub(crate) fn jpeg(&self, thumb: &str) -> Result<String, String> {
        let f = rel(&self.base.join("media"), thumb)?;
        if ext(&f) != "jpg" || f.metadata().map_err(|e| e.to_string())?.len() > 1048576 {
            return Err("预览图无效".into());
        }
        let data = fs::read(&f).map_err(|e| e.to_string())?;
        if !data.starts_with(&[255, 216]) {
            return Err("非 JPEG 预览".into());
        }
        Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(data)))
    }
    pub fn list(&self) -> Vec<Value> {
        self.rows().map(|a| self.panel_summary(a)).collect()
    }
    pub fn save(&self) -> Result<(), String> {
        atomic(&self.base.join("media/additional.json"), &self.extra)
    }
    pub fn import(&mut self, path: &Path, panel: Panel) -> Result<(String, bool), String> {
        let name = path
            .file_stem()
            .ok_or("无文件名")?
            .to_string_lossy()
            .chars()
            .take(100)
            .collect::<String>();
        let source = if still(path) || ext(path) == "gif" {
            json!({"source":"local"})
        } else {
            json!({"source":"local","panels":[panel.name()]})
        };
        let (id, added) = self.ingest(path, &name, "本地导入", source, false)?;
        if !added {
            if let Some(pos) = self
                .extra
                .iter()
                .position(|r| r.id == id && !r.available(panel))
            {
                let previous = self.extra[pos].source.clone();
                if !self.extra[pos].allow_import(panel) {
                    return Err("视频的目标屏幕记录无效".into());
                }
                if let Err(e) = self.save() {
                    self.extra[pos].source = previous;
                    return Err(e);
                }
                return Ok((id, true));
            }
        }
        Ok((id, added))
    }
    pub fn ingest(
        &mut self,
        path: &Path,
        title: &str,
        group: &str,
        source: Value,
        check_all: bool,
    ) -> Result<(String, bool), String> {
        if !path.is_absolute()
            || !path.is_file()
            || path.to_string_lossy().starts_with(r"\\")
            || !EXTENSIONS.contains(&ext(path).as_str())
        {
            return Err("仅支持本机媒体文件".into());
        }
        let size = path.metadata().map_err(|e| e.to_string())?.len();
        if size == 0 || size > 8589934592 {
            return Err("文件为空或超过 8 GiB".into());
        }
        let hash = digest(path)?;
        let id = hash[..16].to_owned();
        // Importing a bundled rendition reuses its parent clip. A small copy can
        // never become the source of a large clip, or vice versa.
        if group == "本地导入" {
            if let Some(cut) = self
                .cuts
                .iter()
                .flat_map(|m| m.values())
                .find(|c| c.sha256 == hash)
            {
                return Ok((cut.id.clone(), false));
            }
        }
        if let Some(r) = self.rows().find(|r| r.id == id) {
            if r.sha256 != hash {
                return Err("文件编号冲突".into());
            }
            if let Ok(current) = self.file(&id) {
                if digest(&current)? != hash {
                    return Err(format!("同编号文件 {id} 已改变，未覆盖"));
                }
                return Ok((id, false));
            }
        }
        let media = self.base.join("media");
        let sub = if source["origin"] == "official-cdn" {
            let p = crate::device::PANELS.into_iter()
                .find(|p| source["panels"][0] == p.name()).ok_or("请选择一个目标屏幕")?;
            crate::official::folder(p)
        } else if group == "本地导入" {
            "我的素材".to_owned()
        } else {
            "表盘资源".to_owned()
        };
        let file = format!("{sub}/{id}.{}", ext(path));
        let thumb = format!("预览/{id}.jpg");
        let dest = media.join(&file);
        let dest_thumb = media.join(&thumb);
        let copy = Temp::new(&media.join(sub), &ext(path))?;
        fs::copy(path, &copy.0).map_err(|e| e.to_string())?;
        if digest(&copy.0)? != hash {
            return Err("导入过程中源文件已改变，请重试".into());
        }
        let preview = Temp::new(&media.join("预览"), "jpg")?;
        let info = make_thumb(&self.base, &copy.0, &preview.0, &source)?;
        let (width, height, duration, fps, codec) = parse_info(&info)?;
        if source["origin"]=="official-cdn" {
            let shape = crate::device::PANELS.into_iter()
                .find(|p| source["panels"][0] == p.name()).map(Panel::size);
            if shape != Some((width as usize,height as usize)) ||
                (ext(path)=="mp4" && (codec!="h264" || fps!=Some(12.0))) {
                return Err("适配结果的尺寸或帧率与目标屏幕不符，已取消保存。".into());
            }
            if dest.exists() && digest(&dest)? != hash {
                return Err("保存位置已有不同内容的文件，保留原文件。".into());
            }
        }
        if check_all {
            let mut check = decoder(&self.base, &copy.0)?;
            check
                .args(["-v", "error", "-xerror", "-i"])
                .arg(&copy.0)
                .args(["-map", "0:v:0", "-an", "-f", "null", "-"]);
            run(check, 120)?;
        }
        fs::rename(&copy.0, &dest).map_err(|e| e.to_string())?;
        fs::rename(&preview.0, &dest_thumb).map_err(|e| e.to_string())?;
        let asset = Asset {
            id: id.clone(),
            name: title.into(),
            group: group.into(),
            file,
            thumb,
            sha256: hash,
            bytes: size,
            source,
            width,
            height,
            duration,
            fps,
            codec,
            decode_verified: check_all,
        };
        if let Some(r) = self.extra.iter_mut().find(|x| x.id == id) {
            *r = asset
        } else {
            self.extra.push(asset)
        }
        self.save()?;
        Ok((id, true))
    }
    pub fn rebuild_thumbs(&self) -> Result<usize, String> {
        let dir = self.base.join("media/预览");
        let mut count = 0;
        for entry in self.rows() {
            let file = self.file(&entry.id)?;
            if alpha_filter(&file).is_empty() {
                continue;
            }
            if entry.thumb != format!("预览/{}.jpg", entry.id) || digest(&file)? != entry.sha256 {
                return Err(format!("{} 的记录已改变，未重建缩略图", entry.name));
            }
            let tmp = Temp::new(&dir, "jpg")?;
            make_thumb(&self.base, &file, &tmp.0, &entry.source)?;
            fs::rename(&tmp.0, dir.join(format!("{}.jpg", entry.id))).map_err(|e| e.to_string())?;
            count += 1;
        }
        Ok(count)
    }
    pub fn check(&self) -> Result<usize, String> {
        let mut n = 0;
        for r in self.rows() {
            if digest(&self.file(&r.id)?)? != r.sha256 {
                return Err(format!("{} 校验不一致", r.name));
            }
            self.thumb(&r.id)?;
            n += 1;
        }
        Ok(n)
    }
}
type VideoInfo = (u32, u32, f64, Option<f64>, String);
fn parse_info(info: &str) -> Result<VideoInfo, String> {
    let input = info.split("Stream mapping:").next().unwrap_or(info);
    let video = input
        .lines()
        .find(|s| s.trim_start().starts_with("Stream #") && s.contains(": Video:"))
        .ok_or("没有视频轨道")?;
    // An MP4 stream often starts with "[0x1]". The actual dimensions form
    // a nonzero, decimal, comma-separated field after the pixel format.
    let m = Regex::new(r",\s*([1-9][0-9]{0,4})x([1-9][0-9]{0,4})\b")
        .unwrap()
        .captures(video)
        .ok_or("无法读取原始分辨率")?;
    let (w, h) = (
        m[1].parse::<u32>().unwrap_or(0),
        m[2].parse::<u32>().unwrap_or(0),
    );
    if w == 0 || h == 0 || w > 16384 || h > 16384 || w as u64 * h as u64 > 67000000 {
        return Err("画面尺寸超出限制".into());
    }
    let codec = video
        .split("Video:")
        .nth(1)
        .and_then(|v| v.split([',', ' ']).find(|v| !v.is_empty()))
        .unwrap_or("unknown")
        .to_string();
    let duration = Regex::new(r"Duration: (\d+):(\d+):(\d+(?:\.\d+)?)")
        .unwrap()
        .captures(input)
        .map(|m| {
            m[1].parse::<f64>().unwrap_or_default() * 3600.0
                + m[2].parse::<f64>().unwrap_or_default() * 60.0
                + m[3].parse::<f64>().unwrap_or_default()
        })
        .unwrap_or_default();
    let fps = Regex::new(r"([\d.]+) fps")
        .unwrap()
        .captures(video)
        .and_then(|m| m[1].parse().ok());
    Ok((w, h, duration, fps, codec))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mp4_track_id_is_not_a_resolution() {
        let track = "Title: Video: teaser, 10x10\n  Duration: 00:00:19.98\n  Stream #0:0[0x1](und): Video: h264 (Main) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1201 kb/s, 60 fps, 60 tbr";
        assert_eq!(
            parse_info(track).unwrap(),
            (1920, 1080, 19.98, Some(60.), "h264".into())
        );
        assert_eq!(
            parse_info(&track.replace("1920x1080", "800x800"))
                .unwrap()
                .0,
            800
        );
        assert!(parse_info(&track.replace("1920x1080", "0x1")).is_err());
        assert!(parse_info(&track.replace("1920x1080", "64000x64000")).is_err());
    }
    #[test]
    fn prevents_path_escape() {
        assert!(rel(Path::new("media"), "../Cargo.toml").is_err());
        assert!(rel(Path::new("media"), "C:/foo").is_err());
    }
    #[test]
    fn read_video_info() {
        assert_eq!(parse_info("Duration: 00:01:05.5\n Stream #0:0: Video: h264 (High), yuv420p, 1920x1080 [SAR 1:1], 25 fps").unwrap(),(1920,1080,65.5,Some(25.0),"h264".into()));
        assert!(parse_info("Audio: flac").is_err());
    }
}
