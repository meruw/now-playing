//! The mailbox: one small request with the HTTP and the TLS that Windows already has.
use windows::{
    Win32::{Networking::WinHttp::*, Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW}},
    core::{HSTRING, PCWSTR, Result, w},
};

pub struct Mailbox { secure: bool, host: HSTRING, port: u16, path: HSTRING }

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }
fn open(raw: *mut core::ffi::c_void) -> Result<Handle> {
    if raw.is_null() { Err(windows::core::Error::from_thread()) } else { Ok(Handle(raw)) }
}

/// The key, kept by the Credential Manager of Windows. `NOW_PLAYING_KEY` is for trying things out.
fn key() -> Option<String> {
    if let Ok(key) = std::env::var("NOW_PLAYING_KEY") { return Some(key) }
    unsafe {
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        CredReadW(w!("now-playing"), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let blob = std::slice::from_raw_parts((*found).CredentialBlob, (*found).CredentialBlobSize as usize);
        let wide: Vec<u16> = blob.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        CredFree(found.cast());
        String::from_utf16(&wide).ok()
    }
}

/// A text inside a JSON string, cut at 200 letters.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars().take(200) {
        match c { '"' | '\\' => { out.push('\\'); out.push(c) } c if c < ' ' => out.push(' '), c => out.push(c) }
    }
    out.push('"');
    out
}

impl Mailbox {
    /// `https://host/path`, or `http` when it is this same PC: the key must not travel in the open.
    pub fn new(address: &str) -> Option<Self> {
        let (scheme, rest) = address.split_once("://")?;
        let (at, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = at.split_once(':').map_or((at, None), |(h, p)| (h, Some(p)));
        let secure = match scheme { "https" => true, "http" if host == "127.0.0.1" => false, _ => return None };
        let port = match port { Some(p) => p.parse().ok()?, None => if secure { 443 } else { 80 } };
        if host.is_empty() { return None }
        Some(Self { secure, host: host.into(), port, path: format!("/{path}").into() })
    }

    /// Leaves a song with the seconds it has to go, or nothing when none is playing. True when the mailbox took it.
    pub fn leave(&self, song: Option<&crate::Song>, left: u64) -> bool {
        let body = song.map_or("{}".into(), |s| {
            let (from, name, by) = (s.from, quoted(&s.name), quoted(&s.by));
            format!(r#"{{"from":"{from}","name":{name},"by":{by},"left":{left}}}"#)
        });
        self.put(&body).is_ok_and(|status| status == 204)
    }

    fn put(&self, body: &str) -> Result<u32> {
        let key = key().unwrap_or_default();
        let headers = HSTRING::from(format!("content-type: application/json\r\nauthorization: Bearer {key}"));
        unsafe {
            let agent = open(WinHttpOpen(w!("now-playing"), WINHTTP_ACCESS_TYPE_NO_PROXY, None, None, 0))?;
            WinHttpSetTimeouts(agent.0, 5000, 5000, 5000, 8000)?;
            let host = open(WinHttpConnect(agent.0, &self.host, self.port, 0))?;
            let flags = if self.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let request = open(WinHttpOpenRequest(host.0, w!("PUT"), &self.path, None, None, std::ptr::null(), flags))?;
            let size = body.len() as u32;
            WinHttpSendRequest(request.0, Some(&headers), Some(body.as_ptr().cast()), size, size, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            let (mut status, mut size) = (0u32, 4u32);
            let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
            WinHttpQueryHeaders(request.0, what, PCWSTR::null(), Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())?;
            Ok(status)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_taken_apart() {
        let m = Mailbox::new("https://now.example.dev").unwrap();
        assert!(m.secure && m.host == "now.example.dev" && m.port == 443 && m.path == "/");
        let m = Mailbox::new("http://127.0.0.1:8783/box").unwrap();
        assert!(!m.secure && m.port == 8783 && m.path == "/box");
    }

    #[test]
    fn the_key_never_travels_in_the_open() {
        for bad in ["http://now.example.dev", "http://127.0.0.1.example.dev/", "now.example.dev", "https://", "ftp://x"] {
            assert!(Mailbox::new(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_title_cannot_break_out_of_its_text() {
        assert_eq!(quoted("a\"b\\c\nd"), "\"a\\\"b\\\\c d\"");
        assert_eq!(quoted(&"é".repeat(300)).chars().count(), 202);
    }
}
