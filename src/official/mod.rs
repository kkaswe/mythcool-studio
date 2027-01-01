//! Opt-in, screen-specific imports from the public Myth.Cool distribution.
//! Listing uses only names in this program and local state, never the network.
mod import;
mod transport;

use crate::{
    device::{Lock, Panel},
    gallery,
    media::{self, Catalog},
    presets,
    stream::guard,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Video(u32, u32),
    Face(&'static str, &'static str),
    Sample(u32),
}
struct Item {
    key: String,
    title: &'static str,
    relative: String,
    kind: Kind,
    detail: &'static str,
}
impl Item {
    fn path(&self) -> String {
        format!("{}{}", gallery::PREFIX, self.relative)
    }
    fn category(&self) -> &'static str {
        match self.kind {
            Kind::Video(..) => "video",
            Kind::Face(..) => "face",
            Kind::Sample(_) => "sample",
        }
    }
    fn present(&self, c: &Catalog, views: &Value, p: Panel) -> bool {
        match self.kind {
            Kind::Sample(n) => views["views"].as_array().into_iter().flatten().any(|r| {
                r["dial"] == n
                    && visible(r, p)
                    && r["images"]["cover"]["file"]
                        .as_str()
                        .is_some_and(|file| media::rel(&c.base.join("media"), file).is_ok())
            }),
            _ => c.rows().any(|a| {
                a.available(p)
                    && (a.source["officialKey"] == self.key
                        || (matches!(self.kind, Kind::Video(..))
                            && a.source["entry"] == self.path()
                            && c.cut(p, &a.id).is_some()))
                    && c.file(&a.id).is_ok()
            }),
        }
    }
}
pub(crate) fn visible(row: &Value, p: Panel) -> bool {
    row.get("panels").is_none_or(|panels| {
        panels
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s == p.name()))
    })
}
pub(crate) fn folder(p: Panel) -> String {
    let (w, h) = p.size();
    format!("官方素材/{}_{w}x{h}", p.name())
}
fn catalog() -> Vec<Item> {
    let mut items = Vec::new();
    for (key, title, file, detail) in [
        ("ocean", "海底世界", "vedio1", "20 秒 · 1920 × 1080"),
        (
            "rocky",
            "洛奇之战",
            "KillSpecialEffects/Rocky_Battle",
            "4.72 秒 · 1280 × 800",
        ),
        (
            "ice",
            "寒冰之刃",
            "KillSpecialEffects/kill2",
            "3.20 秒 · 1280 × 800",
        ),
        (
            "lizard",
            "小蜥蜴",
            "KillSpecialEffects/LittleLizard",
            "3.04 秒 · 1280 × 800",
        ),
        (
            "fire",
            "烈焰骷髅",
            "KillSpecialEffects/kill1",
            "2.08 秒 · 1280 × 800",
        ),
        (
            "glass",
            "玻璃碎裂",
            "KillSpecialEffects/glasscrash",
            "2 秒 · 1280 × 800",
        ),
    ] {
        items.push(Item {
            key: format!("video-{key}"),
            title,
            relative: format!("assets/vedio/{file}.mp4"),
            kind: if key == "ocean" {
                Kind::Video(1920, 1080)
            } else {
                Kind::Video(1280, 800)
            },
            detail,
        });
    }
    // Official clean backgrounds, with live widgets rendered by Studio. Never
    // use reference pictures with sample readings for these compositions.
    for (key, title, file, style, accent, detail) in [
        (
            "city",
            "霓虹夜城",
            "monitor/City.webp",
            "rings",
            "blue",
            "蓝色环形仪表",
        ),
        (
            "mechanical",
            "暗色机械",
            "monitorBack/bg.png",
            "meters",
            "gold",
            "琥珀刻度仪表",
        ),
        (
            "blue",
            "青蓝仪表",
            "monitorBack/img_no3_bg.png",
            "dashboard",
            "blue",
            "蓝色监控面板",
        ),
        (
            "rose",
            "紫红仪表",
            "monitorBack/img_no4_bg.png",
            "rings",
            "purple",
            "紫色环形仪表",
        ),
        (
            "spring",
            "落樱晴昼",
            "monitorBack/FallFlower/img_bg.webp",
            "strip",
            "white",
            "白色数据栏",
        ),
        (
            "portrait",
            "落樱夜色",
            "monitorBack/FallFlower2/img_bg.webp",
            "meters",
            "purple",
            "紫色刻度仪表",
        ),
        (
            "moon",
            "落樱薄暮",
            "monitorBack/FallFlower3/img_bg.webp",
            "dashboard",
            "mint",
            "薄荷色监控面板",
        ),
        (
            "dawn",
            "浅色晨曦",
            "monitorBack/bg_no1.webp",
            "rings",
            "white",
            "白色环形仪表",
        ),
        (
            "dusk",
            "暮色渐变",
            "monitorBack/bg_no2.webp",
            "strip",
            "gold",
            "琥珀数据栏",
        ),
        (
            "sakura",
            "春樱渐变",
            "monitorBack/bg_no3.webp",
            "meters",
            "mint",
            "薄荷色刻度仪表",
        ),
    ] {
        items.push(Item {
            key: format!("face-{key}"),
            title,
            relative: format!("assets/img/{file}"),
            kind: Kind::Face(style, accent),
            detail,
        });
    }
    for (index, title) in gallery::TITLES.iter().enumerate() {
        let n = index as u32 + 1;
        let ext = match n {
            22 | 24 | 26 => "jpg",
            29 | 31 | 32 => "webp",
            _ => "png",
        };
        items.push(Item {
            key: format!("sample-{n:02}"),
            title,
            relative: format!("waterSkin/assets/img/{n}.{ext}"),
            kind: Kind::Sample(n),
            detail: if (29..=31).contains(&n) {
                "含竖版 · 静态样图"
            } else {
                "静态样图"
            },
        });
    }
    items
}
// Some effects start on black or with a brief flash. Use the same representative
// frame in the picker and after import, for both display sizes.
pub(crate) fn poster_time(key: &str) -> Option<&'static str> {
    Some(match key {
        "video-ocean" => "7.50",
        "video-rocky" => "4.05",
        "video-ice" => "0.16",
        "video-lizard" => "1.50",
        "video-fire" => "0.85",
        "video-glass" => "1.78",
        _ => return None,
    })
}
fn selected(keys: &[String]) -> Result<Vec<Item>, String> {
    let all = catalog();
    if keys.is_empty() || keys.len() > all.len() || keys.iter().any(|s| s.len() > 32) {
        return Err("请勾选要下载的素材".into());
    }
    let wanted = keys.iter().collect::<BTreeSet<_>>();
    let items: Vec<_> = all
        .into_iter()
        .filter(|r| wanted.contains(&r.key))
        .collect();
    if items.len() != keys.len() {
        return Err("素材编号无效或重复，请重新选择。".into());
    }
    Ok(items)
}

