//! Look for a newer release on GitHub.
//!
//! One request to GitHub's releases API, made on start and when the user asks.
//! The answer is kept so the menu can offer the download. Nothing pops up unless
//! the user asked: a newer version is a menu item, not a dialog.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::Deserialize;

use crate::link::io_error;
use crate::log;
use crate::widget::wide;
use crate::win::no_hwnd;
use crate::win32::*;

/// The release page. GitHub forwards `/latest` to the newest tag.
const DOWNLOAD_URL: &str = "https://github.com/mandantes-cpa/exchange-tray/releases/latest";
const API_HOST: &str = "api.github.com";
const API_PATH: &str = "/repos/mandantes-cpa/exchange-tray/releases/latest";
/// Posted to the hidden window when GitHub has answered.
pub const WM_APP_UPDATE: u32 = WM_APP + 6;

/// What the last check learned, kept until the next one.
#[derive(Clone)]
pub enum Answer {
    /// A release newer than this build.
    Newer(String),
    /// The newest release, which is this build or an older one.
    Current(String),
    /// Why the check could not be made.
    Failed(String),
}

static RESULT: Mutex<Option<Answer>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);
/// The last check came from the menu, so its answer is worth a window.
static ANNOUNCE: AtomicBool = AtomicBool::new(false);
static HOST: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// The version this build calls itself.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The tag of a newer release, when there is one.
pub fn available() -> Option<String> {
    match answer() {
        Some(Answer::Newer(tag)) => Some(tag),
        _ => None,
    }
}

/// The last check's answer, for a user who asked for it.
pub fn answer() -> Option<Answer> {
    RESULT.lock().ok().and_then(|slot| slot.clone())
}

/// Whether the answer that just arrived belongs in a window.
pub fn take_announcement() -> bool {
    ANNOUNCE.swap(false, Ordering::SeqCst)
}

/// Check once after start. A quiet check: a newer version only adds a menu item.
pub fn start(host: HWND) {
    HOST.store(host as *mut c_void, Ordering::Relaxed);
    request(false);
}

/// Check now, because the user chose the menu item.
pub fn check_now(host: HWND) {
    HOST.store(host as *mut c_void, Ordering::Relaxed);
    request(true);
}

fn request(announce: bool) {
    // One check at a time; a second click while one runs does nothing.
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    ANNOUNCE.store(announce, Ordering::SeqCst);
    let spawned = thread::Builder::new()
        .name("update-check".to_string())
        .spawn(move || {
            // A start is busy with the feed; a moment later costs nothing.
            if !announce {
                thread::sleep(Duration::from_secs(5));
            }
            log::note("update: checking for a newer release");
            let next = match latest_tag() {
                Ok(tag) => {
                    let newer = is_newer(&tag, version());
                    log::note(&format!(
                        "update: newest release is {tag}, this build is {}",
                        version()
                    ));
                    if newer {
                        Answer::Newer(tag)
                    } else {
                        Answer::Current(tag)
                    }
                }
                Err(problem) => {
                    log::note(&format!("update: {problem}"));
                    Answer::Failed(problem)
                }
            };
            if let Ok(mut slot) = RESULT.lock() {
                *slot = Some(next);
            }
            CHECKING.store(false, Ordering::SeqCst);
            let host = HOST.load(Ordering::Relaxed);
            if !host.is_null() {
                unsafe {
                    PostMessageW(host as HWND, WM_APP_UPDATE, 0, 0);
                }
            }
        });
    if let Err(err) = spawned {
        CHECKING.store(false, Ordering::SeqCst);
        log::note(&format!("update: could not start the check ({err})"));
    }
}

