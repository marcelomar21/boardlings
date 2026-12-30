use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

/// `println!`, for a reader that may leave early: `boardlings status | head -1`. The work goes on, only the text is lost.
/// Any other error, such as a full disk, is remembered for `lost`.
#[macro_export]
macro_rules! out {
    ($($t:tt)*) => { $crate::util::print(&format!($($t)*)) };
}
/// `eprintln!`, in the same way.
#[macro_export]
macro_rules! err {
    ($($t:tt)*) => { $crate::util::complain(&format!($($t)*)) };
}
pub fn print(line: &str) {
    written(writeln!(std::io::stdout(), "{line}"));
}
pub fn complain(line: &str) {
    written(writeln!(std::io::stderr(), "{line}"));
}
static LOST: AtomicBool = AtomicBool::new(false);
fn written(r: std::io::Result<()>) {
    if r.is_err_and(|e| e.kind() != std::io::ErrorKind::BrokenPipe) {
        LOST.store(true, Ordering::Relaxed);
    }
}
/// Some text did not reach a reader that was there. A command says so with its exit code; the board just keeps running.
pub fn lost() -> bool {
    LOST.load(Ordering::Relaxed)
}

/// Locks without giving up when another thread panicked while holding the lock.
pub fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn iso(seconds: i64) -> String {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH).format(&Rfc3339).unwrap_or_default()
}
pub fn now() -> String {
    let t = OffsetDateTime::now_utc();
    t.replace_nanosecond(t.millisecond() as u32 * 1_000_000).unwrap_or(t).format(&Rfc3339).unwrap_or_default()
}
pub fn now_s() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}
pub fn now_ms() -> i64 {
    (OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}
pub fn seconds_of(iso: &str) -> Option<i64> {
    OffsetDateTime::parse(iso, &Rfc3339).ok().map(|t| t.unix_timestamp())
}
/// A URL-safe secret with `bytes` bytes of entropy from the system.
pub fn random(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::getrandom(&mut b).expect("the system has no source of randomness");
    URL_SAFE_NO_PAD.encode(b)
}
pub fn new_id() -> String {
    const C: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("the system has no source of randomness");
    b.iter().map(|x| C[*x as usize % C.len()] as char).collect()
}
pub fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}
pub fn sha_b64(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(s.as_bytes()))
}
/// Cuts to `n` characters, with an ellipsis when something was left out.
pub fn clip(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.into();
    }
    s.chars().take(n - 1).collect::<String>().trim_end().to_string() + "…"
}
/// For searching: small letters, without the accents of the Latin ones.
pub fn plain(s: &str) -> String {
    const LETTERS: [(char, &str); 9] = [('a', "áàâãäå"), ('c', "ç"), ('e', "éèêë"), ('i', "íìîï"), ('n', "ñ"), ('o', "óòôõö"), ('u', "úùûü"), ('y', "ýÿ"), ('s', "š")];
    // An accent can also come as a character of its own, after the letter.
    s.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(|c| LETTERS.iter().find(|(_, all)| all.contains(c)).map_or(c, |l| l.0)).collect()
}
/// Percent-encodes everything but the unreserved characters.
pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
}
/// A link the page may put in an `href`: http or https, with a host. Anything else (`javascript:`, `data:`) is dropped.
pub fn web_link(u: &str) -> Option<String> {
    let u = u.trim();
    let lower = u.get(..8.min(u.len()))?.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &u[8..]
    } else if lower.starts_with("http://") {
        &u[7..]
    } else {
        return None;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let bad = u.len() > 2000 || host.is_empty() || host.contains('@') || u.chars().any(|c| c.is_whitespace() || c.is_control() || "\"<>\\`".contains(c));
    (!bad).then(|| u.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_web_links_survive() {
        for ok in ["https://example.com/a?b=c#d", "http://localhost:3773/x", "HTTPS://example.com"] {
            assert!(web_link(ok).is_some(), "{ok}");
        }
        for bad in ["javascript:alert(1)", " JavaScript:alert(1)", "data:text/html,x", "//example.com", "https://", "https:///x", "https://a b", "https://me@evil.example", "https://x/\"onload=", "file:///etc/passwd", "é", ""] {
            assert!(web_link(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn clips_by_character() {
        assert_eq!(clip("  ação  ", 10), "ação");
        assert_eq!(clip("ééééé", 3), "éé…");
    }
    #[test]
    fn encodes_forms() {
        assert_eq!(form(&[("a", "b c&d=é")]), "a=b%20c%26d%3D%C3%A9");
    }
}
