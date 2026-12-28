//! The one connection to the rate feed.
//!
//! The thread here blocks in `WinHttpWebSocketReceive`, so an idle app uses no
//! CPU and no timers: it wakes when a message arrives, when Windows says the PC
//! woke or the screen was unlocked, or when the user asks for a fresh number.
//! WinHTTP sends the protocol keep-alive itself, and the runtime on the other
//! side answers it without waking the Durable Object.

use serde::Deserialize;
use std::ffi::c_void;
use std::ptr::null;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::log;
use crate::state::{Link, Quote, Shared};
use crate::store;
use crate::widget::wide;
use crate::win32::*;

/// Posted to the hidden window when the feed has sent something, so the readout
/// is redrawn at once instead of at the next tick.
pub const WM_APP_RATE: u32 = WM_APP + 4;

/// Would the app ask for these fields on the feed's own clock? A week, as the
/// Worker refreshes it on the same schedule.
const CODES_TTL: u64 = 7 * 24 * 3600;
/// The first retry, doubled after each failure up to the cap.
const RETRY_START: u64 = 1;
const RETRY_MAX: u64 = 60;
/// How long to wait before trying again when no feed address is set: long
/// enough to cost nothing, short enough that pasting one connects soon.
const IDLE_WAIT: u64 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Signal {
    /// Connect again now.
    Poke,
    /// The app is closing: close the socket and stop.
    Stop,
}

/// The handle the window uses to talk to the thread.
pub struct Net {
    signals: Sender<Signal>,
    socket: Arc<AtomicUsize>,
    host: Arc<AtomicUsize>,
}

impl Net {
    /// The window to notify, once it exists.
    pub fn attach(&self, host: HWND) {
        self.host.store(host as usize, Ordering::Relaxed);
    }

    /// Connect again now. While the thread waits, this wakes it; while it is
    /// connected, the open socket is shut down cleanly, which ends the session
    /// and reconnects from the top.
    pub fn poke(&self) {
        let _ = self.signals.send(Signal::Poke);
        let socket = self.socket.load(Ordering::Relaxed);
        if socket != 0 {
            unsafe {
                WinHttpWebSocketShutdown(socket as HINTERNET, 1000, null(), 0);
            }
        }
    }

    /// Close the socket and let the thread end.
    pub fn stop(&self) {
        let _ = self.signals.send(Signal::Stop);
        let socket = self.socket.load(Ordering::Relaxed);
        if socket != 0 {
            unsafe {
                WinHttpWebSocketShutdown(socket as HINTERNET, 1000, null(), 0);
            }
        }
    }
}

