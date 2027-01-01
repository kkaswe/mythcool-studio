//! Keep a stable asset ID in a playlist. Select a validated rendition for its panel at use time.
use crate::{
    device::{Panel, PANELS},
    media::{self, Asset, Catalog},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    pub id: String,
    pub panel: String,
    pub source_file: String,
    pub source_sha256: String,
    pub file: String,
    pub width: usize,
    pub height: usize,
    pub bytes: u64,
    pub sha256: String,
    pub fps: f64,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub thumb: Option<String>,
}
pub type Cuts = [BTreeMap<String, Cut>; 2];

impl Asset {
    pub fn video(&self) -> bool {
        matches!(
            media::ext(Path::new(&self.file)).as_str(),
            "mp4" | "avi" | "m4v" | "mkv" | "mov" | "webm"
        )
    }

    // Downloaded renditions (including live dial backgrounds) are screen specific.
    // Preserve the legacy behavior for existing shared images and GIFs.
    pub fn available(&self, p: Panel) -> bool {
        if self.source["origin"] == "official-cdn" {
            return self.source["panels"][0] == p.name();
        }
        if !self.video() || self.group != "本地导入" {
            return true;
        }
        match self.source.get("panels") {
            None => true,
            Some(v) => v
                .as_array()
                .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(p.name()))),
        }
    }
    pub fn allow_import(&mut self, p: Panel) -> bool {
        if self.available(p) || self.source["origin"] == "official-cdn" {
            return false;
        }
        let Some(list) = self.source.get_mut("panels").and_then(Value::as_array_mut) else {
            return false;
        };
        list.push(json!(p.name()));
        true
    }
}

pub fn folder(p: Panel) -> String {
    let (w, h) = p.size();
    format!("双屏适配/{}_{w}x{h}", p.name())
}
fn validate(catalog: &Catalog, cut: &Cut) -> Result<Panel, String> {
    let p = PANELS
        .into_iter()
        .find(|p| p.name() == cut.panel)
        .ok_or("未知目标屏幕")?;
    let a = catalog.get(&cut.id)?;
    if !a.video()
        || !a.available(p)
        || cut.source_file != a.file
        || cut.source_sha256 != a.sha256
        || cut.id != a.id
        || (cut.width, cut.height) != p.size()
        || cut.bytes == 0
        || !cut.fps.is_finite()
        || cut.fps <= 0.0
    {
        return Err("屏幕型号、分辨率或原片记录不符".into());
    }
    let dir = folder(p);
    let base = &catalog.base.join("media");
    if Path::new(&cut.file).parent() != Some(Path::new(&dir))
        || media::ext(Path::new(&cut.file)) != "mp4"
    {
        return Err("视频目录不属于当前屏幕".into());
    }
    let file = media::rel(base, &cut.file)?;
    if file.metadata().map_err(|e| e.to_string())?.len() != cut.bytes
        || media::digest(&file)? != cut.sha256
    {
        return Err("屏幕版视频校验失败".into());
    }
    Ok(p)
}

