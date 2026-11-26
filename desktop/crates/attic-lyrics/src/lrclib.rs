//! Port of the LRCLIB lookup in `data/LyricsRepository.kt`.
//!
//! One lookup sends only a title, the first artist, an optional album and a length in whole
//! seconds. The response becomes a [`LyricsMatch`] or a checked miss, which the caller saves as an
//! [`attic_core::records::Lyrics`] row. Nothing else leaves the device (`PRIVACY.md`).

use std::thread;
use std::time::Duration;

use attic_core::records::Lyrics;
use serde::Deserialize;
use ureq::Agent;

/// LRCLIB's API root, the same base the Android app uses.
pub const DEFAULT_BASE_URL: &str = "https://lrclib.net/api";

/// The source id stored with lyrics downloaded from LRCLIB.
pub const SOURCE: &str = "lrclib";

/// Connect and read timeout for each request, as on Android.
pub const TIMEOUT: Duration = Duration::from_secs(12);

/// Consecutive connection failures that stop a bulk run, as on Android.
pub const MAX_FAILURES_IN_A_ROW: usize = 5;

/// Pause between bulk requests, inside LRCLIB's own 200-500 ms guidance for batch work.
pub const BULK_PACING: Duration = Duration::from_millis(300);

/// Seconds of length difference still treated as the same song, as on Android.
const MAX_DURATION_GAP_SEC: f64 = 12.0;

/// The `User-Agent` sent with every request: app name, desktop version and source homepage.
pub fn user_agent() -> String {
    format!(
        "Attic/{} (https://github.com/srivathsanvenkateswaran/attic)",
        env!("CARGO_PKG_VERSION")
    )
}

/// Failure to get a usable answer from LRCLIB. A caller retries later on any of these.
#[derive(Debug, thiserror::Error)]
pub enum LrclibError {
    /// The service answered with an unexpected status.
    #[error("lrclib returned HTTP {0}")]
    Status(u16),
    /// The request failed before a response arrived, including a timeout.
    #[error("lrclib request failed: {0}")]
    Request(#[from] ureq::Error),
    /// The response body was not the JSON the service is meant to send.
    #[error("lrclib response was not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// The only song metadata sent to LRCLIB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookupQuery<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a str>,
    /// Length in milliseconds; the request carries whole seconds and the matcher uses this value.
    pub duration_ms: u64,
}

/// Usable lyrics from a response, ready to be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsMatch {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

/// What the service answered for a song: either usable lyrics or a checked miss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupOutcome {
    /// Lyrics, including an instrumental marker with no text.
    Found(LyricsMatch),
    /// The service was reached and had nothing usable. Save this so bulk runs skip the song.
    NotFound,
}

impl LookupOutcome {
    /// The row Android's `fetch` saves. A miss is recorded with `found = false`.
    pub fn into_lyrics(self, track_key: impl Into<String>, fetched_at: i64) -> Lyrics {
        let (synced, plain, instrumental, found) = match self {
            Self::Found(matched) => (matched.synced, matched.plain, matched.instrumental, true),
            Self::NotFound => (None, None, false, false),
        };
        Lyrics {
            track_key: track_key.into(),
            synced,
            plain,
            instrumental,
            found,
            fetched_at,
            source: SOURCE.to_owned(),
        }
    }
}

/// Progress after one song in a bulk run, the fields Android's `BulkProgress` acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkProgress {
    pub done: usize,
    pub total: usize,
    pub found: usize,
    pub failed: usize,
    pub gave_up: bool,
}

/// A blocking LRCLIB client. One client can serve a whole library run.
#[derive(Debug, Clone)]
pub struct Client {
    agent: Agent,
    base_url: String,
    pacing: Duration,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    /// Uses LRCLIB's public API with Android's timeout and pacing.
    pub fn new() -> Self {
        Self::with_base_url(DEFAULT_BASE_URL)
    }