struct Bundle {
    source: &'static transport::Source,
    entries: BTreeMap<String, Vec<u8>>,
}
impl Bundle {
    fn parse(source: &'static transport::Source, bytes: &[u8]) -> Result<Self, String> {
        let allowed = catalog()
            .into_iter()
            .map(|r| r.path())
            .collect::<BTreeSet<_>>();
        let mut entries = BTreeMap::new();
        for (name, data) in presets::entries(bytes)? {
            let sample = name.strip_prefix(gallery::PREFIX).and_then(gallery::role);
            if allowed.contains(&name) || matches!(sample, Some((1..=32, _))) {
                entries.insert(name, data.to_vec());
            }
        }
        if allowed.iter().any(|key| !entries.contains_key(key)) {
            return Err("此版本的官方素材目录不完整，已取消导入。".into());
        }
        Ok(Self { source, entries })
    }
    fn data(&self, item: &Item) -> Result<&[u8], String> {
        self.entries
            .get(&item.path())
            .map(Vec::as_slice)
            .ok_or("缺少已选素材".into())
    }
}

#[derive(Default)]
pub struct Session {
    busy: Mutex<()>,
    cancelled: AtomicBool,
    progress: Mutex<Value>,
    cache: Mutex<Option<Arc<Bundle>>>,
}
impl Session {
    fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err("已取消，之前完成的项目会保留。".into())
        } else {
            Ok(())
        }
    }
    fn report(&self, label: &str, done: usize, total: usize) {
        *guard(&self.progress) = json!({"label":label,"done":done,"total":total})
    }
    pub fn control(&self, action: &str) -> Result<Value, String> {
        match action {
            "status" => Ok(guard(&self.progress).clone()),
            "cancel" | "close" => {
                self.cancelled.store(true, Ordering::Release);
                if action == "close" {
                    guard(&self.cache).take();
                }
                Ok(Value::Null)
            }
            _ => Err("未知的下载操作".into()),
        }
    }
    pub fn list(&self, c: &Catalog, p: Panel) -> Value {
        let views = gallery::get(&c.base);
        let items=catalog().into_iter().map(|item|{
            let number=if let Kind::Sample(n)=item.kind{Some(n)}else{None};
            json!({"key":item.key,"title":item.title,"kind":item.category(),"detail":item.detail,
              "number":number,"installed":item.present(c,&views,p)})
        }).collect::<Vec<_>>();
        json!({"ok":true,"panel":p,"model":p.name(),"size":p.size(),"items":items,
            "cached":guard(&self.cache).is_some(),"transferBytes":transport::SOURCES[0].packed,
            "networkDownloads":0})
    }
    fn load(&self) -> Result<(Arc<Bundle>, usize), String> {
        if let Some(cache) = guard(&self.cache).clone() {
            return Ok((cache, 0));
        }
        let (source, data) = transport::fetch(self)?;
        let bundle = Arc::new(Bundle::parse(source, &data)?);
        let mut keep = guard(&self.cache);
        self.check()?;
        *keep = Some(bundle.clone());
        Ok((bundle, source.packed))
    }
    pub fn run(
        &self,
        base: &Path,
        action: &str,
        p: Panel,
        keys: &[String],
    ) -> Result<Value, String> {
        let _active = self
            .busy
            .try_lock()
            .map_err(|_| "已有素材下载任务，请稍候。")?;
        self.cancelled.store(false, Ordering::Release);
        self.report("正在核对本地素材", 0, 0);
        match action {
            "previews" if keys.is_empty() => {
                let (bundle, network) = self.load()?;
                let thumbs = import::previews(base, self, &bundle)?;
                Ok(
                    json!({"ok":true,"images":thumbs,"bytesReceived":network,"version":bundle.source.version}),
                )
            }
            "download" => {
                let mut items = selected(keys)?;
                let c = Catalog::load(base)?;
                let views = gallery::get(base);
                items.retain(|item| !item.present(&c, &views, p));
                if items.is_empty() {
                    return Ok(json!({"ok":true,"added":[],"skipped":keys,"failures":[],
                        "bytesReceived":0,"items":c.list(),"gallery":views,"listing":self.list(&c,p)}));
                }
                if items.iter().any(|v| !matches!(v.kind, Kind::Sample(_)))
                    && !base.join("bin/ffmpeg.exe").is_file()
                {
                    return Err("缺少 bin/ffmpeg.exe，请使用完整便携版。".into());
                }
                self.check()?;
                let (bundle, network) = self.load()?;
                // Library writes are serialized with manual imports, but we
                // never take the library lock while waiting on the network.
                let lock = Lock::new("library")?;
                let _guard = lock.acquire(10000)?;
                let mut c = Catalog::load(base)?;
                let mut views = media::json_read::<Value>(&base.join("media/gallery.json"))?;
                let mut added = Vec::new();
                let mut failures = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    if self.check().is_err() {
                        break;
                    }
                    if item.present(&c, &views, p) {
                        continue;
                    }
                    self.report(&format!("正在适配 · {}", item.title), i, items.len());
                    match import::install(&mut c, &mut views, p, item, &bundle, self) {
                        Ok(()) => added.push(item.key.clone()),
                        Err(e) => {
                            if self.check().is_ok() {
                                failures.push(json!({"key":item.key,"title":item.title,"error":e}))
                            }
                        }
                    }
                }
                let c = Catalog::load(base)?;
                let cancelled = self.check().is_err();
                let skipped: Vec<_> = keys
                    .iter()
                    .filter(|k| !items.iter().any(|i| &i.key == *k))
                    .collect();
                Ok(
                    json!({"ok":failures.is_empty() && !cancelled,"cancelled":cancelled,"added":added,"skipped":skipped,
                    "failures":failures,"model":p.name(),"bytesReceived":network,"version":bundle.source.version,
                    "items":c.list(),"gallery":gallery::get(base),"listing":self.list(&c,p)}),
                )
            }
            _ => Err("未知的官方素材请求".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_selection_is_explicit() {
        let all = catalog();
        assert_eq!(all.len(), 48);
        let keys = all.iter().map(|v| v.key.clone()).collect::<Vec<_>>();
        assert!(selected(&keys).is_ok());
        assert_eq!(
            all.iter().map(Item::path).collect::<BTreeSet<_>>().len(),
            48
        );
        for bad in [
            vec![],
            vec!["video-ocean", "video-ocean"],
            vec!["sample-00"],
            vec!["../dial.gpk"],
            vec!["https://example.com"],
            vec!["video-ocean", "bad"],
        ] {
            assert!(selected(&bad.into_iter().map(String::from).collect::<Vec<_>>()).is_err())
        }
    }
    #[test]
    fn references_have_target_screens() {
        let row = json!({"panels":["MCVKA08"]});
        assert!(visible(&row, Panel::Small));
        assert!(!visible(&row, Panel::Large));
        assert!(visible(&json!({}), Panel::Large));
    }
    #[test]
    fn cancelled_session_cannot_consume_a_block() {
        let s = Session::default();
        assert!(s.control("install").is_err());
        s.control("close").unwrap();
        assert!(s.check().is_err());
        assert!(transport::fetch(&s).is_err());
    }
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn create(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "studio-picker-{}-{}-{label}",
                std::process::id(),
                crate::now_ms()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if self.0.parent() == Some(std::env::temp_dir().as_path()) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    #[test]
    fn only_the_requested_reference_is_persisted() {
        let tmp = Scratch::create("sample");
        let session = Session::default();
        let mut entries = BTreeMap::new();
        for i in 1..=2 {
            let file = format!("{}waterSkin/assets/img/{i}.png", gallery::PREFIX);
            entries.insert(file, include_bytes!("../../icons/32.png").to_vec());
        }
        *guard(&session.cache) = Some(Arc::new(Bundle {
            source: &transport::SOURCES[0],
            entries,
        }));
        let keys = vec!["sample-02".to_string()];
        let r = session
            .run(&tmp.0, "download", Panel::Small, &keys)
            .unwrap();
        assert_eq!(r["bytesReceived"], 0);
        assert_eq!(r["added"], json!(keys));
        let views = r["gallery"]["views"].as_array().unwrap();
        assert_eq!(views.len(), 1);
        assert!(visible(&views[0], Panel::Small) && !visible(&views[0], Panel::Large));
        assert!(!tmp.0.join("media/表盘图鉴/1.png").exists());
        assert!(tmp.0.join("media/表盘图鉴/2.png").is_file());
        assert!(!tmp.0.join("data/settings.json").exists());
        let r = session
            .run(&tmp.0, "download", Panel::Large, &keys)
            .unwrap();
        assert_eq!(
            r["gallery"]["views"][0]["panels"],
            json!(["MCVKA08", "MCVKC03"])
        );
        session.control("close").unwrap();
        assert!(guard(&session.cache).is_none());
        let repeat = session
            .run(&tmp.0, "download", Panel::Large, &keys)
            .unwrap();
        assert_eq!(repeat["skipped"], json!(keys));
        assert_eq!(repeat["bytesReceived"], 0);
    }
    #[test]
    #[ignore = "explicit network and FFmpeg integration test"]
    fn live_preview_then_import_both_panels() {
        let tmp = Scratch::create("live");
        let ffmpeg = std::env::var_os("STUDIO_TEST_FFMPEG")
            .expect("set STUDIO_TEST_FFMPEG to a trusted ffmpeg.exe");
        std::fs::create_dir(tmp.0.join("bin")).unwrap();
        std::fs::copy(ffmpeg, tmp.0.join("bin/ffmpeg.exe")).unwrap();
        let s = Session::default();
        let r = s.run(&tmp.0, "previews", Panel::Small, &[]).unwrap();
        let images = r["images"].as_object().unwrap();
        assert_eq!(images.len(), 48);
        assert!(images
            .values()
            .all(|i| i.as_str().unwrap().starts_with("data:image/")));
        assert!(r["bytesReceived"].as_u64().unwrap() > 0);
        assert!(!tmp.0.join("media").exists());
        for p in [Panel::Large, Panel::Small] {
            let keys = vec!["face-city".into(), "video-rocky".into(), "sample-31".into()];
            let got = s.run(&tmp.0, "download", p, &keys).unwrap();
            assert_eq!(got["failures"], json!([]));
            assert_eq!(got["bytesReceived"], 0);
            assert_eq!(got["added"].as_array().unwrap().len(), keys.len());
            let c = Catalog::load(&tmp.0).unwrap();
            assert_eq!(c.rows().filter(|a| a.available(p)).count(), 2);
            for a in c.rows().filter(|a| a.available(p)) {
                assert_eq!((a.width as usize, a.height as usize), p.size());
                assert!(a.decode_verified);
                if a.video() {
                    assert_eq!(a.fps, Some(12.0))
                } else if p == Panel::Small {
                    assert_eq!(a.source["liveFace"]["metrics"], json!(["cpu", "cpuTemp"]));
                }
            }
        }
        assert_eq!(
            std::fs::read_dir(tmp.0.join("data/tmp")).unwrap().count(),
            0
        );
        assert!(!tmp.0.join("data/settings.json").exists());
        s.control("close").unwrap();
        assert!(guard(&s.cache).is_none());
    }
}