/// Start the connection thread for `shared`.
pub fn start(shared: Arc<Shared>) -> Net {
    let (signals, receiver) = mpsc::channel::<Signal>();
    let socket = Arc::new(AtomicUsize::new(0));
    let host = Arc::new(AtomicUsize::new(0));
    let thread_socket = Arc::clone(&socket);
    let thread_host = Arc::clone(&host);
    let spawned = thread::Builder::new()
        .name("feed-link".to_string())
        .spawn(move || run(shared, thread_socket, thread_host, receiver));
    if let Err(err) = spawned {
        log::note(&format!("link: could not start the connection thread ({err})"));
    }
    Net {
        signals,
        socket,
        host,
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn run(
    shared: Arc<Shared>,
    socket: Arc<AtomicUsize>,
    host: Arc<AtomicUsize>,
    receiver: std::sync::mpsc::Receiver<Signal>,
) {
    let mut delay = RETRY_START;
    loop {
        let cfg = shared.config();
        if cfg.feed_url.trim().is_empty() {
            shared.set_link(Link::Idle);
            shared.set_error(Some("no rate feed address set".to_string()));
            match receiver.recv_timeout(Duration::from_secs(IDLE_WAIT)) {
                Ok(Signal::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                _ => continue,
            }
        }

        shared.set_link(Link::Connecting);
        let outcome = session(&shared, &socket, &host, &cfg);
        socket.store(0, Ordering::Relaxed);
        shared.set_link(Link::Waiting);

        match outcome {
            Ok(()) => {
                // It was live and the other end went away: try again at once,
                // which is also what a Wi-Fi change looks like.
                delay = RETRY_START;
            }
            Err(err) => {
                log::note(&format!("link: {err}"));
                shared.set_error(Some(err));
            }
        }

        match receiver.recv_timeout(Duration::from_secs(delay)) {
            Ok(Signal::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Signal::Poke) => delay = RETRY_START,
            Err(mpsc::RecvTimeoutError::Timeout) => delay = (delay * 2).min(RETRY_MAX),
        }
    }
}

/// One connection, from handshake to close. `Ok` means it reached the feed and
/// then lost it; `Err` says why it never got there, or why it ended.
fn session(
    shared: &Shared,
    socket_slot: &AtomicUsize,
    host: &AtomicUsize,
    cfg: &Config,
) -> Result<(), String> {
    let (codes, codes_at) = store::load_codes();
    let want_codes = codes.is_empty() || now_unix().saturating_sub(codes_at) > CODES_TTL;
    let endpoint = Endpoint::parse(&cfg.feed_url, &cfg.from, &cfg.to, want_codes)?;

    let mut handles = Chain::default();
    unsafe {
        handles.session = WinHttpOpen(
            wide("Exchange Tray").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if handles.session.is_null() {
            return Err(io_error("could not start WinHTTP"));
        }
        WinHttpSetTimeouts(handles.session, 10_000, 10_000, 10_000, 30_000);

        handles.connect = WinHttpConnect(
            handles.session,
            wide(&endpoint.host).as_ptr(),
            endpoint.port,
            0,
        );
        if handles.connect.is_null() {
            return Err(io_error(&format!("could not reach {}", endpoint.host)));
        }

        handles.request = WinHttpOpenRequest(
            handles.connect,
            wide("GET").as_ptr(),
            wide(&endpoint.path).as_ptr(),
            null(),
            null(),
            null(),
            if endpoint.secure {
                WINHTTP_FLAG_SECURE
            } else {
                0
            },
        );
        if handles.request.is_null() {
            return Err(io_error("could not build the request"));
        }

        // From here on the answer is an upgrade rather than a document.
        if WinHttpSetOption(
            handles.request,
            WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET,
            null(),
            0,
        ) == 0
        {
            return Err(io_error("this Windows cannot do WebSockets"));
        }

        if WinHttpSendRequest(handles.request, null(), 0, null(), 0, 0, 0) == 0 {
            return Err(io_error("the request could not be sent"));
        }
        if WinHttpReceiveResponse(handles.request, std::ptr::null_mut()) == 0 {
            return Err(io_error("no answer from the feed"));
        }

        let status = status_code(handles.request);
        if status != 101 {
            return Err(refusal(status));
        }

        handles.socket = WinHttpWebSocketCompleteUpgrade(handles.request, 0);
        if handles.socket.is_null() {
            return Err(io_error("the feed did not accept the WebSocket"));
        }
        socket_slot.store(handles.socket as usize, Ordering::Relaxed);

        // Two minutes: a dead link is noticed quickly enough, and the traffic is
        // a few bytes against the cost of an idle connection that looks alive.
        let keepalive: u32 = 120_000;
        WinHttpSetOption(
            handles.socket,
            WINHTTP_OPTION_WEB_SOCKET_KEEPALIVE_INTERVAL,
            &keepalive as *const u32 as *const c_void,
            4,
        );

        shared.set_link(Link::Live);
        shared.set_error(None);
        // The other half of a drop: without this the log only ever says when the
        // link ended, never that it came back.
        log::note(&format!("link: connected to {}", cfg.feed_url));

        receive(shared, handles.socket, host, &cfg.feed_url)
    }
}

/// The message loop: block in receive, handle one message, block again.
unsafe fn receive(
    shared: &Shared,
    socket: HINTERNET,
    host: &AtomicUsize,
    address: &str,
) -> Result<(), String> {
    let mut buffer = vec![0u8; 8192];
    let mut message: Vec<u8> = Vec::new();
    loop {
        let mut read: u32 = 0;
        let mut kind: u32 = 0;
        let status = WinHttpWebSocketReceive(
            socket,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
            &mut read,
            &mut kind,
        );
        if status != 0 {
            return Err(format!(
                "the connection to {address} ended ({status})"
            ));
        }

        match kind {
            // A Close frame: the other end said goodbye.
            4 => return Ok(()),
            0 | 1 | 2 | 3 => {
                if read > 0 {
                    message.extend_from_slice(&buffer[..read as usize]);
                }
                // 0 and 2 are whole messages; 1 and 3 are fragments.
                let complete = kind == 0 || kind == 2;
                if complete {
                    let text = String::from_utf8_lossy(&message).to_string();
                    message.clear();
                    handle(shared, &text);
                    let window = host.load(Ordering::Relaxed);
                    if window != 0 {
                        PostMessageW(window as HWND, WM_APP_RATE, 0, 0);
                    }
                }
                if message.len() > 64 * 1024 {
                    // Nothing the feed sends is that long; drop it rather than grow.
                    message.clear();
                }
            }
            _ => {}
        }
    }
}

/// One line of JSON from the feed.
#[derive(Deserialize)]
#[serde(tag = "t")]
enum Incoming {
    #[serde(rename = "hello")]
    Hello {
        from: String,
        to: String,
        #[serde(default)]
        rate: Option<f64>,
        #[serde(default)]
        stamp: u64,
        #[serde(default)]
        codes: Option<Vec<String>>,
        /// Present when the feed sends a message after every check.
        #[serde(default)]
        checked: Option<u64>,
        /// Why the feed's last check failed, when it did.
        #[serde(default)]
        error: Option<String>,
    },
    #[serde(rename = "rate")]
    Rate {
        from: String,
        to: String,
        rate: f64,
        #[serde(default)]
        stamp: u64,
        #[serde(default)]
        prev: Option<f64>,
    },
    #[serde(rename = "codes")]
    Codes { list: Vec<String> },
    /// The monitor ran. The moment is taken from the local clock, not from the
    /// feed's: the two only have to agree with each other.
    #[serde(rename = "checked")]
    Checked {
        #[serde(default, rename = "at")]
        _at: u64,
        /// Why the feed's last check failed, or absent when it worked.
        #[serde(default)]
        error: Option<String>,
    },
    #[serde(rename = "error")]
    Error { message: String },
    #[serde(rename = "pong")]
    Pong,
}

fn handle(shared: &Shared, text: &str) {
    let Ok(incoming) = serde_json::from_str::<Incoming>(text) else {
        log::note(&format!("link: could not read a message ({text:.120})"));
        return;
    };
    match incoming {
        Incoming::Hello {
            from,
            to,
            rate,
            stamp,
            codes,
            checked,
            error,
        } => {
            if let Some(list) = codes {
                store::save_codes(&list, now_unix());
                shared.set_codes(list);
            }
            if let Some(rate) = rate.filter(|rate| rate.is_finite() && *rate > 0.0) {
                let quote = Quote {
                    from,
                    to,
                    rate,
                    stamp,
                    prev: None,
                };
                store::save_quote(&quote);
                shared.set_quote(quote);
            }
            if checked.is_some() {
                // The feed promises a message per check, so one is due within a
                // minute. A dead cron then shows within three.
                shared.note_check(now_unix());
            }
            if let Some(why) = error {
                shared.set_error(Some(why));
            }
        }
        Incoming::Rate {
            from,
            to,
            rate,
            stamp,
            prev,
        } => {
            if !(rate.is_finite() && rate > 0.0) {
                return;
            }
            let quote = Quote {
                from,
                to,
                rate,
                stamp,
                prev,
            };
            store::save_quote(&quote);
            shared.set_quote(quote);
        }
        Incoming::Codes { list } => {
            if list.is_empty() {
                return;
            }
            store::save_codes(&list, now_unix());
            shared.set_codes(list);
        }
        Incoming::Error { message } => {
            log::note(&format!("link: the feed said: {message}"));
            shared.set_error(Some(message));
        }
        Incoming::Checked { error, .. } => {
            shared.note_check(now_unix());
            // The feed names why its last check failed, or says nothing when it
            // worked. The tooltip shows it right after the status.
            shared.set_error(error);
        }
        Incoming::Pong => {}
    }
}

/// The handles of one connection, closed in the order WinHTTP expects.
#[derive(Default)]
pub(crate) struct Chain {
    pub(crate) session: HINTERNET,
    pub(crate) connect: HINTERNET,
    pub(crate) request: HINTERNET,
    socket: HINTERNET,
}

impl Drop for Chain {
    fn drop(&mut self) {
        unsafe {
            for handle in [self.socket, self.request, self.connect, self.session] {
                if !handle.is_null() {
                    WinHttpCloseHandle(handle);
                }
            }
        }
    }
}

/// Where to connect: the address the user pasted, turned into a WebSocket.
#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    pub path: String,
    pub secure: bool,
}

impl Endpoint {
    /// Read the pasted address.
    ///
    /// `…/v1/KEY/rate` is the address the guide gives, and `…/v1/KEY/ws` is the
    /// same feed: both become the live connection. A plain `http://` address is
    /// accepted only for this machine, so a local Worker can be tried without a
    /// certificate.
    pub fn parse(feed_url: &str, from: &str, to: &str, codes: bool) -> Result<Endpoint, String> {
        let address = Address::read(feed_url)?;
        let (host, port) = match address.authority.rsplit_once(':') {
            Some((host, port)) => {
                let port = port
                    .parse::<u16>()
                    .map_err(|_| format!("{port} is not a port number"))?;
                (host.to_string(), port)
            }
            None => (
                address.authority.to_string(),
                if address.secure { 443 } else { 80 },
            ),
        };
        if host.is_empty() {
            return Err("the rate feed address has no host".to_string());
        }

        let mut query = format!("?from={from}&to={to}");
        if codes {
            query.push_str("&codes=1");
        }
        Ok(Endpoint {
            host,
            port,
            path: format!("{}/ws{query}", address.base()?),
            secure: address.secure,
        })
    }
}

/// The parts of a pasted address that the connection and the status page share.
struct Address<'a> {
    secure: bool,
    /// The host and the port as typed.
    authority: &'a str,
    /// From the first `/`, or empty when the address has no path.
    path: &'a str,
}

impl<'a> Address<'a> {
    /// Split the address, and refuse one the app must not use.
    fn read(feed_url: &'a str) -> Result<Address<'a>, String> {
        let text = feed_url.trim();
        let (secure, rest) = if let Some(rest) = text.strip_prefix("wss://") {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix("https://") {
            (true, rest)
        } else if let Some(rest) = text.strip_prefix("ws://") {
            (false, rest)
        } else if let Some(rest) = text.strip_prefix("http://") {
            (false, rest)
        } else {
            return Err("the rate feed address must start with https://".to_string());
        };

        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        };
        if authority.is_empty() {
            return Err("the rate feed address has no host".to_string());
        }
        let host = match authority.rsplit_once(':') {
            Some((host, _)) => host,
            None => authority,
        };
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host == "127.0.0.1"
            || host == "[::1]"
            || host == "::1";
        if !secure && !loopback {
            return Err("the rate feed address must start with https://".to_string());
        }
        Ok(Address {
            secure,
            authority,
            path,
        })
    }

    /// `https` for the browser, and only this machine may use `http`.
    fn scheme(&self) -> &'static str {
        if self.secure {
            "https"
        } else {
            "http"
        }
    }

    /// The path without `/rate` or `/ws`: both address the same feed.
    fn base(&self) -> Result<&'a str, String> {
        let path = self.path.trim_end_matches('/');
        let base = path
            .strip_suffix("/rate")
            .or_else(|| path.strip_suffix("/ws"))
            .unwrap_or(path);
        if base.is_empty() {
            return Err("the rate feed address must include the key".to_string());
        }
        Ok(base)
    }
}

/// The feed's status page in a browser: the same address, with `/status` at the
/// end. `wss://` becomes `https://` because that is what a browser opens.
pub fn status_url(feed_url: &str) -> Result<String, String> {
    let address = Address::read(feed_url)?;
    Ok(format!(
        "{}://{}{}/status",
        address.scheme(),
        address.authority,
        address.base()?
    ))
}

/// Try a feed address the way the settings window's Test button does: one
/// plain GET of the status page, no WebSocket. `Ok` means the feed took the
/// key; the error is the sentence to show under the field.
pub fn test_feed(feed_url: &str) -> Result<(), String> {
    let page = status_url(feed_url)?;
    let address = Address::read(&page)?;
    let (host, port) = match address.authority.rsplit_once(':') {
        Some((host, port)) => {
            let port = port
                .parse::<u16>()
                .map_err(|_| format!("{port} is not a port number"))?;
            (host.to_string(), port)
        }
        None => (
            address.authority.to_string(),
            if address.secure { 443 } else { 80 },
        ),
    };
    if host.is_empty() {
        return Err("the rate feed address has no host".to_string());
    }

    let mut handles = Chain::default();
    unsafe {
        handles.session = WinHttpOpen(
            wide("Exchange Tray").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        );
        if handles.session.is_null() {
            return Err(io_error("could not start WinHTTP"));
        }
        WinHttpSetTimeouts(handles.session, 5_000, 5_000, 5_000, 10_000);

        handles.connect = WinHttpConnect(handles.session, wide(&host).as_ptr(), port, 0);
        if handles.connect.is_null() {
            return Err(io_error(&format!("could not reach {host}")));
        }

        handles.request = WinHttpOpenRequest(
            handles.connect,
            wide("GET").as_ptr(),
            wide(address.path).as_ptr(),
            null(),
            null(),
            null(),
            if address.secure {
                WINHTTP_FLAG_SECURE
            } else {
                0
            },
        );
        if handles.request.is_null() {
            return Err(io_error("could not build the request"));
        }

        if WinHttpSendRequest(handles.request, null(), 0, null(), 0, 0, 0) == 0 {
            return Err(io_error("the request could not be sent"));
        }
        if WinHttpReceiveResponse(handles.request, std::ptr::null_mut()) == 0 {
            return Err(io_error("no answer from the feed"));
        }

        let status = status_code(handles.request);
        if status == 200 {
            Ok(())
        } else {
            Err(refusal(status))
        }
    }
}

fn refusal(status: u32) -> String {
    match status {
        401 => "the rate feed refused the key in the address".to_string(),
        404 => "the feed answered: not found. Check the address".to_string(),
        426 => "this address does not take WebSocket connections".to_string(),
        503 => "the feed has no key set".to_string(),
        other => format!("the feed answered HTTP {other}"),
    }
}

/// The HTTP status of a request that got an answer.
pub(crate) unsafe fn status_code(request: HINTERNET) -> u32 {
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

pub(crate) fn io_error(what: &str) -> String {
    let code = unsafe { GetLastError() };
    let hint = match code {
        12002 => " (no answer)",
        12007 => " (name not found)",
        12029 => " (cannot connect)",
        12057 | 12175 => " (certificate problem)",
        _ => "",
    };
    format!("{what}: Windows error {code}{hint}")
}

#[cfg(test)]
mod tests {
    use super::{status_url, test_feed, Endpoint, Incoming};

    #[test]
    fn a_hello_can_say_the_feed_sends_checks() {
        let hello: Incoming =
            serde_json::from_str(r#"{"t":"hello","from":"USD","to":"PHP","checked":1797167042}"#)
                .expect("parses");
        assert!(matches!(hello, Incoming::Hello { checked: Some(_), .. }));
    }

    #[test]
    fn a_check_message_is_read() {
        let checked: Incoming =
            serde_json::from_str(r#"{"t":"checked","at":1797167042}"#).expect("parses");
        assert!(matches!(checked, Incoming::Checked { error: None, .. }));
    }

    #[test]
    fn the_feeds_last_error_is_read_from_checked_and_hello() {
        let failed: Incoming = serde_json::from_str(
            r#"{"t":"checked","at":1797167042,"error":"Wise answered HTTP 429"}"#,
        )
        .expect("parses");
        assert!(matches!(
            failed,
            Incoming::Checked { error: Some(ref why), .. } if why == "Wise answered HTTP 429"
        ));
        let hello: Incoming = serde_json::from_str(
            r#"{"t":"hello","from":"USD","to":"PHP","error":"Wise answered HTTP 429"}"#,
        )
        .expect("parses");
        assert!(matches!(
            hello,
            Incoming::Hello { error: Some(ref why), .. } if why == "Wise answered HTTP 429"
        ));
    }

    #[test]
    fn the_rate_address_becomes_the_status_page() {
        for address in [
            "https://feed.example/v1/key-000000000000/rate",
            "wss://feed.example/v1/key-000000000000/ws",
            "  https://feed.example/v1/key-000000000000  ",
        ] {
            assert_eq!(
                status_url(address).as_deref(),
                Ok("https://feed.example/v1/key-000000000000/status"),
                "{address}"
            );
        }
        // A local Worker is tried over plain http, so the page is opened that way too.
        assert_eq!(
            status_url("http://127.0.0.1:8799/v1/key-000000000000/rate").as_deref(),
            Ok("http://127.0.0.1:8799/v1/key-000000000000/status")
        );
    }

    #[test]
    fn a_status_page_needs_a_key_and_https() {
        assert!(status_url("").is_err());
        assert!(status_url("https://feed.example/").is_err());
        assert!(status_url("https://feed.example/rate").is_err());
        assert!(status_url("http://feed.example/v1/key-000000000000/rate").is_err());
    }

    #[test]
    fn the_guide_address_becomes_the_live_connection() {
        let endpoint = Endpoint::parse(
            "https://exchange-tray-feed.example.workers.dev/v1/leltrayfeed-usd-php-7f3kqm/rate",
            "USD",
            "PHP",
            false,
        )
        .expect("parses");
        assert_eq!(endpoint.host, "exchange-tray-feed.example.workers.dev");
        assert_eq!(endpoint.port, 443);
        assert!(endpoint.secure);
        assert_eq!(
            endpoint.path,
            "/v1/leltrayfeed-usd-php-7f3kqm/ws?from=USD&to=PHP"
        );
    }

    #[test]
    fn a_websocket_address_and_a_bare_key_address_both_work() {
        let ws = Endpoint::parse("wss://a.example/v1/key-000000000000/ws", "EUR", "USD", true)
            .expect("parses");
        assert_eq!(ws.path, "/v1/key-000000000000/ws?from=EUR&to=USD&codes=1");

        let bare = Endpoint::parse("https://a.example/v1/key-000000000000", "EUR", "USD", false)
            .expect("parses");
        assert_eq!(bare.path, "/v1/key-000000000000/ws?from=EUR&to=USD");
    }

    #[test]
    fn an_address_without_a_key_is_refused() {
        let err = Endpoint::parse("https://a.example/", "USD", "PHP", false).expect_err("refused");
        assert!(err.contains("key"), "{err}");
    }

    #[test]
    fn plain_http_is_only_for_this_machine() {
        assert!(Endpoint::parse("http://127.0.0.1:8799/v1/key-000000000000/rate", "USD", "PHP", false).is_ok());
        assert!(Endpoint::parse("http://localhost:8799/v1/key-000000000000/rate", "USD", "PHP", false).is_ok());
        let err = Endpoint::parse("http://example.com/v1/key-000000000000/rate", "USD", "PHP", false)
            .expect_err("refused");
        assert!(err.contains("https"), "{err}");
    }

    #[test]
    fn something_that_is_not_an_address_is_refused() {
        assert!(Endpoint::parse("", "USD", "PHP", false).is_err());
        assert!(Endpoint::parse("exchange-tray-feed.workers.dev", "USD", "PHP", false).is_err());
    }

    #[test]
    fn testing_a_bad_address_answers_before_any_connection() {
        let err = test_feed("http://example.com/v1/key-000000000000/rate")
            .expect_err("a plain address is refused");
        assert!(err.contains("https"), "{err}");
        assert!(test_feed("").is_err());
        assert!(test_feed("https://feed.example/").is_err(), "no key, no test");
    }

    #[test]
    fn a_named_port_is_kept() {
        let endpoint =
            Endpoint::parse("http://127.0.0.1:8799/v1/key-000000000000/rate", "USD", "PHP", false)
                .expect("parses");
        assert_eq!(endpoint.port, 8799);
        assert!(!endpoint.secure);
    }
}