    /// Points lookups at another API root, such as a local stub in tests.
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        let base_url = base_url.into();
        Self {
            agent: agent(TIMEOUT),
            base_url: base_url.trim_end_matches('/').to_owned(),
            pacing: BULK_PACING,
        }
    }

    /// Overrides the connect and read timeout (Android uses 12 seconds).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.agent = agent(timeout);
        self
    }

    /// Overrides the pause between requests in a bulk run.
    pub fn with_pacing(mut self, pacing: Duration) -> Self {
        self.pacing = pacing;
        self
    }

    /// The API root this client calls.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Looks up one song, falling back to a search when the exact lookup has no usable match.
    /// Returns a checked miss when the service answers but has nothing; errors mean retry later.
    pub fn lookup(&self, query: &LookupQuery<'_>) -> Result<LookupOutcome, LrclibError> {
        if let Some(body) = self.get("get", &exact_query(query))? {
            let row = serde_json::from_str::<RawCandidate>(&body)?;
            if let Some(matched) = best(vec![Candidate::from(row)], query.duration_ms) {
                return Ok(LookupOutcome::Found(matched));
            }
        }
        let body = match self.get("search", &search_query(query))? {
            Some(body) => body,
            None => return Ok(LookupOutcome::NotFound),
        };
        let rows = serde_json::from_str::<Vec<RawCandidate>>(&body)?;
        let candidates = rows.into_iter().map(Candidate::from).collect();
        Ok(best(candidates, query.duration_ms)
            .map_or(LookupOutcome::NotFound, LookupOutcome::Found))
    }

    /// One GET. A 404 is a miss; other unexpected statuses and transport failures are errors.
    fn get(&self, endpoint: &str, query: &str) -> Result<Option<String>, LrclibError> {
        let url = format!("{}/{endpoint}?{query}", self.base_url);
        let mut response = self.agent.get(url.as_str()).call()?;
        match response.status().as_u16() {
            200 => Ok(Some(response.body_mut().read_to_string()?)),
            404 => Ok(None),
            status => Err(LrclibError::Status(status)),
        }
    }
}

/// Looks up songs in order and reports after each one. Checks `cancelled` before each song.
/// Pass only songs with no saved row; this crate does not own the store. Returns the last report.
pub fn download_all<F>(
    client: &Client,
    queries: &[LookupQuery<'_>],
    cancelled: impl Fn() -> bool,
    mut report: F,
) -> BulkProgress
where
    F: FnMut(BulkProgress),
{
    let mut progress = BulkProgress {
        done: 0,
        total: queries.len(),
        found: 0,
        failed: 0,
        gave_up: false,
    };
    let mut failures_in_a_row = 0;
    for (index, query) in queries.iter().enumerate() {
        if cancelled() {
            break;
        }
        if index > 0 && !client.pacing.is_zero() {
            thread::sleep(client.pacing);
        }
        match client.lookup(query) {
            Ok(LookupOutcome::Found(_)) => {
                progress.found += 1;
                failures_in_a_row = 0;
            }
            Ok(LookupOutcome::NotFound) => failures_in_a_row = 0,
            Err(_) => {
                progress.failed += 1;
                failures_in_a_row += 1;
            }
        }
        progress.done = index + 1;
        report(progress);
        if failures_in_a_row >= MAX_FAILURES_IN_A_ROW {
            progress.gave_up = true;
            report(progress);
            break;
        }
    }
    progress
}

fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .user_agent(user_agent())
        .http_status_as_error(false)
        .timeout_connect(Some(timeout))
        .timeout_per_read(Some(timeout))
        .timeout_recv_response(Some(timeout))
        .build()
        .into()
}

/// Android's `Uri.encode`: UTF-8 percent escapes, keeping letters, digits and `-_.!~*'()`.
fn encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    out
}

