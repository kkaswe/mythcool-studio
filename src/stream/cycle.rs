//! Per-playback cache for short verified loops. Never stores composed metrics, user imports or USB data.
use super::{render, Catalog, Panel, Profile};
use std::mem::size_of;

const LIMIT: usize = 16 * 1024 * 1024;
const BLOCK: usize = 32;
const MAX_FRAMES: usize = 120;

/// The pinned artwork consists of immutable stills and two- or four-second animation tracks.
/// Screen cuts have independently validated hashes. Refuse fractional frame boundaries.
pub(super) fn period(library: &Catalog, p: Panel, c: &Profile, first: usize) -> Option<usize> {
    let id = c.playlist.get(first)?;
    if c.playlist.len() != 1 && !c.loop_one {
        return None;
    }
    if render::painter::active(c, p, id) {
        return Some(4 * c.fps as usize);
    }
    if !c.screen_video() {
        return None;
    }
    let cut = library.cut(p, id)?;
    let duration = cut.duration?;
    if !(0.0..=6.0).contains(&duration) || (duration * cut.fps).fract().abs() > 1e-7 {
        return None;
    }
    let count = duration * c.fps as f64;
    if count.fract().abs() > 1e-7 || !(2.0..=MAX_FRAMES as f64).contains(&count) {
        return None;
    }
    let (w, h) = p.size();
    let count = count as usize;
    (w * h * 3 * count <= LIMIT * 2).then_some(count)
}

#[derive(Default)]
struct Delta {
    // Consecutive changed blocks share a single range. Packed BGR bytes follow range order.
    spans: Box<[(u32, u32)]>,
    data: Box<[u8]>,
}
impl Delta {
    fn from_frame(base: &[u8], frame: &[u8]) -> Self {
        let mut spans: Vec<(u32, u32)> = Vec::new();
        let mut total = 0;
        for (index, (a, b)) in base.chunks(BLOCK).zip(frame.chunks(BLOCK)).enumerate() {
            if a == b {
                continue;
            }
            total += b.len();
            let start = (index * BLOCK) as u32;
            if let Some((pos, len)) = spans.last_mut() {
                if *pos + *len == start {
                    *len += b.len() as u32;
                    continue;
                }
            }
            spans.push((start, b.len() as u32));
        }
        if total + spans.len() * 8 >= frame.len() {
            return Self {
                spans: Box::new([]),
                data: frame.into(),
            };
        }
        let mut data = Vec::with_capacity(total);
        for &(pos, len) in &spans {
            data.extend_from_slice(&frame[pos as usize..(pos + len) as usize]);
        }
        Self {
            spans: spans.into_boxed_slice(),
            data: data.into_boxed_slice(),
        }
    }
    fn decode(&self, base: &[u8], out: &mut Vec<u8>) {
        out.clear();
        if self.data.len() == base.len() {
            out.extend_from_slice(&self.data);
            return;
        }
        out.extend_from_slice(base);
        let mut src = 0;
        for &(pos, len) in &self.spans {
            let len = len as usize;
            let pos = pos as usize;
            out[pos..pos + len].copy_from_slice(&self.data[src..src + len]);
            src += len;
        }
    }
    fn bytes(&self) -> usize {
        self.data.len() + std::mem::size_of_val(&self.spans[..])
    }
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Observation {
    Learning,
    Reject,
    Confirmed,
}
pub(super) struct Cycle {
    period: usize,
    bytes: usize,
    base: Box<[u8]>,
    entries: Vec<Delta>,
    scratch: Vec<u8>,
    index: usize,
    ready: bool,
}
impl Cycle {
    pub(super) fn new(period: usize) -> Option<Self> {
        if !(2..=MAX_FRAMES).contains(&period) {
            return None;
        }
        Some(Self {
            period,
            bytes: size_of::<Self>() + period * size_of::<Delta>(),
            base: Box::new([]),
            entries: Vec::with_capacity(period),
            scratch: Vec::new(),
            index: 0,
            ready: false,
        })
    }
    pub(super) fn observe(&mut self, frame: &[u8]) -> Observation {
        if self.ready
            || frame.is_empty()
            || frame.len() > LIMIT
            || (!self.base.is_empty() && frame.len() != self.base.len())
        {
            return Observation::Reject;
        }
        if self.entries.len() < self.period {
            let entry = if self.entries.is_empty() {
                self.base = frame.into();
                self.bytes += frame.len();
                Delta::default()
            } else {
                Delta::from_frame(&self.base, frame)
            };
            self.bytes += entry.bytes();
            if self.bytes > LIMIT {
                return Observation::Reject;
            }
            self.entries.push(entry);
            return Observation::Learning;
        }
        self.entries[self.index].decode(&self.base, &mut self.scratch);
        if self.scratch != frame {
            return Observation::Reject;
        }
        self.index += 1;
        if self.index < self.period {
            return Observation::Learning;
        }
        self.scratch = Vec::new();
        self.index = 0;
        self.ready = true;
        Observation::Confirmed
    }
    pub(super) fn stats(&self) -> (usize, usize) {
        (self.period, self.bytes)
    }
    pub(super) fn next_into(&mut self, out: &mut Vec<u8>) {
        debug_assert!(self.ready);
        self.entries[self.index].decode(&self.base, out);
        self.index = (self.index + 1) % self.period;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_sparse_adjacent_dense_and_tail_changes_without_caching_overlays() {
        let base = vec![3u8; 517];
        let mut diff = base.clone();
        diff[0] = 9;
        diff[47] = 11;
        diff[98] = 4;
        diff[516] = 100;
        let input = [base.clone(), base, diff, vec![8u8; 517]];
        let mut sample = Cycle::new(input.len()).unwrap();
        for (index, data) in input.iter().cycle().take(8).enumerate() {
            assert_eq!(
                sample.observe(data),
                if index == 7 {
                    Observation::Confirmed
                } else {
                    Observation::Learning
                }
            );
        }
        let mut out = vec![0; 9];
        for data in input.iter().cycle().take(20) {
            sample.next_into(&mut out);
            assert_eq!(&out, data);
            out.fill(255);
        }
        assert!(sample.bytes <= LIMIT);
    }
    #[test]
    fn a_single_late_pixel_difference_prevents_handoff() {
        let mut sample = Cycle::new(3).unwrap();
        for i in [1, 2, 3, 1, 2] {
            assert_eq!(sample.observe(&[i; 32]), Observation::Learning)
        }
        let mut changed = [3u8; 32];
        changed[31] = 2;
        assert_eq!(sample.observe(&changed), Observation::Reject);
        assert!(!sample.ready);
    }
    #[test]
    fn reject_invalid_period_size_and_excess_memory() {
        assert!(Cycle::new(1).is_none() && Cycle::new(MAX_FRAMES + 1).is_none());
        let mut sample = Cycle::new(2).unwrap();
        assert_eq!(sample.observe(&[2; 13]), Observation::Learning);
        assert_eq!(sample.observe(&[2; 12]), Observation::Reject);
        let mut sample = Cycle::new(19).unwrap();
        for i in 0..16 {
            assert_eq!(
                sample.observe(&vec![i; 1024 * 1024]),
                if i == 15 {
                    Observation::Reject
                } else {
                    Observation::Learning
                }
            );
        }
    }
}
