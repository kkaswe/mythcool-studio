//! Dial 31 uses the user's local, transparent layers. No vendor scripts or screenshot digits.
use super::*;
use crate::media;
use std::{path::Path, process::Command};

pub const BACKGROUND: &str = "577adc2833a615a6";
pub fn active(c: &Profile, panel: Panel, id: &str) -> bool {
    panel == Panel::Large && c.painter && c.rotation == 0 && id == BACKGROUND
}

// Coordinates are in the horizontal 960 by 360 space. USB rotation happens after composition.
const ART: [(&str, &str, i32, i32, i32, i32); 11] = [
    (
        "e3da940eae3d8c4a",
        "表盘资源/e3da940eae3d8c4a.png",
        40,
        -6,
        90,
        90,
    ),
    (
        "8f749f15ae6aaba4",
        "表盘资源/8f749f15ae6aaba4.png",
        206,
        275,
        160,
        160,
    ),
    (
        "481088154234ffbc",
        "表盘资源/481088154234ffbc.png",
        469,
        10,
        100,
        100,
    ),
    (
        "4ba11400ea5463b9",
        "表盘资源/4ba11400ea5463b9.png",
        690,
        -7,
        56,
        56,
    ),
    (
        "78b89c2bd460d5a4",
        "表盘资源/78b89c2bd460d5a4.png",
        729,
        -28,
        106,
        106,
    ),
    (
        "257b6f7183efabc0",
        "表盘资源/257b6f7183efabc0.png",
        881,
        90,
        138,
        138,
    ),
    (
        "59c0b5fb743a3bc0",
        "表盘资源/59c0b5fb743a3bc0.png",
        342,
        32,
        134,
        60,
    ),
    (
        "9ce020c047e8f097",
        "表盘资源/9ce020c047e8f097.png",
        817,
        87,
        134,
        60,
    ),
    (
        "24a93958209ec7d1",
        "表盘/dial31_fg_img_people_01.gif",
        8,
        99,
        164,
        254,
    ),
    (
        "4dfc939a28e66d60",
        "表盘/dial31_fgcp_img_01.gif",
        345,
        104,
        280,
        220,
    ),
    (
        "18348201fa571567",
        "表盘/dial31_fgcp_img_02.gif",
        644,
        11,
        170,
        300,
    ),
];
pub fn inputs(cmd: &mut Command, base: &Path, source: &Path, fps: u8) -> Result<(), String> {
    if !media::digest(source)?.starts_with(BACKGROUND) {
        return Err("31 号横屏背景校验未通过".into());
    }
    let mut graph = String::from("[0:v]setsar=1,format=rgb24[bg0];");
    let mut stage = 0;
    for (i, &(digest, file, x, y, w, h)) in ART.iter().enumerate() {
        let p = media::rel(&base.join("media"), file)?;
        if !media::digest(&p)?.starts_with(digest) {
            return Err(format!("31 号表盘图层校验未通过 {file}"));
        }
        let gif = file.ends_with(".gif");
        cmd.args([
            "-threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
            "-format_whitelist",
            if gif { "gif" } else { "png_pipe,image2" },
        ]);
        if gif {
            cmd.args(["-stream_loop", "-1"]);
        }
        cmd.arg("-i").arg(p);
        let n = i + 1;
        let split = if i == 6 || i == 7 {
            format!(",split=2[art{n}][copy{n}];")
        } else {
            format!("[art{n}];")
        };
        let pace = if gif {
            format!("fps={fps},")
        } else {
            String::new()
        };
        graph += &format!("[{n}:v]{pace}scale={w}:{h}:flags=bilinear,format=rgba,setsar=1{split}");
        let mut layer = |input: &str, sx: i32, sy: i32| {
            let next = stage + 1;
            graph+=&format!("[bg{stage}][{input}{n}]overlay=x={sx}:y={sy}:format=rgb:eof_action=repeat[bg{next}];");
            stage = next;
        };
        layer("art", x, y);
        if i == 6 {
            layer("copy", 491, 32)
        }
        if i == 7 {
            layer("copy", 817, 190)
        }
    }
    graph += &format!("[bg{stage}]format=bgr24[out31]");
    cmd.args([
        "-filter_complex_threads",
        "1",
        "-filter_complex",
        &graph,
        "-map",
        "[out31]",
    ]);
    Ok(())
}
pub(super) fn ink(x: usize, y: usize, alpha: u8) -> [u8; 4] {
    // GDI supplies a white coverage mask on the light paper areas.
    let green = (435..617).contains(&x) && (124..180).contains(&y)
        || (658..800).contains(&x) && (112..164).contains(&y);
    if green {
        [55, 131, 21, alpha]
    } else {
        [31, 29, 26, alpha]
    }
}
fn number(x: Option<u32>, unit: &str) -> String {
    x.map(|n| format!("{n}{unit}"))
        .unwrap_or_else(|| "--".into())
}
fn pct(x: Option<f64>) -> String {
    x.map(|v| format!("{v:.0}%")).unwrap_or_else(|| "--".into())
}
fn traffic(x: Option<f64>) -> String {
    match x {
        Some(v) if v < 1.0 => format!("{:.0} KB/s", v * 1024.0),
        Some(v) if v < 100.0 => format!("{v:.1} MB/s"),
        Some(v) => format!("{v:.0} MB/s"),
        None => "--".into(),
    }
}
impl Overlay {
    pub(super) fn paint_dial(
        &mut self,
        s: &mut Surface,
        m: &Metrics,
        t: windows::Win32::Foundation::SYSTEMTIME,
    ) -> Result<(), String> {
        if self.w != 960 || self.h != 360 || self.area != VideoArea::Normal {
            return Err("梵高横屏表盘只适用于 960 × 360 大屏".into());
        }
        let white = 0xffffff;
        let chalk = 0xfff1a2;
        let mint = 0x87edbb;
        let soft = 0xc4d9ff;
        s.face = "Comic Sans MS";
        let paper = |s: &mut Surface, value: &str, x: i32, y: i32, w: i32, h: i32, size: i32| {
            s.text(value, (x, y, w, h), size, 700, white, true);
        };
        // Transfer rates, physical memory and local time.
        for (x, v, col, up) in [(21, m.tx, chalk, true), (170, m.rx, mint, false)] {
            for dy in 0..9 {
                let w = if up { dy } else { 8 - dy };
                self.rect((x + 8 - w, 32 + dy, 2 * w + 1, 1), 0, col, 255);
            }
            s.text(&traffic(v), (x + 20, 18, 123, 34), 19, 600, white, true);
        }
        s.text("RAM", (20, 55, 62, 32), 19, 700, mint, false);
        self.rect((78, 68, 176, 5), 2, 0x768eb1, 235);
        if let Some(used) = m.ram {
            self.rect(
                (
                    78,
                    68,
                    (176.0 * used.clamp(0., 100.) / 100.).round() as i32,
                    5,
                ),
                2,
                white,
                255,
            );
        }
        s.text(&pct(m.ram), (256, 54, 72, 33), 20, 700, mint, true);
        let cap = m
            .ram_used
            .zip(m.ram_total)
            .map(|(u, total)| format!("{u:.1} / {total:.1} GB"))
            .unwrap_or_else(|| "--".into());
        s.text(&cap, (76, 81, 239, 29), 18, 600, soft, true);
        s.text("DISK", (165, 117, 162, 30), 17, 700, chalk, true);
        for (y, label, v) in [(146, "R", m.disk_read), (178, "W", m.disk_write)] {
            s.text(label, (172, y, 25, 30), 18, 700, mint, true);
            s.text(&traffic(v), (198, y, 129, 30), 18, 600, white, true);
        }
        let clock = format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond);
        let date = format!("{:04}/{:02}/{:02}", t.wYear, t.wMonth, t.wDay);
        let day = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][t.wDayOfWeek as usize];
        s.text(&clock, (153, 238, 181, 57), 35, 700, chalk, true);
        s.text(
            &format!("{date}  {day}"),
            (150, 292, 184, 39),
            18,
            600,
            white,
            true,
        );
        // All four paper tags are real readings, never part of a reference screenshot.
        paper(s, &number(m.cpu_temp, " °C"), 351, 42, 116, 40, 24);
        paper(s, &number(m.cpu_clock, " MHz"), 498, 43, 119, 38, 19);
        paper(s, "CPU", 363, 124, 70, 54, 25);
        paper(s, &pct(m.cpu), 439, 120, 160, 59, 43);
        let model = m
            .cpu_name
            .split_whitespace()
            .find(|n| n.len() >= 4 && n.starts_with(|c: char| c.is_ascii_digit()))
            .unwrap_or("PROCESSOR");
        paper(s, model, 365, 190, 240, 36, 23);
        paper(
            s,
            &format!("UP  {}h {:02}m", m.uptime / 3600, (m.uptime / 60) % 60),
            364,
            233,
            242,
            37,
            22,
        );
        paper(s, "GPU", 663, 67, 134, 42, 25);
        paper(s, &number(m.gpu, "%"), 663, 110, 134, 50, 36);
        let gpu = m
            .gpu_name
            .trim_start_matches("AMD Radeon ")
            .trim_start_matches("NVIDIA GeForce ");
        paper(
            s,
            if gpu.is_empty() { "--" } else { gpu },
            661,
            176,
            136,
            40,
            if gpu.chars().count() > 11 { 14 } else { 18 },
        );
        paper(s, &number(m.fan, " RPM"), 661, 228, 136, 41, 20);
        paper(s, &number(m.gpu_temp, " °C"), 824, 97, 119, 37, 24);
        paper(s, &number(m.gpu_clock, " MHz"), 823, 200, 120, 37, 19);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizontal_dial_is_scoped_to_its_background_and_device() {
        let mut p = Profile::default();
        assert!(!active(&p, Panel::Large, BACKGROUND));
        p.painter = true;
        assert!(active(&p, Panel::Large, BACKGROUND));
        assert!(!active(&p, Panel::Small, BACKGROUND));
        assert!(!active(&p, Panel::Large, "7bbc9df8172fc527"));
        p.rotation = 90;
        assert!(!active(&p, Panel::Large, BACKGROUND));
    }
    #[test]
    fn live_temperature_changes_only_the_cpu_tag() {
        let mut layer = Overlay::new(Panel::Large);
        layer.set_painter(true);
        let cfg = Profile::default();
        let mut m = Metrics {
            at: 1,
            cpu_temp: Some(59),
            ..Default::default()
        };
        let mut first = vec![0; 960 * 360 * 3];
        let mut second = first.clone();
        layer.apply(&cfg, &m, &mut first).unwrap();
        m.cpu_temp = Some(78);
        m.at = 2;
        layer.apply(&cfg, &m, &mut second).unwrap();
        let mut count = 0;
        for i in 335..960 * 360 {
            if i % 960 < 335 {
                continue;
            }
            if first[i * 3..i * 3 + 3] != second[i * 3..i * 3 + 3] {
                assert!((351..467).contains(&(i % 960)) && (42..82).contains(&(i / 960)));
                count += 1;
            }
        }
        assert!(count > 35);
    }
    #[test]
    fn missing_and_zero_readings_are_distinct() {
        assert_eq!(number(None, " °C"), "--");
        assert_eq!(number(Some(0), " RPM"), "0 RPM");
        assert_eq!(traffic(Some(0.0)), "0 KB/s");
    }
    #[test]
    fn normal_floats_restore_when_dial_ends() {
        let m = Metrics::default();
        let p = Profile::default();
        let mut o = Overlay::new(Panel::Large);
        let mut frame = vec![0; 960 * 360 * 3];
        o.set_painter(true);
        o.apply(&p, &m, &mut frame).unwrap();
        o.set_painter(false);
        o.set_area(VideoArea::Sides(200));
        frame.fill(0);
        o.apply(&p, &m, &mut frame).unwrap();
        assert!(frame
            .chunks_exact(960 * 3)
            .all(|line| line[600..2280].iter().all(|&v| v == 0)));
    }
}