/// Android takes the first name before a comma, then before ` & `.
fn first_artist(artist: &str) -> &str {
    artist
        .split(',')
        .next()
        .unwrap_or(artist)
        .split(" & ")
        .next()
        .unwrap_or(artist)
}

fn exact_query(query: &LookupQuery<'_>) -> String {
    let mut out = format!(
        "artist_name={}&track_name={}",
        encode(first_artist(query.artist)),
        encode(query.title)
    );
    if let Some(album) = query.album {
        out.push_str("&album_name=");
        out.push_str(&encode(album));
    }
    out.push_str("&duration=");
    out.push_str(&(query.duration_ms / 1000).to_string());
    out
}

fn search_query(query: &LookupQuery<'_>) -> String {
    format!(
        "q={}",
        encode(&format!("{} {}", query.title, first_artist(query.artist)))
    )
}

/// Only the fields the matcher uses. The service sends more, which serde ignores.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCandidate {
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: bool,
}

struct Candidate {
    duration_sec: f64,
    synced: Option<String>,
    plain: Option<String>,
    instrumental: bool,
}

impl From<RawCandidate> for Candidate {
    fn from(row: RawCandidate) -> Self {
        Self {
            duration_sec: row.duration,
            synced: row.synced_lyrics,
            plain: row.plain_lyrics,
            instrumental: row.instrumental,
        }
    }
}

fn has_text(text: &Option<String>) -> bool {
    text.as_ref().is_some_and(|value| !value.trim().is_empty())
}

