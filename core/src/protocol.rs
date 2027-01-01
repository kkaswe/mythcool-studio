//! Protocol facts transcribed independently into bounded, pure serializers.
//! These functions perform no I/O. A valid packet is not permission to send it.

pub fn feature_report(payload: &[u8]) -> Result<[u8; 9], String> {
    if payload.len() > 8 {
        return Err("HID command exceeds eight payload bytes".into());
    }
    let mut report = [0; 9];
    report[1..1 + payload.len()].copy_from_slice(payload);
    Ok(report)
}

pub fn register_read(address: u16) -> [u8; 9] {
    let mut report = [0; 9];
    report[1] = 0xb5;
    report[2..4].copy_from_slice(&address.to_be_bytes());
    report
}

pub fn register_reply(reply: &[u8], address: u16, count: usize) -> Result<Vec<u8>, String> {
    if reply.len() != 9
        || count == 0
        || count > 4
        || reply[0] != 0
        || reply[1] != 0xb5
        || reply[2..4] != address.to_be_bytes()
    {
        return Err("Invalid/short/stale register response".into());
    }
    Ok(reply[4..4 + count].to_vec())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chip {
    Ms912c,
    Ms912a,
    Ms9132,
}
pub fn identify_chip(at_f000: &[u8], at_ff00: &[u8]) -> Result<Chip, String> {
    if at_f000.len() != 3 || at_ff00.len() != 3 {
        return Err("Incomplete chip fingerprint".into());
    }
    match (at_f000, at_ff00) {
        (_, [_, 0x13, 0x0a]) => Ok(Chip::Ms9132),
        ([0xb7, 0x16, 0x0a], _) => Ok(Chip::Ms912c),
        ([0xa7, 0x16, 0x0a], _) => Ok(Chip::Ms912a),
        _ => Err("Unknown chip fingerprint; no default register map".into()),
    }
}

// Explicitly modeled cases only; unknown ports must never select a fallback GPIO.
pub fn screen_gate(chip: Chip, port: u8) -> Result<(u16, u8, bool), String> {
    match (chip, port) {
        (Chip::Ms912c, 6) => Ok((0xf005, 0x10, false)),
        (Chip::Ms912c, 5) => Ok((0xf507, 0x02, true)),
        (Chip::Ms9132, 5) => Ok((0xfb07, 0x02, true)),
        _ => Err("No reviewed gate mapping for this chip/port".into()),
    }
}
pub fn gate_value(previous: u8, mask: u8, inverted: bool, enabled: bool) -> u8 {
    if enabled != inverted {
        previous | mask
    } else {
        previous & !mask
    }
}

pub fn bgr_frame(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut result = Vec::new();
    bgr_frame_into(width, height, pixels, &mut result)?;
    Ok(result)
}

/// A packet belongs to one screen session and may be reused after the synchronous write.
pub(crate) fn bgr_frame_into(
    width: u32,
    height: u32,
    pixels: &[u8],
    result: &mut Vec<u8>,
) -> Result<(), String> {
    if width == 0 || height == 0 || width > 4095 || height > 4095 {
        return Err("Invalid 12-bit frame dimensions".into());
    }
    let length = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(3))
        .ok_or("Frame overflow")?;
    if length > 16 * 1024 * 1024 || pixels.len() != length {
        return Err("Frame length mismatch or allocation limit".into());
    }
    result.clear();
    result.reserve(length + 16);
    result.extend_from_slice(&[
        0xff,
        0,
        0,
        0,
        0,
        (width >> 4) as u8,
        (((width & 15) << 4) | (height >> 8)) as u8,
        height as u8,
    ]);
    result.extend(pixels.iter().map(|&b| if b == 255 { 254 } else { b }));
    result.extend_from_slice(&[0xff, 0xc0, 0, 0, 0, 0, 0, 0]);
    Ok(())
}

