use crate::protocol::{
    gate_value, identify_chip, register_read, register_reply, screen_gate, Chip,
};
use crate::{DeviceCandidate, ProbeError, ScreenSpec};
use hidapi::HidApi;

pub fn connected_ids() -> Result<Vec<String>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    Ok(api
        .device_list()
        .filter(|d| {
            d.vendor_id() == 0x345f && d.product_id() == 0x9132 && d.interface_number() == 0
        })
        .map(|d| d.path().to_string_lossy().to_ascii_lowercase())
        .collect())
}

pub struct PowerSession {
    device: hidapi::HidDevice,
    id: String,
    address: u16,
    mask: u8,
    inverted: bool,
}
impl PowerSession {
    pub fn open(id: &str) -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == 0x345f
                    && d.product_id() == 0x9132
                    && d.interface_number() == 0
                    && d.path().to_string_lossy().eq_ignore_ascii_case(id)
            })
            .ok_or("绑定的屏幕已断开；不会改用其他屏幕")?;
        let device = info
            .open_device(&api)
            .map_err(|e| format!("无法独占打开控制接口：{e}"))?;
        let mut session = Self {
            device,
            id: id.to_owned(),
            address: 0,
            mask: 0,
            inverted: false,
        };
        let a = session.read(0xf000, 3)?;
        let b = session.read(0xff00, 3)?;
        let chip = identify_chip(&a, &b)?;
        let port = session.read(0x31, 1)?[0];
        // The enabled backend is deliberately narrower than the reference table:
        // only the chip/port actually identified on this machine is commissioned.
        if chip != Chip::Ms912c || port != 6 {
            return Err("芯片/端口尚未通过本后端核验，拒绝修改背光".into());
        }
        (session.address, session.mask, session.inverted) = screen_gate(chip, port)?;
        Ok(session)
    }
    fn read(&mut self, address: u16, count: usize) -> Result<Vec<u8>, String> {
        let _lease = crate::native::ControlLease::acquire(&self.id)?;
        self.read_unlocked(address, count)
    }
    fn read_unlocked(&mut self, address: u16, count: usize) -> Result<Vec<u8>, String> {
        let mut last = String::new();
        // The official monitor may have selected a different address between
        // reports. Discard stale replies and repeat the complete B5 transaction.
        for attempt in 0..8 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            match self.read_once(address, count) {
                Ok(data) => return Ok(data),
                Err(e) => last = e,
            }
        }
        Err(format!("寄存器 {address:04X} 重试后无有效响应：{last}"))
    }
    fn read_once(&mut self, address: u16, count: usize) -> Result<Vec<u8>, String> {
        self.device
            .send_feature_report(&register_read(address))
            .map_err(|e| e.to_string())?;
        let mut reply = [0u8; 9];
        let n = self
            .device
            .get_feature_report(&mut reply)
            .map_err(|e| e.to_string())?;
        register_reply(&reply[..n], address, count)
    }
    pub fn enabled(&mut self) -> Result<bool, String> {
        let value = self.read(self.address, 1)?[0];
        Ok((value & self.mask != 0) != self.inverted)
    }
    pub fn diagnostics(&mut self) -> Result<std::collections::BTreeMap<String, String>, String> {
        let mut registers = std::collections::BTreeMap::new();
        for (address, count) in [
            (0xf000, 3),
            (0xff00, 3),
            (0x0031, 1),
            (0xf005, 1),
            (0xc454, 1),
            (0xc555, 1),
        ] {
            let bytes = self.read(address, count)?;
            registers.insert(
                format!("{address:04X}"),
                bytes
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        Ok(registers)
    }
    pub fn read_edid(&mut self) -> Result<Vec<u8>, String> {
        // MS912x publishes the base EDID at XDATA C000 (rhgndf/ms912x).
        // Reading it does not apply its timing or initialize the panel.
        let mut bytes = Vec::with_capacity(128);
        for offset in (0..128).step_by(4) {
            bytes.extend(self.read(0xc000 + offset, 4)?);
        }
        Ok(bytes)
    }
    fn set_enabled(&mut self, on: bool) -> Result<(), String> {
        let _lease = crate::native::ControlLease::acquire(&self.id)?;
        let before = self.read_unlocked(self.address, 1)?[0];
        let after = gate_value(before, self.mask, self.inverted, on);
        if before != after {
            let [hi, lo] = self.address.to_be_bytes();
            let report = crate::protocol::feature_report(&[0xb6, hi, lo, after])?;
            self.device
                .send_feature_report(&report)
                .map_err(|e| e.to_string())?;
        }
        let actual = self.read_unlocked(self.address, 1)?[0];
        if actual != after {
            return Err("背光寄存器读回不一致；状态未知".into());
        }
        Ok(())
    }
    pub fn set_panel_power(&mut self, expected: crate::ScreenKind, on: bool) -> Result<(), String> {
        // Revalidate the physical device through this same handle before a write.
        if self.panel()?.kind != expected {
            return Err("设备型号已改变，取消操作".into());
        }
        let plan = power_sequence(expected, on)?;
        let mut last = String::new();
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            let result = plan.iter().try_for_each(|step| match *step {
                PowerOp::Gate(v) => self.set_enabled(v),
                PowerOp::Command(bytes, ack, delay) => self.command(&bytes, Some(ack), delay),
                PowerOp::Verify(v) => self.enabled().and_then(|x| {
                    if x == v {
                        Ok(())
                    } else {
                        Err("屏闸读回不一致".to_string())
                    }
                }),
            });
            match result {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(format!("三次切换后未确认：{last}"))
    }
    fn command(
        &mut self,
        payload: &[u8],
        completion: Option<u16>,
        settle: u64,
    ) -> Result<(), String> {
        let _lease = crate::native::ControlLease::acquire(&self.id)?;
        let report = crate::protocol::feature_report(payload)?;
        self.device
            .send_feature_report(&report)
            .map_err(|e| e.to_string())?;
        if let Some(address) = completion {
            std::thread::sleep(std::time::Duration::from_millis(settle));
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
            while std::time::Instant::now() < deadline {
                if self.read_unlocked(address, 1)?[0] == 0 {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            return Err(format!("屏幕命令完成超时 {address:04X}"));
        }
        Ok(())
    }
    pub fn panel(&mut self) -> Result<crate::ScreenSpec, String> {
        let edid = self.read_edid()?;
        panel_from_edid(&edid)
    }
    pub fn fingerprint(&mut self) -> Result<String, String> {
        Ok(self
            .read_edid()?
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect())
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum PowerOp {
    Gate(bool),
    Command([u8; 3], u16, u64),
    Verify(bool),
}
fn power_sequence(kind: crate::ScreenKind, on: bool) -> Result<Vec<PowerOp>, String> {
    use crate::ScreenKind::*;
    use PowerOp::*;
    if !matches!(kind, Ms320x240 | Ms360x960) {
        return Err("面板未核验".to_string());
    }
    let mut v = Vec::with_capacity(4);
    if !on {
        v.push(Gate(false));
    }
    v.push(Command([0xa6, 7, on as u8], 0xc454, 100));
    if on {
        v.push(Gate(true));
    }
    // MCVKA08 can remain visible with F005 cleared. Explicit video gating is
    // required even when the panel already reports the requested power state.
    if kind == Ms320x240 {
        v.push(Command([0xa6, 5, on as u8], 0xc555, 20));
    }
    v.push(Verify(on));
    Ok(v)
}
pub fn panel_from_edid(edid: &[u8]) -> Result<crate::ScreenSpec, String> {
    let size = crate::protocol::edid_preferred_size(&edid)?;
    let name = edid[54..126]
        .chunks_exact(18)
        .find(|d| d[..5] == [0, 0, 0, 0xfc, 0])
        .map(|d| String::from_utf8_lossy(&d[5..18]).trim().to_owned())
        .ok_or("EDID 无面板物料码")?;
    match (name.as_str(), size) {
        ("MCVKC03", (360, 960)) => Ok(crate::ScreenSpec::MS_360),
        ("MCVKA08", (320, 240)) => Ok(crate::ScreenSpec::MS_320),
        _ => Err(format!(
            "面板 {name} {}×{} 尚未核实厂商时序；拒绝初始化",
            size.0, size.1
        )),
    }
}

pub struct MsDevice {
    power: PowerSession,
    bulk: Option<crate::bulk::BulkChannel>,
    spec: crate::ScreenSpec,
    armed: bool,
    first: bool,
    fid: u8,
    packet: Vec<u8>,
}
impl MsDevice {
    pub fn open(candidate: &DeviceCandidate) -> Result<Self, String> {
        let mut power = PowerSession::open(&candidate.id)?;
        let edid = power.read_edid()?;
        let spec = panel_from_edid(&edid)?;
        if spec.kind != candidate.spec.kind
            || edid.iter().map(|b| format!("{b:02x}")).collect::<String>() != candidate.fingerprint
        {
            return Err("设备在打开前发生变化，请重新检测".into());
        }
        let bulk = crate::bulk::BulkChannel::open(&candidate.id)?;
        Ok(Self {
            power,
            bulk: Some(bulk),
            spec,
            armed: false,
            first: true,
            fid: 1,
            packet: Vec::new(),
        })
    }
}
impl crate::ScreenDevice for MsDevice {
    fn spec(&self) -> &crate::ScreenSpec {
        &self.spec
    }
    fn is_timing_verified(&self) -> bool {
        true
    }
    fn arm(&mut self) -> Result<(), String> {
        if self.bulk.is_none() {
            return Err("设备会话已关闭".into());
        }
        let vic = match self.spec.kind {
            crate::ScreenKind::Ms360x960 => 0xa0,
            crate::ScreenKind::Ms320x240 => 0x94,
            _ => return Err("未知厂商时序".into()),
        };
        self.power.command(&[0xa6, 3, 3], Some(0xc558), 10)?;
        // Initialization marker documented by the vendor SDK research.
        self.power.command(&[0xb6, 0xde, 0xee, 1], None, 0)?;
        self.power.command(&[0xa6, 7, 1], Some(0xc454), 100)?;
        self.power.command(&[0xa6, 5, 0], Some(0xc555), 10)?;
        self.power.set_enabled(false)?;
        let w = self.spec.stream_w as u16;
        let h = self.spec.stream_h as u16;
        self.power.command(
            &[
                0xa6,
                1,
                (w >> 8) as u8,
                w as u8,
                (h >> 8) as u8,
                h as u8,
                0x11,
                0,
            ],
            Some(0xc555),
            10,
        )?;
        self.power.command(
            &[
                0xa6,
                2,
                vic,
                0,
                (w >> 8) as u8,
                w as u8,
                (h >> 8) as u8,
                h as u8,
            ],
            Some(0xc557),
            20,
        )?;
        self.power.command(&[0xa6, 4, 1], Some(0xc555), 10)?;
        self.armed = true;
        self.first = true;
        Ok(())
    }
    fn push_frame(&mut self, frame: &[u8]) -> Result<(), String> {
        if !self.armed {
            return Err("屏幕尚未初始化".into());
        }
        crate::protocol::bgr_frame_into(
            self.spec.stream_w,
            self.spec.stream_h,
            frame,
            &mut self.packet,
        )?;
        self.bulk
            .as_mut()
            .ok_or("bulk 会话已关闭")?
            .send(&self.packet)?;
        self.power
            .command(&[0xa6, 0, self.fid, 100, 0, 0, 0, 0], None, 0)?;
        if self.first {
            self.power.set_enabled(true)?;
            self.power.command(&[0xa6, 5, 1], Some(0xc555), 10)?;
            self.first = false;
        }
        self.fid ^= 1;
        Ok(())
    }
    fn abort_arm(&mut self) {
        let _ = self.power.set_enabled(false);
        let _ = self.power.command(&[0xa6, 5, 0], Some(0xc555), 10);
        self.armed = false;
    }
    fn close(&mut self) {
        self.bulk.take();
        self.armed = false;
    }
}

pub fn enumerate_hid() -> Result<Vec<DeviceCandidate>, ProbeError> {
    let api = HidApi::new().map_err(|e| ProbeError::Io(e.to_string()))?;
    let mut result = Vec::new();
    for dev in api.device_list() {
        // A401 is a touchscreen. Never claim it as a display or send feature reports to it.
        if dev.vendor_id() != 0x345f || dev.product_id() != 0x9132 || dev.interface_number() != 0 {
            continue;
        }
        let path = dev.path().to_string_lossy().into_owned();
        let mut candidate = DeviceCandidate {
            id: path.to_ascii_lowercase(),
            path,
            vid: dev.vendor_id(),
            pid: dev.product_id(),
            interface: dev.interface_number(),
            serial: dev.serial_number().map(str::to_owned),
            product: dev.product_string().map(str::to_owned),
            manufacturer: dev.manufacturer_string().map(str::to_owned),
            spec: ScreenSpec::MS_UNKNOWN,
            stream_supported: false,
            power_supported: false,
            reason: "已识别 MS HID 接口，但尚未建立面板时序与对应 bulk 通道的核验记录；拒绝写入"
                .into(),
            fingerprint: String::new(),
        };
        match PowerSession::open(&candidate.id) {
            Ok(mut session) => {
                let identity = session
                    .read_edid()
                    .and_then(|edid| panel_from_edid(&edid).map(|spec| (edid, spec)));
                match identity {
                    Ok((edid, spec)) => {
                        candidate.spec = spec;
                        candidate.fingerprint = edid.iter().map(|b| format!("{b:02x}")).collect();
                        candidate.stream_supported = true;
                        candidate.power_supported = true;
                        candidate.reason =
                            "芯片、端口与 EDID 面板型号已匹配，播放时将核对传输接口".into();
                    }
                    Err(e) => candidate.reason = e,
                }
            }
            Err(e) => candidate.reason = e,
        }
        result.push(candidate);
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    result.dedup_by(|a, b| a.id == b.id);
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::{panel_from_edid, power_sequence, PowerOp::*};
    use crate::ScreenKind::*;
    #[test]
    fn small_video_gate_is_required_even_after_panel_power() {
        assert_eq!(
            power_sequence(Ms320x240, false).unwrap(),
            vec![
                Gate(false),
                Command([0xa6, 7, 0], 0xc454, 100),
                Command([0xa6, 5, 0], 0xc555, 20),
                Verify(false)
            ]
        );
        assert_eq!(
            power_sequence(Ms320x240, true).unwrap(),
            vec![
                Command([0xa6, 7, 1], 0xc454, 100),
                Gate(true),
                Command([0xa6, 5, 1], 0xc555, 20),
                Verify(true)
            ]
        );
    }
    #[test]
    fn large_panel_has_no_extra_video_gate() {
        assert_eq!(
            power_sequence(Ms360x960, false).unwrap(),
            vec![
                Gate(false),
                Command([0xa6, 7, 0], 0xc454, 100),
                Verify(false)
            ]
        );
        assert_eq!(
            power_sequence(Ms360x960, true).unwrap(),
            vec![Command([0xa6, 7, 1], 0xc454, 100), Gate(true), Verify(true)]
        );
        assert!(power_sequence(MsUnknown, true).is_err());
        assert!(power_sequence(Vk640x480, false).is_err());
    }
    #[test]
    fn panel_must_match_name_and_timing() {
        let mut e = [0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        e[54] = 1;
        e[56] = 64;
        e[58] = 16;
        e[59] = 240;
        e[75] = 0xfc;
        e[77..90].copy_from_slice(b"MCVKA08\n     ");
        e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |s, &b| s.wrapping_add(b)));
        assert_eq!(panel_from_edid(&e).unwrap().kind, Ms320x240);
        e[77..84].copy_from_slice(b"MCVKC03");
        e[127] = 0u8.wrapping_sub(e[..127].iter().fold(0u8, |s, &b| s.wrapping_add(b)));
        assert!(panel_from_edid(&e).is_err());
    }
}
