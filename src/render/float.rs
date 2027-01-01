//! The movie is decoded independently. A second pass draws only in the unused side bands.
use super::*;

pub(super) const MIN_MARGIN: usize = 116;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_protection_ignores_cover_when_the_cut_already_has_padded_sides() {
        for fit in [Fit::Contain, Fit::Cover, Fit::Stretch] {
            assert_eq!(
                VideoArea::for_video(1920, 1080, true, 0, fit, false),
                VideoArea::Sides(158)
            );
            assert_eq!(
                VideoArea::for_video(1280, 800, true, 180, fit, false),
                VideoArea::Sides(190)
            );
            assert_eq!(
                VideoArea::for_video(800, 800, true, 0, fit, false),
                VideoArea::Sides(298)
            );
        }
        assert!(VideoArea::for_video(310, 480, false, 0, Fit::Contain, false).room());
        assert!(VideoArea::for_video(1920, 1080, true, 90, Fit::Contain, false).room());
        assert!(!VideoArea::for_video(1920, 1080, true, 270, Fit::Cover, false).room());
        assert!(!VideoArea::for_video(3840, 1440, false, 0, Fit::Contain, true).room());
        assert!(!VideoArea::for_video(800, 800, false, 0, Fit::Cover, false).room());
        assert!(!VideoArea::for_video(0, 800, true, 0, Fit::Cover, false).room());
        assert!(!VideoArea::for_video(400, 30, false, 0, Fit::Contain, false).room());
        assert!(!VideoArea::for_video(480, 1600, false, 0, Fit::Contain, true).room());
    }
    #[test]
    fn narrow_and_full_bleed_videos_have_no_glyph_or_background_leaks() {
        let mut layer = Overlay::new(Panel::Large);
        let cfg = Profile {
            metrics: Metric::ALL.to_vec(),
            style: Style::Dashboard,
            ..Profile::default()
        };
        let original = vec![63; 960 * 360 * 3];
        let mut frame = original.clone();
        layer.set_area(VideoArea::Sides(190));
        let m = Metrics::default();
        layer.apply(&cfg, &m, &mut frame).unwrap();
        assert_ne!(frame, original);
        for side in [0, 1, MIN_MARGIN - 1] {
            frame.clone_from(&original);
            layer.set_area(VideoArea::Sides(side));
            layer.apply(&cfg, &m, &mut frame).unwrap();
            assert_eq!(frame, original);
        }
    }
    #[test]
    fn same_sensor_sample_can_switch_sides_and_sizes_without_stale_pixels() {
        let mut layer = Overlay::new(Panel::Large);
        layer.set_area(VideoArea::Sides(158));
        let m = Metrics {
            at: 1,
            cpu: Some(38.),
            ..Metrics::default()
        };
        let mut cfg = Profile {
            metrics: Metric::ALL.to_vec(),
            style: Style::Rings,
            ..Profile::default()
        };
        for (dock, align, scale) in [
            (Dock::Right, FloatAlign::Top, 115),
            (Dock::Left, FloatAlign::Center, 70),
            (Dock::Both, FloatAlign::Bottom, 90),
        ] {
            cfg.float_dock = dock;
            cfg.float_align = align;
            cfg.float_scale = scale;
            let mut b = vec![44; 960 * 360 * 3];
            layer.apply(&cfg, &m, &mut b).unwrap();
            for row in b.chunks_exact(3 * 960) {
                assert!(row[3 * 158..3 * 802].iter().all(|v| *v == 44));
                if dock == Dock::Right {
                    assert!(row[..3 * 158].iter().all(|v| *v == 44));
                }
                if dock == Dock::Left {
                    assert!(row[3 * 802..].iter().all(|v| *v == 44));
                }
            }
            assert!(b.iter().any(|v| *v > 120));
        }
    }
    #[test]
    fn new_fields_are_optional_and_large_lists_validate() {
        let mut p: Profile =
            serde_json::from_str(r#"{"metrics":["cpu"],"anchor":"bottom"}"#).unwrap();
        let legacy = p.clone();
        assert_eq!(p.float_scale, 85);
        p.metrics = Metric::ALL.to_vec();
        assert_eq!(p.metrics.len(), 14);
        assert!(p.validate().is_ok());
        assert!(p.same_playback(&legacy));
        let mut invalid = p.clone();
        invalid.float_scale = 25;
        assert!(invalid.validate().is_err());
        invalid = p.clone();
        invalid.metrics[1] = Metric::Cpu;
        assert!(invalid.validate().is_err());
        let mut original = legacy.clone();
        p.fps = 16;
        p.rotation = 90;
        p.fit = Fit::Stretch;
        p.loop_one = true;
        p.video_version = VideoVersion::Original;
        assert!(!p.same_playback(&legacy));
        original.copy_overlay_from(&p);
        assert!(original.same_playback(&legacy));
        assert_eq!(original.metrics, p.metrics);
    }
    #[test]
    fn both_panels_draw_14_readings_without_clipping_last_row() {
        for panel in [Panel::Small, Panel::Large] {
            let mut layer = Overlay::new(panel);
            let (w, h) = panel.size();
            if panel == Panel::Large {
                layer.set_area(VideoArea::Sides(158));
            }
            let mut cfg = Profile {
                metrics: Metric::ALL.to_vec(),
                style: Style::Dashboard,
                ..Profile::default()
            };
            let mut prev = vec![0; w * h * 3];
            let m = Metrics {
                at: 2,
                uptime: 98019,
                ram_total: Some(24.),
                ram_used: Some(12.5),
                ..Metrics::default()
            };
            layer.apply(&cfg, &m, &mut prev).unwrap();
            let mut now = vec![0; w * h * 3];
            cfg.metrics.swap(12, 13);
            layer.apply(&cfg, &m, &mut now).unwrap();
            assert_ne!(prev, now);
            assert!(prev[..3 * w]
                .iter()
                .chain(&prev[3 * w * (h - 1)..])
                .all(|v| *v == 0));
        }
    }
    #[test]
    fn live_memory_and_uptime_keep_units_and_missing_sensors_stay_missing() {
        let m = Metrics {
            at: 8,
            ram_total: Some(24.),
            ram_used: Some(11.5),
            uptime: 7380,
            ..Metrics::default()
        };
        assert_eq!(compact_value(Metric::RamFree, &m).1, "12.5G");
        assert_eq!(compact_value(Metric::Uptime, &m).1, "2:03");
        assert_eq!(compact_value(Metric::CpuTemp, &m).1, "--");
        assert_eq!(
            compact_value(Metric::Rx, &Metrics { rx: Some(0.), ..m }).1,
            "0K/s"
        );
    }
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Dock {
    Left,
    #[default]
    Both,
    Right,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FloatAlign {
    Top,
    #[default]
    Center,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoArea {
    Normal,
    /// Zero or a narrow band deliberately draws nothing. No full-width fallback.
    Sides(usize),
}
impl VideoArea {
    pub fn for_item(c: &Catalog, p: Panel, profile: &Profile, id: &str) -> Result<Self, String> {
        let a = c.get(id)?;
        let moving = a.video() || crate::media::ext(std::path::Path::new(&a.file)) == "gif";
        if p != Panel::Large || !moving {
            return Ok(Self::Normal);
        }
        // The online picker stores only the fitted rendition. Recover the
        // original aspect ratio for the side bands, not the padded frame's.
        let fitted = a.source["origin"] == "official-cdn";
        let adapted = fitted || (profile.screen_video() && c.cut(p, id).is_some());
        let (w, h) = if fitted && a.source["sourceWidth"] == 1920 && a.source["sourceHeight"] == 1080 {
            (1920, 1080)
        } else if fitted && a.source["sourceWidth"] == 1280 && a.source["sourceHeight"] == 800 {
            (1280, 800)
        } else { (a.width,a.height) };
        Ok(Self::for_video(
            w,
            h,
            adapted,
            profile.rotation,
            profile.fit,
            a.group == "本地导入",
        ))
    }
    fn for_video(
        mut w: u32,
        mut h: u32,
        adapted: bool,
        rotation: u16,
        fit: Fit,
        import: bool,
    ) -> Self {
        let turn = matches!(rotation, 90 | 270);
        if w == 0 || h == 0 || ((!adapted || turn) && fit != Fit::Contain) {
            return Self::Sides(0);
        }
        if turn {
            if adapted {
                (w, h) = (360, 960)
            } else {
                std::mem::swap(&mut w, &mut h)
            }
        }
        // A local movie may have a display rotation in its container. Reserve the wider
        // of the two possible rectangles when only the encoded dimensions are known.
        if import && !adapted && w < h {
            std::mem::swap(&mut w, &mut h)
        }
        let (mw, mh) = Panel::Large.size();
        let width = (w as u64 * mh as u64).div_ceil(h as u64).min(mw as u64) as usize;
        // YUV subsampling may round a centred foreground to the previous even column.
        let margin = (mw - width) / 2;
        Self::Sides(margin.saturating_sub(2))
    }
    pub fn margin(self) -> Option<usize> {
        match self {
            Self::Normal => None,
            Self::Sides(v) => Some(v),
        }
    }
    pub fn room(self) -> bool {
        matches!(self,Self::Sides(m) if m>=MIN_MARGIN)
    }
}

fn compact_value(metric: Metric, m: &Metrics) -> (&'static str, String, Option<f64>) {
    let (_, value, frac) = metric.label(m);
    let label = match metric {
        Metric::Cpu => "CPU",
        Metric::Gpu => "GPU",
        Metric::Ram => "RAM",
        Metric::GpuTemp => "GPU °C",
        Metric::CpuTemp => "CPU °C",
        Metric::GpuClock => "MHz",
        Metric::Fan => "RPM",
        Metric::Rx => "DOWN",
        Metric::Tx => "UP",
        Metric::DiskRead => "READ",
        Metric::DiskWrite => "WRITE",
        Metric::RamUsed => "USED",
        Metric::RamFree => "FREE",
        Metric::Uptime => "TIME",
    };
    let value = match metric {
        Metric::Rx | Metric::Tx | Metric::DiskRead | Metric::DiskWrite => {
            let speed = match metric {
                Metric::Rx => m.rx,
                Metric::Tx => m.tx,
                Metric::DiskRead => m.disk_read,
                _ => m.disk_write,
            };
            speed
                .map(|v| {
                    if v >= 1024. {
                        format!("{:.1}G/s", v / 1024.)
                    } else if v >= 10. {
                        format!("{v:.0}M/s")
                    } else if v >= 1.0 {
                        format!("{v:.1}M/s")
                    } else {
                        format!("{:.0}K/s", v * 1024.)
                    }
                })
                .unwrap_or_else(|| "--".into())
        }
        Metric::GpuTemp | Metric::CpuTemp => value.trim_end_matches('°').into(),
        Metric::RamUsed | Metric::RamFree => value.replace(' ', ""),
        _ => value,
    };
    (label, value, frac)
}

impl Overlay {
    pub(super) fn draw_float(
        &mut self,
        canvas: &mut Surface,
        c: &Profile,
        m: &Metrics,
        clock: &str,
        date: &str,
    ) {
        if c.style == Style::None {
            return;
        }
        let large = self.w > 500;
        let (sw, sh) = (self.w as i32, self.h as i32);
        let (band, dock, align) = match self.area {
            VideoArea::Sides(b) if b >= MIN_MARGIN => (b as i32, c.float_dock, c.float_align),
            VideoArea::Sides(_) => return,
            VideoArea::Normal if large => (208, c.float_dock, c.float_align),
            VideoArea::Normal => (
                sw / 2,
                Dock::Both,
                if c.anchor == Anchor::Top {
                    FloatAlign::Top
                } else {
                    FloatAlign::Bottom
                },
            ),
        };
        let scale = if large { i32::from(c.float_scale) } else { 76 };
        let sc = |n: i32| (n * scale + 50) / 100;
        let pad = if large { 7 } else { 4 };
        let full_width = if large {
            sc(180).min(band - 2 * pad)
        } else {
            band - 2 * pad
        };
        let clock_only = c.style == Style::Clock;
        let banner = clock_only || c.style == Style::Dashboard;
        let count = if clock_only { 0 } else { c.metrics.len() };
        let double = dock == Dock::Both && count > 1;
        let rows = if double { count.div_ceil(2) } else { count };
        let (accent, background) = (c.accent.rgb(), 0x07121a);
        let alpha = (u16::from(c.opacity) * 255 / 100) as u8;
        let header = if clock_only {
            sc(82)
        } else if banner {
            if large {
                sc(44)
            } else {
                28
            }
        } else {
            0
        };
        let inner = if large { 6 } else { 4 };
        let row_h = if rows == 0 {
            0
        } else {
            let nominal = if large {
                sc(if c.style == Style::Strip { 33 } else { 41 })
            } else {
                24
            };
            nominal.min((sh - 2 * pad - header - inner * 2) / (rows as i32))
        };
        let max_h = header + row_h * rows as i32 + inner * 2;
        let y = match align {
            FloatAlign::Top => pad,
            FloatAlign::Center => (sh - max_h) / 2,
            FloatAlign::Bottom => sh - pad - max_h,
        };
        let w = full_width;
        let margin = (band - w) / 2;
        let label_size = (sc(15)).min(row_h - 4).min((w - 12) / 8).clamp(10, 17);
        for side in 0..(if double { 2 } else { 1 }) {
            let right = side == 1 || dock == Dock::Right;
            let x = if right { sw - margin - w } else { margin };
            let first = side * rows;
            let last = (first + rows).min(count);
            let n = last - first;
            let hh = header + (n as i32) * row_h + inner * 2;
            let y = y + match align {
                FloatAlign::Bottom => max_h - hh,
                FloatAlign::Center => (max_h - hh) / 2,
                _ => 0,
            };
            self.rect((x, y, w, hh), if large { 10 } else { 6 }, background, alpha);
            if clock_only {
                canvas.text(
                    clock,
                    (x + 3, y + inner, w - 6, header * 2 / 3),
                    sc(43).min(w / 3),
                    650,
                    0xffffff,
                    true,
                );
                canvas.text(
                    date,
                    (x + 2, y + inner + header * 2 / 3, w - 4, header / 3),
                    sc(16).min(w / 7),
                    600,
                    accent,
                    true,
                );
                continue;
            }
            if banner {
                let is_date = double && right;
                let txt = if is_date { date } else { clock };
                let size = if is_date {
                    sc(18).min(w / 7)
                } else {
                    sc(28).min(w / 4)
                };
                canvas.text(
                    txt,
                    (x + 3, y + inner - 2, w - 6, header),
                    size.min(header - 5),
                    650,
                    if is_date { accent } else { 0xffffff },
                    true,
                );
                self.rect((x + 9, y + inner + header - 2, w - 18, 1), 0, accent, 150);
            }
            for (offset, &metric) in c.metrics[first..last].iter().enumerate() {
                let yy = y + header + inner + offset as i32 * row_h;
                let (title, value, percent) = compact_value(metric, m);
                let mut left = x + if w < 120 { 5 } else { 8 };
                if c.style == Style::Rings && percent.is_some() && w >= 124 {
                    let r = ((row_h - 5) / 2).clamp(7, 12);
                    self.ring(left + r, yy + row_h / 2, r, 3, percent, accent);
                    left += 2 * r + 5;
                }
                let avail = x + w - left - if w < 120 { 5 } else { 8 };
                let label_w = (avail * 43 / 100).min(65);
                let right_w = avail - label_w;
                let bar = matches!(c.style, Style::Dashboard | Style::Meters)
                    && percent.is_some()
                    && row_h >= 24;
                let text_h = row_h - if bar { 4 } else { 0 };
                let num_sz = sc(22)
                    .min(text_h - 3)
                    .min(right_w * 17 / (10 * value.chars().count().max(1) as i32))
                    .clamp(10, 25);
                let lab_sz = label_size
                    .min(label_w * 16 / (10 * title.chars().count().max(1) as i32))
                    .max(10);
                canvas.text(
                    title,
                    (left, yy, label_w, text_h),
                    lab_sz,
                    650,
                    accent,
                    false,
                );
                canvas.text(
                    &value,
                    (left + label_w, yy, right_w, text_h),
                    num_sz,
                    650,
                    0xf7fbff,
                    true,
                );
                if bar {
                    let progress = (percent.unwrap_or_default().clamp(0., 100.) / 100.
                        * avail as f64)
                        .round() as i32;
                    let by = yy + row_h - 5;
                    if c.style == Style::Meters {
                        let count = 16;
                        for n in 0..count {
                            let x1 = n * avail / count;
                            let bw = (n + 1) * avail / count - x1 - 2;
                            self.rect(
                                (left + x1, by, bw, 3),
                                0,
                                if x1 < progress { accent } else { 0x354351 },
                                236,
                            );
                        }
                    } else {
                        self.rect((left, by, avail, 2), 0, 0x354351, 205);
                        if progress > 0 {
                            self.rect((left, by, progress, 2), 0, accent, 248);
                        }
                    }
                }
            }
        }
    }
}