pub fn edid_preferred_size(edid: &[u8]) -> Result<(u32, u32), String> {
    if edid.len() != 128
        || edid[..8] != [0, 255, 255, 255, 255, 255, 255, 0]
        || edid.iter().fold(0u8, |sum, &b| sum.wrapping_add(b)) != 0
    {
        return Err("EDID header, length or checksum invalid".into());
    }
    let d = &edid[54..72];
    if u16::from_le_bytes([d[0], d[1]]) == 0 {
        return Err("EDID has no preferred detailed timing".into());
    }
    let w = u32::from(d[2]) + (u32::from(d[4] & 0xf0) << 4);
    let h = u32::from(d[5]) + (u32::from(d[7] & 0xf0) << 4);
    if w == 0 || h == 0 {
        return Err("Empty EDID active size".into());
    }
    Ok((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_id_and_payload_boundaries() {
        assert_eq!(
            feature_report(&[0xa6, 7, 0]).unwrap(),
            [0, 0xa6, 7, 0, 0, 0, 0, 0, 0]
        );
        assert!(feature_report(&[0; 9]).is_err());
    }
    #[test]
    fn short_and_stale_reply_rejected() {
        assert!(register_reply(&[0; 8], 0xf000, 3).is_err());
        let mut reply = register_read(0xf000);
        reply[4..7].copy_from_slice(&[0xb7, 0x16, 0x0a]);
        assert_eq!(
            register_reply(&reply, 0xf000, 3).unwrap(),
            [0xb7, 0x16, 0x0a]
        );
        assert!(register_reply(&reply, 0xff00, 3).is_err());
        assert!(register_reply(&reply, 0xf000, 5).is_err());
    }
    #[test]
    fn unknown_chip_and_port_rejected() {
        assert!(identify_chip(&[0; 3], &[0; 3]).is_err());
        assert!(screen_gate(Chip::Ms912c, 99).is_err());
    }
    #[test]
    fn gate_preserves_unrelated_bits() {
        for old in 0..=255u8 {
            for on in [false, true] {
                let new = gate_value(old, 0x10, false, on);
                assert_eq!(new & !0x10, old & !0x10);
                assert_eq!(new & 0x10 != 0, on);
            }
        }
    }
    #[test]
    fn reuse_both_packet_sizes_without_stale_pixels_or_header_changes() {
        let mut packet = Vec::new();
        for (w, h) in [(360u32, 960u32), (320, 240)] {
            let mut src = vec![0; (w * h * 3) as usize];
            for i in 0..src.len() {
                src[i] = (i % 256) as u8;
            }
            bgr_frame_into(w, h, &src, &mut packet).unwrap();
            assert_eq!(packet.len(), src.len() + 16);
            assert_eq!(
                &packet[..8],
                &[
                    255,
                    0,
                    0,
                    0,
                    0,
                    (w >> 4) as u8,
                    (((w & 15) << 4) | (h >> 8)) as u8,
                    h as u8
                ]
            );
            assert_eq!(&packet[packet.len() - 8..], &[255, 192, 0, 0, 0, 0, 0, 0]);
            assert!(src.iter().zip(&packet[8..]).all(|(&a, &b)| b == a.min(254)));
            let ptr = packet.as_ptr();
            src.fill(17);
            bgr_frame_into(w, h, &src, &mut packet).unwrap();
            assert_eq!(packet.as_ptr(), ptr);
            assert!(packet[8..8 + src.len()].iter().all(|&b| b == 17));
            assert!(bgr_frame_into(w, h, &src[1..], &mut packet).is_err());
            assert_eq!(packet.len(), src.len() + 16);
        }
    }
    #[test]
    fn frame_pack_and_escape() {
        let f = bgr_frame(2, 1, &[0, 255, 1, 2, 3, 4]).unwrap();
        assert_eq!(&f[..8], &[255, 0, 0, 0, 0, 0, 32, 1]);
        assert_eq!(&f[8..14], &[0, 254, 1, 2, 3, 4]);
        assert_eq!(f.len(), 22);
    }
    #[test]
    fn frame_invalid_dimensions_and_size() {
        assert!(bgr_frame(0, 1, &[]).is_err());
        assert!(bgr_frame(4096, 1, &[]).is_err());
        assert!(bgr_frame(2, 2, &[0; 3]).is_err());
    }
    #[test]
    fn edid_size_requires_integrity() {
        let mut e = [0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        e[54] = 1;
        e[56] = 104;
        e[58] = 0x10;
        e[59] = 192;
        e[61] = 0x30;
        e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |s, &b| s.wrapping_add(b)));
        assert_eq!(edid_preferred_size(&e).unwrap(), (360, 960));
        e[40] ^= 1;
        assert!(edid_preferred_size(&e).is_err());
        assert!(edid_preferred_size(&e[..127]).is_err());
    }
}