/// Open the release page in the browser.
pub unsafe fn open_download() {
    let operation = wide("open");
    let page = wide(DOWNLOAD_URL);
    ShellExecuteW(
        no_hwnd(),
        operation.as_ptr(),
        page.as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}

/// Whether `latest` names a version after `current`.
///
/// A tag may start with `v`, and anything after `-` or `+` is dropped, so
/// `v0.5.0-rc1` counts as `0.5.0`. A part that is not a number counts as 0.
pub fn is_newer(latest: &str, current: &str) -> bool {
    parts(latest) > parts(current)
}

fn parts(text: &str) -> [u32; 3] {
    let mut out = [0u32; 3];
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or("");
    for (index, part) in core.split('.').take(3).enumerate() {
        out[index] = part.parse().unwrap_or(0);
    }
    out
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

fn latest_tag() -> Result<String, String> {
    unsafe {
        let mut chain = Chain {
            session: null_mut(),
            connect: null_mut(),
            request: null_mut(),
        };
        chain.session = WinHttpOpen(
            wide("Exchange Tray update check").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if chain.session.is_null() {
            return Err(io_error("could not start WinHTTP"));
        }
        WinHttpSetTimeouts(chain.session, 10_000, 10_000, 10_000, 10_000);

        chain.connect = WinHttpConnect(chain.session, wide(API_HOST).as_ptr(), 443, 0);
        if chain.connect.is_null() {
            return Err(io_error("could not reach GitHub"));
        }

        chain.request = WinHttpOpenRequest(
            chain.connect,
            wide("GET").as_ptr(),
            wide(API_PATH).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if chain.request.is_null() {
            return Err(io_error("could not build the request"));
        }

        // GitHub refuses a request that does not name the program making it.
        let headers = wide(&format!(
            "User-Agent: ExchangeTray/{}\r\nAccept: application/vnd.github+json\r\n",
            version()
        ));
        if WinHttpSendRequest(
            chain.request,
            headers.as_ptr(),
            -1i32 as u32,
            null(),
            0,
            0,
            0,
        ) == 0
        {
            return Err(io_error("the request could not be sent"));
        }
        if WinHttpReceiveResponse(chain.request, std::ptr::null_mut()) == 0 {
            return Err(io_error("no answer from GitHub"));
        }

        let status = status_code(chain.request);
        if status != 200 {
            return Err(format!("GitHub answered HTTP {status}"));
        }

        let body = read_body(chain.request)?;
        let release: Release = serde_json::from_str(&body)
            .map_err(|_| "GitHub's answer could not be read".to_string())?;
        let tag = release.tag_name.trim().to_string();
        if tag.is_empty() {
            return Err("GitHub's answer had no version".to_string());
        }
        Ok(tag)
    }
}

unsafe fn status_code(request: HINTERNET) -> u32 {
    let mut status: u32 = 0;
    let mut length = std::mem::size_of::<u32>() as u32;
    WinHttpQueryHeaders(
        request,
        WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
        std::ptr::null::<u16>(),
        &mut status as *mut u32 as *mut c_void,
        &mut length,
        std::ptr::null_mut(),
    );
    status
}

unsafe fn read_body(request: HINTERNET) -> Result<String, String> {
    let mut body: Vec<u8> = Vec::new();
    let mut buffer = vec![0u8; 4096];
    loop {
        let mut available: u32 = 0;
        if WinHttpQueryDataAvailable(request, &mut available) == 0 {
            return Err(io_error("the answer from GitHub ended early"));
        }
        if available == 0 {
            break;
        }
        let want = (available as usize).min(buffer.len());
        let mut read: u32 = 0;
        if WinHttpReadData(
            request,
            buffer.as_mut_ptr() as *mut c_void,
            want as u32,
            &mut read,
        ) == 0
        {
            return Err(io_error("the answer from GitHub could not be read"));
        }
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..read as usize]);
        if body.len() > 64 * 1024 {
            return Err("GitHub's answer was too long".to_string());
        }
    }
    Ok(String::from_utf8_lossy(&body).to_string())
}

/// The handles of one request, closed in the order WinHTTP expects.
struct Chain {
    session: HINTERNET,
    connect: HINTERNET,
    request: HINTERNET,
}

impl Drop for Chain {
    fn drop(&mut self) {
        unsafe {
            for handle in [self.request, self.connect, self.session] {
                if !handle.is_null() {
                    WinHttpCloseHandle(handle);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn a_newer_release_is_recognised() {
        assert!(is_newer("v0.5.0", "0.4.1"));
        assert!(is_newer("0.4.10", "0.4.9"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(is_newer("v0.5.0-rc1", "0.4.1"));
    }

    #[test]
    fn the_same_or_an_older_release_is_not() {
        assert!(!is_newer("v0.4.1", "0.4.1"));
        assert!(!is_newer("0.4.0", "0.4.1"));
        assert!(!is_newer("0.4", "0.4.0"));
        assert!(!is_newer("", "0.4.1"));
    }
}
