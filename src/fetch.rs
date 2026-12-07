//! One small HTTPS GET, done by Windows itself.
//!
//! WinHTTP gives us TLS, certificate validation and the system proxy settings
//! with no extra crate, no OpenSSL and no C compiler in the build.

use std::ffi::c_void;

use crate::widget::wide;
use crate::win32::*;

struct Closer(HINTERNET);

impl Drop for Closer {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

/// Why a request failed. A refused status is kept apart from transport and
/// parsing trouble because callers act on it: a 401 from Wise means the token
/// is bad, not that the network is.
#[derive(Debug)]
pub enum Failure {
    Status(u32),
    Detail(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Status(code) => write!(f, "HTTP {code}"),
            Failure::Detail(text) => f.write_str(text),
        }
    }
}

impl Failure {
    /// The server understood us and said no: expired, revoked or wrong token.
    pub fn is_auth_error(&self) -> bool {
        matches!(self, Failure::Status(401 | 403))
    }
}

fn detail(call: &str) -> Failure {
    let code = unsafe { GetLastError() };
    Failure::Detail(format!("{call} failed (Win32 error {code})"))
}

/// Fetch `https://{host}{path}` and return the body.
pub fn get(host: &str, path: &str) -> Result<String, Failure> {
    get_with(host, path, None)
}

/// Same, with optional raw headers (CRLF separated) for APIs that want an
/// `Authorization` line.
pub fn get_with(host: &str, path: &str, headers: Option<&str>) -> Result<String, Failure> {
    unsafe {
        let agent = wide("ExchangeTray/0.1");
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err(detail("WinHttpOpen"));
        }
        let _session = Closer(session);
        WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 20_000);

        let host_w = wide(host);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() {
            return Err(detail("WinHttpConnect"));
        }
        let _connect = Closer(connect);

        let verb = wide("GET");
        let path_w = wide(path);
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err(detail("WinHttpOpenRequest"));
        }
        let _request = Closer(request);

        let extra = headers.map(wide);
        let (extra_text, extra_len) = match &extra {
            Some(text) => (text.as_ptr(), u32::MAX),
            None => (std::ptr::null(), 0),
        };
        if WinHttpSendRequest(
            request,
            extra_text,
            extra_len,
            std::ptr::null(),
            0,
            0,
            0,
        ) == 0
        {
            return Err(detail("WinHttpSendRequest"));
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0 {
            return Err(detail("WinHttpReceiveResponse"));
        }

        let mut status: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status >= 400 {
            return Err(Failure::Status(status));
        }

        let mut body: Vec<u8> = Vec::with_capacity(4096);
        loop {
            let mut available: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut available) == 0 {
                return Err(detail("WinHttpQueryDataAvailable"));
            }
            if available == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(
                request,
                body[start..].as_mut_ptr() as *mut c_void,
                available,
                &mut read,
            ) == 0
            {
                return Err(detail("WinHttpReadData"));
            }
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }

        String::from_utf8(body).map_err(|e| Failure::Detail(format!("response was not UTF-8: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::Failure;

    #[test]
    fn only_a_refused_status_counts_as_an_auth_failure() {
        assert!(Failure::Status(401).is_auth_error());
        assert!(Failure::Status(403).is_auth_error());
        assert!(!Failure::Status(500).is_auth_error());
        assert!(!Failure::Detail("WinHttpConnect failed".into()).is_auth_error());
        assert_eq!(Failure::Status(401).to_string(), "HTTP 401");
    }
}