/// Search results can be other songs with similar words, so length has to agree. Synced lyrics
/// beat plain, then closest length. This mirrors `LyricsMatcher.best`.
fn best(candidates: Vec<Candidate>, duration_ms: u64) -> Option<LyricsMatch> {
    let seconds = duration_ms as f64 / 1000.0;
    candidates
        .into_iter()
        .filter(|candidate| {
            has_text(&candidate.synced) || has_text(&candidate.plain) || candidate.instrumental
        })
        .filter(|candidate| (candidate.duration_sec - seconds).abs() <= MAX_DURATION_GAP_SEC)
        .min_by(|a, b| {
            (!has_text(&a.synced))
                .cmp(&!has_text(&b.synced))
                .then_with(|| {
                    (a.duration_sec - seconds)
                        .abs()
                        .total_cmp(&(b.duration_sec - seconds).abs())
                })
        })
        .map(|candidate| LyricsMatch {
            synced: candidate.synced.filter(|text| !text.trim().is_empty()),
            plain: candidate.plain.filter(|text| !text.trim().is_empty()),
            instrumental: candidate.instrumental,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    type Reply = (u16, String);

    /// A local HTTP server that records the raw request heads and answers with canned bodies.
    struct Stub {
        addr: SocketAddr,
        seen: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Stub {
        fn new(handler: impl Fn(&str) -> Reply + Send + 'static) -> Self {
            Self::build(false, Box::new(handler))
        }

        /// Accepts the connection but never answers, so the client's read timeout fires.
        fn silent() -> Self {
            Self::build(true, Box::new(|_| (200, String::new())))
        }

        fn build(stall: bool, handler: Box<dyn Fn(&str) -> Reply + Send + 'static>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let seen_thread = Arc::clone(&seen);
            let stop_thread = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) if stall => {
                            while !stop_thread.load(Ordering::Relaxed) {
                                thread::sleep(Duration::from_millis(5));
                            }
                            drop(stream);
                        }
                        Ok((mut stream, _)) => {
                            // On macOS an accepted socket inherits the listener's non-blocking
                            // flag, so a read could see WouldBlock and close mid-request.
                            let _ = stream.set_nonblocking(false);
                            serve(&mut stream, &handler, &seen_thread)
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                addr,
                seen,
                stop,
                handle: Some(handle),
            }
        }

        fn base_url(&self) -> String {
            format!("http://{}/api", self.addr)
        }

        fn requests(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Drop for Stub {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn serve(stream: &mut TcpStream, handler: &impl Fn(&str) -> Reply, seen: &Mutex<Vec<String>>) {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut raw = Vec::new();
        let mut chunk = [0u8; 1024];
        while !raw.windows(4).any(|part| part == b"\r\n\r\n") {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(count) => raw.extend_from_slice(&chunk[..count]),
            }
        }
        let head = String::from_utf8_lossy(&raw).into_owned();
        seen.lock().unwrap().push(head.clone());
        let (status, body) = handler(&head);
        let reason = match status {
            200 => "OK",
            404 => "Not Found",
            429 => "Too Many Requests",
            500 => "Internal Server Error",
            _ => "Status",
        };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }

    fn body(
        duration: f64,
        synced: Option<&str>,
        plain: Option<&str>,
        instrumental: bool,
    ) -> String {
        json!({
            "id": 1,
            "trackName": "Invented Title",
            "artistName": "Invented Artist",
            "duration": duration,
            "instrumental": instrumental,
            "syncedLyrics": synced,
            "plainLyrics": plain,
        })
        .to_string()
    }

    fn query() -> LookupQuery<'static> {
        LookupQuery {
            title: "Invented Title",
            artist: "Invented Artist",
            album: None,
            duration_ms: 200_000,
        }
    }

    fn target(head: &str) -> &str {
        head.split_whitespace().nth(1).unwrap_or("")
    }

    #[test]
    fn finds_synced_lyrics() {
        let stub = Stub::new(|_| {
            (
                200,
                body(200.0, Some("[00:01.00] First invented line"), None, false),
            )
        });
        let client = Client::with_base_url(stub.base_url());
        let outcome = client.lookup(&query()).unwrap();
        assert_eq!(
            outcome,
            LookupOutcome::Found(LyricsMatch {
                synced: Some("[00:01.00] First invented line".to_owned()),
                plain: None,
                instrumental: false,
            })
        );
        let row = outcome.into_lyrics("folder/song.mp3|Invented Title", 1234);
        assert_eq!(
            row.synced.as_deref(),
            Some("[00:01.00] First invented line")
        );
        assert!(row.plain.is_none());
        assert!(!row.instrumental);
        assert!(row.found);
        assert_eq!(row.fetched_at, 1234);
        assert_eq!(row.source, "lrclib");
    }

    #[test]
    fn finds_plain_lyrics_only() {
        let stub = Stub::new(|_| (200, body(200.0, None, Some("Plain invented line"), false)));
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(
            client.lookup(&query()).unwrap(),
            LookupOutcome::Found(LyricsMatch {
                synced: None,
                plain: Some("Plain invented line".to_owned()),
                instrumental: false,
            })
        );
    }

    #[test]
    fn finds_instrumental_record() {
        let stub = Stub::new(|_| (200, body(200.0, None, None, true)));
        let client = Client::with_base_url(stub.base_url());
        let outcome = client.lookup(&query()).unwrap();
        assert_eq!(
            outcome,
            LookupOutcome::Found(LyricsMatch {
                synced: None,
                plain: None,
                instrumental: true,
            })
        );
        assert!(outcome.into_lyrics("key", 0).instrumental);
    }

    #[test]
    fn not_found_is_a_checked_miss() {
        let stub = Stub::new(|_| (404, "{}".to_owned()));
        let client = Client::with_base_url(stub.base_url());
        let outcome = client.lookup(&query()).unwrap();
        assert_eq!(outcome, LookupOutcome::NotFound);
        let row = outcome.into_lyrics("key", 9);
        assert_eq!(row.track_key, "key");
        assert!(row.synced.is_none() && row.plain.is_none());
        assert!(!row.instrumental);
        assert!(!row.found);
        assert_eq!(row.source, "lrclib");
        assert_eq!(stub.requests().len(), 2);
    }

    #[test]
    fn malformed_json_is_an_error() {
        let stub = Stub::new(|_| (200, "{not json".to_owned()));
        let client = Client::with_base_url(stub.base_url());
        assert!(matches!(client.lookup(&query()), Err(LrclibError::Json(_))));

        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (404, "{}".to_owned())
            } else {
                (200, "{not json".to_owned())
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert!(matches!(client.lookup(&query()), Err(LrclibError::Json(_))));
    }

    #[test]
    fn timeout_is_an_error() {
        let stub = Stub::silent();
        let client =
            Client::with_base_url(stub.base_url()).with_timeout(Duration::from_millis(150));
        assert!(matches!(
            client.lookup(&query()),
            Err(LrclibError::Request(_))
        ));
    }

    #[test]
    fn unexpected_status_is_an_error() {
        let stub = Stub::new(|_| (500, "{}".to_owned()));
        let client = Client::with_base_url(stub.base_url());
        assert!(matches!(
            client.lookup(&query()),
            Err(LrclibError::Status(500))
        ));
        assert_eq!(stub.requests().len(), 1);
    }

    #[test]
    fn falls_back_to_search_when_exact_has_no_match() {
        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (404, "{}".to_owned())
            } else {
                (
                    200,
                    format!(
                        "[{}]",
                        body(200.0, Some("[00:02.00] Second invented line"), None, false)
                    ),
                )
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(
            client.lookup(&query()).unwrap(),
            LookupOutcome::Found(LyricsMatch {
                synced: Some("[00:02.00] Second invented line".to_owned()),
                plain: None,
                instrumental: false,
            })
        );
        let requests = stub.requests();
        assert_eq!(requests.len(), 2);
        assert!(target(&requests[0]).starts_with("/api/get?"));
        assert!(target(&requests[1]).starts_with("/api/search?q="));
    }

    #[test]
    fn searches_when_exact_record_has_the_wrong_length() {
        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (
                    200,
                    body(400.0, Some("[00:08.00] Eighth invented line"), None, false),
                )
            } else {
                (
                    200,
                    format!(
                        "[{}]",
                        body(200.0, Some("[00:09.00] Ninth invented line"), None, false)
                    ),
                )
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(
            client.lookup(&query()).unwrap(),
            LookupOutcome::Found(LyricsMatch {
                synced: Some("[00:09.00] Ninth invented line".to_owned()),
                plain: None,
                instrumental: false,
            })
        );
        assert_eq!(stub.requests().len(), 2);
    }

    #[test]
    fn exact_query_and_user_agent_match_android() {
        let stub = Stub::new(|_| {
            (
                200,
                body(233.0, Some("[00:03.00] Third invented line"), None, false),
            )
        });
        let client = Client::with_base_url(stub.base_url());
        let song = LookupQuery {
            title: "Still Alive (Portal)",
            artist: "Ann & Bob, Carl",
            album: Some("Baldur's Gate 3 (Soundtrack)"),
            duration_ms: 233_900,
        };
        client.lookup(&song).unwrap();
        let requests = stub.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            target(&requests[0]),
            "/api/get?artist_name=Ann&track_name=Still%20Alive%20(Portal)&album_name=Baldur's%20Gate%203%20(Soundtrack)&duration=233"
        );
        let lower = requests[0].to_ascii_lowercase();
        assert!(lower.contains(&format!(
            "user-agent: {}",
            user_agent().to_ascii_lowercase()
        )));
        assert!(lower.contains("\r\nhost: "));
    }

    #[test]
    fn search_query_uses_title_and_first_artist() {
        let stub = Stub::new(|_| (404, "{}".to_owned()));
        let client = Client::with_base_url(stub.base_url());
        let song = LookupQuery {
            title: "Still Alive (Portal)",
            artist: "Ann & Bob, Carl",
            album: Some("Ignored Album"),
            duration_ms: 233_000,
        };
        client.lookup(&song).unwrap();
        let requests = stub.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(
            target(&requests[1]),
            "/api/search?q=Still%20Alive%20(Portal)%20Ann"
        );
    }

    #[test]
    fn matcher_rejects_other_songs_by_length_and_prefers_synced() {
        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (404, "{}".to_owned())
            } else {
                (
                    200,
                    format!(
                        "[{},{},{}]",
                        body(200.0, None, Some("Plain invented line"), false),
                        body(208.0, Some("[00:04.00] Fourth invented line"), None, false),
                        body(400.0, Some("[00:05.00] Fifth invented line"), None, false),
                    ),
                )
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(
            client.lookup(&query()).unwrap(),
            LookupOutcome::Found(LyricsMatch {
                synced: Some("[00:04.00] Fourth invented line".to_owned()),
                plain: None,
                instrumental: false,
            })
        );

        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (404, "{}".to_owned())
            } else {
                (
                    200,
                    format!(
                        "[{}]",
                        body(400.0, Some("[00:05.00] Fifth invented line"), None, false)
                    ),
                )
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(client.lookup(&query()).unwrap(), LookupOutcome::NotFound);

        let stub = Stub::new(|head| {
            if target(head).starts_with("/api/get?") {
                (404, "{}".to_owned())
            } else {
                (200, format!("[{}]", body(200.0, None, None, false)))
            }
        });
        let client = Client::with_base_url(stub.base_url());
        assert_eq!(client.lookup(&query()).unwrap(), LookupOutcome::NotFound);
    }

    #[test]
    fn bulk_reports_progress_and_gives_up_after_failures() {
        let stub = Stub::new(|head| {
            let path = target(head);
            if path.contains("track_name=broken") || path.contains("q=broken") {
                (500, "{}".to_owned())
            } else if path.contains("missing") {
                (404, "{}".to_owned())
            } else {
                (
                    200,
                    body(200.0, Some("[00:06.00] Sixth invented line"), None, false),
                )
            }
        });
        let client = Client::with_base_url(stub.base_url()).with_pacing(Duration::ZERO);
        let songs = [
            LookupQuery {
                title: "one",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "missing",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "two",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "broken1",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "broken2",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "broken3",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "broken4",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "broken5",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
            LookupQuery {
                title: "never",
                artist: "a",
                album: None,
                duration_ms: 200_000,
            },
        ];
        let mut reports = Vec::new();
        let final_progress =
            download_all(&client, &songs, || false, |progress| reports.push(progress));
        assert_eq!(reports.len(), MAX_FAILURES_IN_A_ROW + 4);
        assert_eq!(final_progress.done, 8);
        assert_eq!(final_progress.total, songs.len());
        assert_eq!(final_progress.found, 2);
        assert_eq!(final_progress.failed, MAX_FAILURES_IN_A_ROW);
        assert!(final_progress.gave_up);
        assert!(
            !stub
                .requests()
                .iter()
                .any(|head| target(head).contains("never"))
        );
    }

    #[test]
    fn bulk_stops_when_cancelled() {
        let stub = Stub::new(|_| {
            (
                200,
                body(200.0, Some("[00:07.00] Seventh invented line"), None, false),
            )
        });
        let client = Client::with_base_url(stub.base_url()).with_pacing(Duration::ZERO);
        let songs: Vec<_> = (0..5)
            .map(|n| LookupQuery {
                title: "song",
                artist: "artist",
                album: None,
                duration_ms: n as u64 * 1000 + 200_000,
            })
            .collect();
        let cancelled = AtomicBool::new(false);
        let mut reports = Vec::new();
        let final_progress = download_all(
            &client,
            &songs,
            || cancelled.load(Ordering::Relaxed),
            |progress| {
                reports.push(progress);
                if reports.len() == 2 {
                    cancelled.store(true, Ordering::Relaxed);
                }
            },
        );
        assert_eq!(reports.len(), 2);
        assert_eq!(final_progress.done, 2);
        assert_eq!(stub.requests().len(), 2);
    }
}