impl Catalog {
    pub fn load_cuts(&mut self) {
        let path = self.base.join("media/variants.json");
        let records: Vec<Value> = match media::json_read(&path) {
            Ok(v) => v,
            Err(_) => {
                self.warnings
                    .push("无法读取双屏适配清单，视频将用原片适配。".into());
                return;
            }
        };
        let mut seen = BTreeSet::new();
        for raw in records {
            let Ok(mut cut) = serde_json::from_value::<Cut>(raw) else {
                self.warnings
                    .push("一条屏幕版视频记录无效，已跳过。".into());
                continue;
            };
            match validate(self, &cut) {
                Ok(p) => {
                    let index = p.index();
                    if !seen.insert((index, cut.id.clone())) {
                        self.cuts[index].remove(&cut.id);
                        self.warnings
                            .push(format!("{} 有重复的适配记录，使用原片。", p.name()));
                        continue;
                    }
                    if let Some(thumb) = &cut.thumb {
                        let expected = format!("双屏适配/预览/{}_{}.jpg", p.name(), cut.id);
                        if *thumb != expected
                            || media::rel(&self.base.join("media"), thumb).is_err()
                        {
                            cut.thumb = None;
                        }
                    }
                    self.cuts[index].insert(cut.id.clone(), cut);
                }
                Err(e) => self
                    .warnings
                    .push(format!("{} {e}，将使用原片。", cut.panel)),
            }
        }
    }
    pub fn cut(&self, p: Panel, id: &str) -> Option<&Cut> {
        self.cuts[p.index()].get(id)
    }
    pub fn playback_file(
        &self,
        id: &str,
        panel: Panel,
        screen_version: bool,
    ) -> Result<PathBuf, String> {
        let a = self.get(id)?;
        if !a.available(panel) {
            return Err(format!(
                "{} 未加入 {} 的素材库，请先切换到目标屏。",
                a.name,
                panel.name()
            ));
        }
        if let Some(v) = self.cut(panel, id).filter(|_| screen_version) {
            let path = media::rel(&self.base.join("media"), &v.file)?;
            if path.metadata().map_err(|e| e.to_string())?.len() != v.bytes {
                return Err(format!(
                    "{} 屏幕版文件已改变，请重新载入素材库。",
                    panel.name()
                ));
            }
            return Ok(path);
        }
        self.file(id)
    }
    pub fn video_list(&self, p: Panel, profile: &crate::render::Profile) -> Result<Value, String> {
        let mut rows = vec![];
        for a in self.rows().filter(|a| a.video() && a.available(p)) {
            let path = self.playback_file(&a.id, p, profile.screen_video())?;
            let cut = self.cut(p, &a.id).filter(|_| profile.screen_video());
            let (w, h) = cut
                .map(|v| (v.width, v.height))
                .unwrap_or((a.width as usize, a.height as usize));
            let sha = cut.map_or(a.sha256.as_str(), |v| v.sha256.as_str());
            if media::digest(&path)? != sha {
                return Err(format!("{} 播放文件未通过校验", a.name));
            }
            let area = crate::render::VideoArea::for_item(self, p, profile, &a.id)?;
            rows.push(json!({
                "sideMargin":area.margin(),"floatRoom":area.room(),
                "id":a.id,"name":a.name,"file":cut.map_or(a.file.as_str(),|v|v.file.as_str()),
                "width":w,"height":h,"sha256":sha,"adapted":cut.is_some() || a.source["origin"]=="official-cdn",
                "inPlaylist":profile.playlist.contains(&a.id)
            }));
        }
        Ok(
            json!({"ok":true,"model":p.name(),"output":p.size(),"items":rows,
            "count":rows.len(),"videoVersion":profile.video_version,"warnings":self.warnings}),
        )
    }
    pub fn panel_summary(&self, a: &Asset) -> Value {
        let mut summary = a.summary();
        let mut versions = json!({});
        for p in PANELS {
            if let Some(cut) = self.cut(p, &a.id) {
                versions[p.name()] = json!({"file":cut.file,"bytes":cut.bytes,"width":cut.width,"height":cut.height,"fps":cut.fps,"duration":cut.duration.unwrap_or(a.duration)});
            }
        }
        summary["versions"] = versions;
        summary["video"] = json!(a.video());
        if a.source["origin"] == "official-cdn" {
            summary["officialKey"] = a.source["officialKey"].clone();
            summary["liveFace"] = a.source["liveFace"].clone();
        }
        summary["panels"] = json!(PANELS
            .into_iter()
            .filter(|p| a.available(*p))
            .map(|p| p.name())
            .collect::<Vec<_>>());
        summary
    }
    pub fn panel_thumb(&self, id: &str, p: Option<Panel>) -> Result<String, String> {
        if let Some(panel) = p {
            if !self.get(id)?.available(panel) {
                return Err("该视频未导入此屏幕".into());
            }
            if let Some(thumb) = self.cut(panel, id).and_then(|v| v.thumb.as_deref()) {
                if let Ok(url) = self.jpeg(thumb) {
                    return Ok(url);
                }
            }
        }
        self.thumb(id)
    }
    pub fn variant_count(&self) -> usize {
        self.cuts.iter().map(|m| m.len()).sum::<usize>()
            + self.rows().filter(|a|a.video() && a.source["origin"]=="official-cdn").count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Profile, Settings};
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Library {
        base: PathBuf,
        id: String,
    }
    impl Drop for Library {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }
    impl Library {
        fn new(user: bool) -> Self {
            let base = std::env::temp_dir().join(format!(
                "mythcool-panels-{}-{}-{}",
                std::process::id(),
                crate::now_ms(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&base).unwrap();
            let media = base.join("media");
            fs::create_dir(&media).unwrap();
            let hash = media::sha(b"shared source");
            let id = hash[..16].to_owned();
            fs::write(media.join("source.mp4"), b"shared source").unwrap();
            let mut asset = json!({"id":id,"group":"背景","name":"Example","file":"source.mp4","thumb":"poster.jpg","bytes":13,"width":1280,"height":720,"fps":24,"duration":2,"codec":"h264","sha256":hash,"source":{}});
            if user {
                asset["source"] = json!({"panels":["MCVKC03"]});
                asset["group"] = json!("本地导入");
            }
            media::atomic(
                &media.join(if user {
                    "additional.json"
                } else {
                    "catalog.json"
                }),
                &vec![asset],
            )
            .unwrap();
            let mut list = Vec::new();
            if !user {
                for p in PANELS {
                    let file = format!("{}/movie.mp4", folder(p));
                    let (w, h) = p.size();
                    fs::create_dir_all(media.join(folder(p))).unwrap();
                    fs::write(media.join(&file), p.name()).unwrap();
                    list.push(json!({"id":id,"panel":p.name(),"sourceFile":"source.mp4","sourceSha256":hash,"file":file,"width":w,"height":h,"bytes":p.name().len(),"sha256":media::sha(p.name().as_bytes()),"fps":16}));
                }
            }
            media::atomic(&media.join("variants.json"), &list).unwrap();
            Self { base, id }
        }
        fn catalog(&self) -> Catalog {
            Catalog::load(&self.base).unwrap()
        }
        fn change(&self, f: impl FnOnce(&mut Vec<Value>)) {
            let path = self.base.join("media/variants.json");
            let mut list = media::json_read(&path).unwrap();
            f(&mut list);
            media::atomic(&path, &list).unwrap();
        }
    }
    #[test]
    fn both_panels_keep_ids_but_resolve_different_files() {
        let lib = Library::new(false);
        let c = lib.catalog();
        assert_eq!(c.variant_count(), 2);
        for p in PANELS {
            let path = c.playback_file(&lib.id, p, true).unwrap();
            assert_eq!(fs::read_to_string(path).unwrap(), p.name());
            assert_eq!(
                c.playback_file(&lib.id, p, false).unwrap(),
                c.file(&lib.id).unwrap()
            );
            assert_eq!(c.list()[0]["versions"][p.name()]["width"], p.size().0);
        }
    }
    #[test]
    fn missing_or_wrong_size_never_uses_the_other_panel() {
        let lib = Library::new(false);
        lib.change(|r| r[0]["width"] = json!(960));
        let c = lib.catalog();
        assert_eq!(c.variant_count(), 1);
        assert_eq!(
            c.playback_file(&lib.id, Panel::Small, true).unwrap(),
            c.file(&lib.id).unwrap()
        );
        assert!(c.cut(Panel::Large, &lib.id).is_some());
        lib.change(|r| r.clear());
        assert_eq!(lib.catalog().variant_count(), 0);
    }
    #[test]
    fn duplicate_or_misdirected_assets_are_not_played() {
        let lib = Library::new(false);
        lib.change(|r| {
            r[1]["file"] = r[0]["file"].clone();
            r[1]["sha256"] = r[0]["sha256"].clone();
            r.push(r[0].clone());
        });
        let c = lib.catalog();
        assert_eq!(c.variant_count(), 0);
        assert_eq!(c.warnings.len(), 2);
    }
    #[test]
    fn invalid_hash_or_stale_source_falls_back_to_original() {
        let lib = Library::new(false);
        lib.change(|r| {
            r[0]["sha256"] = json!("bad");
            r[1]["sourceSha256"] = json!("bad")
        });
        let c = lib.catalog();
        assert_eq!(c.variant_count(), 0);
        for p in PANELS {
            assert_eq!(
                c.playback_file(&lib.id, p, true).unwrap(),
                c.file(&lib.id).unwrap()
            )
        }
    }
    #[test]
    fn imported_video_is_private_to_panel_until_explicit_second_import() {
        let lib = Library::new(true);
        let mut c = lib.catalog();
        let cfg = Profile {
            playlist: vec![lib.id.clone()],
            ..Default::default()
        };
        assert!(cfg.check_for(&c, Panel::Large).is_ok());
        assert!(cfg.check_for(&c, Panel::Small).is_err());
        assert!(c.playback_file(&lib.id, Panel::Small, false).is_err());
        let path = c.file(&lib.id).unwrap();
        assert_eq!(
            c.import(&path, Panel::Small).unwrap(),
            (lib.id.clone(), true)
        );
        assert_eq!(
            c.import(&path, Panel::Small).unwrap(),
            (lib.id.clone(), false)
        );
        let after = lib.catalog();
        assert_eq!(after.rows().count(), 1);
        for p in PANELS {
            assert!(cfg.check_for(&after, p).is_ok())
        }
    }
    #[test]
    fn listing_and_playback_use_the_same_version() {
        let lib = Library::new(false);
        let c = lib.catalog();
        let mut profile = Profile {
            playlist: vec![lib.id.clone()],
            ..Default::default()
        };
        for p in PANELS {
            let result = c.video_list(p, &profile).unwrap();
            assert_eq!(result["model"], p.name());
            assert_eq!(result["count"], 1);
            let row = &result["items"][0];
            assert_eq!(row["inPlaylist"], true);
            assert_eq!(row["width"], p.size().0);
            assert_eq!(row["height"], p.size().1);
            assert_eq!(row["adapted"], true);
            assert_eq!(row["file"], c.cut(p, &lib.id).unwrap().file);
        }
        profile.video_version = crate::render::VideoVersion::Original;
        let listing = c.video_list(Panel::Small, &profile).unwrap();
        assert_eq!(listing["items"][0]["file"], "source.mp4");
        assert_eq!(listing["items"][0]["adapted"], false);
    }
    #[test]
    fn previous_profiles_preserve_both_lists() {
        let lib = Library::new(false);
        let cfg = json!({"small":{"playlist":[lib.id],"opacity":55},"large":{"playlist":[],"rotation":90}});
        let dir = lib.base.join("data");
        fs::create_dir(&dir).unwrap();
        media::atomic(&dir.join("settings.json"), &cfg).unwrap();
        let s = Settings::load(&lib.catalog()).unwrap();
        assert_eq!(s.small.playlist, vec![lib.id.clone()]);
        assert!(s.large.playlist.is_empty());
        assert!(s.small.screen_video() && s.large.screen_video());
        assert_eq!((s.small.opacity, s.large.rotation), (55, 90));
    }
    #[test]
    fn importing_bundled_cut_does_not_duplicate_it() {
        let lib = Library::new(false);
        let mut c = lib.catalog();
        let path = c.playback_file(&lib.id, Panel::Small, true).unwrap();
        assert_eq!(
            c.import(&path, Panel::Large).unwrap(),
            (lib.id.clone(), false)
        );
        assert_eq!(c.rows().count(), 1);
    }
}
