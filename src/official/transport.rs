//! Read one bounded, independently compressed block of the public distribution.
//! Both offsets and hashes are from verified, signed releases. Nothing fetched
//! here is executed, written as an installer, or accepted from a caller URL.
use super::Session;
use crate::media;
use lzma_rust2::Lzma2Reader;
use std::{
    ffi::c_void,
    io::Read,
    ptr,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

pub(super) struct Source {
    host: &'static str,
    path: &'static str,
    pub version: &'static str,
    total: usize,
    offset: usize,
    pub packed: usize,
    packed_hash: &'static str,
    unpacked: usize,
    pub hash: &'static str,
}

// The two releases have identical media entries. Do not accept an arbitrary
// response if Latest changes. The dated download is an independent second pin.
pub(super) const SOURCES: [Source; 2] = [
    Source {
        host: "dl-mtc.valkyrie.com.cn",
        path: "/MythCool_Latest.exe",
        version: "1.1.37.1109",
        total: 121_109_000,
        offset: 3_849_632,
        packed: 21_069_770,
        packed_hash: "faf2298a93b2701871e8f9b78ec8d97754bf8cea0a48a872c03b8b331f72833a",
        unpacked: 34_234_671,
        hash: "611bb5f0c8856e4c959200202a35512701d3e11c66f6cdad2378bbd8ec29f3bb",
    },
    Source {
        host: "dl.valkyrie.com.cn",
        path: "/drive/Setup_1.1.23.421.exe",
        version: "1.1.23.421",
        total: 120_846_856,
        offset: 3_848_963,
        packed: 21_064_774,
        packed_hash: "483f65dea0c461aef42c3f100788cc1a974bca3471b9253f8133ad3b39f95a45",
        unpacked: 34_195_595,
        hash: "88578edca8effe27166501eec37553e65bd1891d7a420651b85fd1a470d451d0",
    },
];

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Self, String> {
        if h.is_null() {
            Err(net_error(windows::core::Error::from_win32()))
        } else {
            Ok(Self(h))
        }
    }
    fn header(&self, name: u32) -> Result<String, String> {
        let mut buf = [0u16; 128];
        let mut len = std::mem::size_of_val(&buf) as u32;
        // WinHTTP reports a count of bytes, excluding the terminating NUL.
        unsafe {
            WinHttpQueryHeaders(
                self.0,
                name,
                PCWSTR::null(),
                Some(buf.as_mut_ptr().cast()),
                &mut len,
                ptr::null_mut(),
            )
        }
        .map_err(net_error)?;
        let s = buf.get(..len as usize / 2).ok_or("官方响应头过长")?;
        String::from_utf16(s).map_err(|_| "官方响应头不是有效文本".into())
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn net_error(err: windows::core::Error) -> String {
    format!(
        "连接官方素材源失败（{:08X}），请检查网络后重试。",
        err.code().0
    )
}

impl Source {
    fn span(&self) -> String {
        format!("{}-{}", self.offset, self.offset + self.packed - 1)
    }
    fn validate(&self, status: &str, range: &str, length: &str) -> Result<(), String> {
        if status != "206"
            || range != format!("bytes {}/{}", self.span(), self.total)
            || length.parse::<usize>().ok() != Some(self.packed)
        {
            return Err("官方资源版本或分段响应已变化，未读取整包。".into());
        }
        Ok(())
    }

    fn transfer(&self, session: &Session, label: &str) -> Result<Vec<u8>, String> {
        let begin = Instant::now();
        session.report(label, 0, self.packed);
        // Synchronous WinHTTP lives entirely on a worker thread. The RAII
        // handles are closed from leaf to root, including on cancellation.
        let client;
        let connection;
        let request;
        unsafe {
            client = Handle::new(WinHttpOpen(
                w!("MythCool-Studio/1.3"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(client.0, 7000, 9000, 10000, 14000).map_err(net_error)?;
            connection = Handle::new(WinHttpConnect(client.0, &HSTRING::from(self.host), 443, 0))?;
            request = Handle::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &HSTRING::from(self.path),
                PCWSTR::null(),
                PCWSTR::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let disabled = WINHTTP_DISABLE_AUTHENTICATION
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disabled.to_ne_bytes()),
            )
            .map_err(net_error)?;
            let headers: Vec<u16> = format!(
                "Range: bytes={}\r\nAccept-Encoding: identity\r\n",
                self.span()
            )
            .encode_utf16()
            .collect();
            session.check()?;
            WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(net_error)?;
            WinHttpReceiveResponse(request.0, ptr::null_mut()).map_err(net_error)?;
        }
        session.check()?;
        let status = request.header(WINHTTP_QUERY_STATUS_CODE)?;
        if status != "206" {
            return Err(format!(
                "官方未提供分段内容（HTTP {status}），没有下载完整安装包。"
            ));
        }
        self.validate(
            &status,
            &request.header(WINHTTP_QUERY_CONTENT_RANGE)?,
            &request.header(WINHTTP_QUERY_CONTENT_LENGTH)?,
        )?;
        let mut data = vec![0u8; self.packed];
        let mut used = 0;
        while used < data.len() {
            session.check()?;
            if begin.elapsed() > Duration::from_secs(155) {
                return Err("下载官方素材超时".into());
            }
            let mut read = 0;
            let next = &mut data[used..];
            let n = next.len().min(128 * 1024) as u32;
            unsafe { WinHttpReadData(request.0, next.as_mut_ptr().cast(), n, &mut read) }
                .map_err(net_error)?;
            if read == 0 || read > n {
                return Err("官方素材下载不完整，请重试。".into());
            }
            used += read as usize;
            session.report(label, used, data.len());
        }
        Ok(data)
    }
    pub(super) fn unpack(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        if data.len() != self.packed || media::sha(data) != self.packed_hash {
            return Err("官方素材的 SHA-256 不匹配，未导入。".into());
        }
        // The entire output is shorter than the declared 64 MiB dictionary,
        // so a history window as long as this stream suffices.
        let mut plain = Vec::with_capacity(self.unpacked + 1);
        Lzma2Reader::new(data, self.unpacked as u32, None)
            .take(self.unpacked as u64 + 1)
            .read_to_end(&mut plain)
            .map_err(|_| "无法读取官方资源块")?;
        if plain.len() != self.unpacked || media::sha(&plain) != self.hash {
            return Err("官方资源解包校验不通过。".into());
        }
        Ok(plain)
    }
}
pub(super) fn fetch(session: &Session) -> Result<(&'static Source, Vec<u8>), String> {
    let mut errors = Vec::new();
    for (i, source) in SOURCES.iter().enumerate() {
        session.check()?;
        let label = if i == 0 {
            "正在读取官方素材"
        } else {
            "正在读取官方备用版本"
        };
        match source.transfer(session, label).and_then(|data| {
            session.check()?;
            session.report("正在验证并解压素材", 0, 0);
            source.unpack(&data)
        }) {
            Ok(bytes) => return Ok((source, bytes)),
            Err(e) => errors.push(e),
        }
    }
    session.check()?;
    errors.dedup();
    Err(errors.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_span_only() {
        let s = &SOURCES[0];
        let exact = "bytes 3849632-24919401/121109000";
        assert!(s.validate("206", exact, "21069770").is_ok());
        for (status, range, size) in [
            ("200", exact, "21069770"),
            ("302", exact, "21069770"),
            ("206", "bytes 0-21069769/121109000", "21069770"),
            ("206", exact, "21069769"),
            ("206", "bytes 3849632-24919401/*", "21069770"),
        ] {
            assert!(s.validate(status, range, size).is_err())
        }
        assert!(s.unpack(b"partial").is_err());
        assert!(s.unpack(&vec![0; s.packed]).is_err());
    }
    #[test]
    #[ignore = "explicit network check of both public distribution points"]
    fn live_sources_have_identical_display_entries() {
        let mut hashes = None;
        for src in &SOURCES {
            let data = src.transfer(&Session::default(), "test").unwrap();
            let bytes = src.unpack(&data).unwrap();
            let map = crate::presets::entries(&bytes).unwrap();
            let entries: Vec<_> = super::super::catalog()
                .into_iter()
                .map(|item| {
                    let path = item.path();
                    let raw = map.get(&path).unwrap_or_else(|| panic!("{path}"));
                    (path, media::sha(raw))
                })
                .collect();
            if let Some(ref other) = hashes {
                assert_eq!(&entries, other)
            }
            hashes = Some(entries);
        }
    }
}
