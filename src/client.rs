//! A small HTTP client with one destination: the address of T3 Code. Plain http only to this computer, https to any other place.
//! No redirects, no proxy. On this computer it checks, before anything is sent, that the program on the other side runs as the same user,
//! where the system can tell. Over https the certificate says who it is, and there is no way to skip that.
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1::{self, SendRequest};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_rustls::rustls::{self, pki_types::ServerName, ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

const ANSWER: usize = 8 * 1024 * 1024;
/// A name can have several addresses. One that does not pick up leaves time for the next.
const PICK: Duration = Duration::from_secs(3);

/// Why an address is not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// http, to another computer: the token would travel in the open.
    Plain,
    Other,
}
/// A scheme, a host and a port, and nothing else. http is only for the loopback names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    https: bool,
    host: String,
    port: u16,
}
impl Origin {
    pub fn parse(s: &str) -> Option<Self> {
        Self::read(s).ok()
    }
    /// Reads an address a person typed. A path such as `/mcp` is allowed and dropped.
    pub fn read(s: &str) -> Result<Self, Bad> {
        let s = s.trim();
        let starts = |p: &str| s.get(..p.len()).filter(|x| x.eq_ignore_ascii_case(p)).map(|_| &s[p.len()..]);
        let (https, rest) = match (starts("https://"), starts("http://")) {
            (Some(rest), _) => (true, rest),
            (_, Some(rest)) => (false, rest),
            _ => return Err(Bad::Other),
        };
        let (host, port) = place(rest.split(['/', '?', '#']).next().unwrap_or("")).ok_or(Bad::Other)?;
        if !https && !LOCAL.contains(&host.as_str()) {
            return Err(Bad::Plain);
        }
        Ok(Self { https, host, port: port.unwrap_or(if https { 443 } else { 80 }) })
    }
    /// Plain http, which only goes to this computer.
    pub fn local(&self) -> bool {
        !self.https
    }
    /// The host, as the `Host` header and the certificate have it. A browser leaves out the usual port of https, and so do we.
    fn authority(&self) -> String {
        if self.https && self.port == 443 {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
    async fn addresses(&self) -> Vec<SocketAddr> {
        let (v4, v6) = (IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST));
        let ips = match self.host.as_str() {
            _ if self.https => {
                let name = self.host.trim_start_matches('[').trim_end_matches(']');
                return tokio::net::lookup_host((name, self.port)).await.map(|l| l.take(4).collect()).unwrap_or_default();
            }
            "localhost" => vec![v4, v6],
            "[::1]" => vec![v6],
            _ => vec![v4],
        };
        ips.into_iter().map(|ip| SocketAddr::new(ip, self.port)).collect()
    }
    /// The path of `url` when it lives at this origin.
    pub fn path_of<'a>(&self, url: &'a str) -> Option<&'a str> {
        let start = url.find("://")? + 3;
        let at = url[start..].find('/')? + start;
        let path = &url[at..];
        let clean = !path.contains('#') && path.bytes().all(|b| b.is_ascii_graphic());
        (clean && Origin::parse(&url[..at]).as_ref() == Some(self)).then_some(path)
    }
    /// Is `url` this origin, written with or without the last slash?
    pub fn is(&self, url: &str) -> bool {
        self.path_of(url) == Some("/") || self.path_of(&format!("{url}/")) == Some("/")
    }
}
const LOCAL: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
/// The host and the port of an address. The names are those a certificate can have: letters, numbers, dashes and dots.
fn place(s: &str) -> Option<(String, Option<u16>)> {
    let (name, port) = match s.strip_prefix('[') {
        Some(v6) => {
            let (n, p) = v6.split_once(']')?;
            (format!("[{}]", n.parse::<Ipv6Addr>().ok()?), p)
        }
        None => match s.find(':') {
            Some(i) => (s[..i].to_string(), &s[i..]),
            None => (s.to_string(), ""),
        },
    };
    let name = name.to_ascii_lowercase();
    let named = name.len() <= 253 && name.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)));
    if !named && !name.starts_with('[') {
        return None;
    }
    let port = match port.strip_prefix(':') {
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => Some(p.parse().ok().filter(|p| *p > 0)?),
        None if port.is_empty() => None,
        _ => return None,
    };
    Some((name, port))
}
impl std::fmt::Display for Origin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://{}", if self.https { "https" } else { "http" }, self.authority())
    }
}

pub struct Answer {
    pub status: u16,
    pub session: Option<String>,
    pub event_stream: bool,
    pub body: Bytes,
}
impl Answer {
    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }
}
/// Why there is no answer. Nothing about the request is kept, so nothing about it can end up in a log.
/// In order: the last one is the biggest news.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Silence {
    Down,
    /// Nobody proved to be ours in time: a slow program of ours, or somebody else's. Nothing was sent.
    Unproven,
    /// Another user of this computer answers there. Nothing was sent.
    Stranger,
    /// The certificate is not good for that address. Nothing was sent.
    Untrusted,
}
/// Who runs the program at the far end of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Ours,
    Stranger,
    /// The system did not say in time.
    Unproven,
    /// This system does not tell. The only one, besides `Ours`, that is let through.
    Untold,
}
/// Says who is at the far end of a connection (our side, their side).
pub type Owner = fn(SocketAddr, SocketAddr) -> Pin<Box<dyn Future<Output = Who> + Send>>;

struct Wire {
    send: SendRequest<Full<Bytes>>,
    task: JoinHandle<()>,
}
impl Drop for Wire {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Wire {
    async fn ask(&mut self, r: Request<Full<Bytes>>) -> Option<Answer> {
        self.send.ready().await.ok()?;
        let r = self.send.send_request(r).await.ok()?;
        let head = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).map(String::from);
        let (status, session) = (r.status().as_u16(), head("mcp-session-id"));
        let event_stream = head("content-type").is_some_and(|t| t.starts_with("text/event-stream"));
        let body = Limited::new(r.into_body(), ANSWER).collect().await.ok()?.to_bytes();
        Some(Answer { status, session, event_stream, body })
    }
}
async fn wire(s: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) -> Result<Wire, Silence> {
    let (send, conn) = http1::handshake(TokioIo::new(s)).await.map_err(|_| Silence::Down)?;
    let task = tokio::spawn(async move { drop(conn.await) });
    Ok(Wire { send, task })
}
/// TLS 1.2 or 1.3, with the certificates this computer trusts. The name and the dates are always checked.
async fn shake_hands(host: &str, s: TcpStream) -> Result<tokio_rustls::client::TlsStream<TcpStream>, Silence> {
    let name = ServerName::try_from(host.trim_start_matches('[').trim_end_matches(']').to_string()).map_err(|_| Silence::Down)?;
    TlsConnector::from(trust().await?).connect(name, s).await.map_err(|e| {
        let why = e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>());
        if matches!(why, Some(rustls::Error::InvalidCertificate(_))) {
            Silence::Untrusted
        } else {
            Silence::Down
        }
    })
}
/// Reading what the system trusts takes a moment, so it happens once, and only for whoever uses https.
async fn trust() -> Result<Arc<ClientConfig>, Silence> {
    static KEPT: Mutex<Option<Arc<ClientConfig>>> = Mutex::new(None);
    if let Some(c) = &*crate::util::lock(&KEPT) {
        return Ok(c.clone());
    }
    let found = tokio::task::spawn_blocking(rustls_native_certs::load_native_certs).await.map_err(|_| Silence::Down)?;
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(found.certs);
    if roots.is_empty() {
        crate::err!("this computer has no list of trusted certificates, so no https address can be used");
        return Err(Silence::Untrusted);
    }
    let versions = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions().map_err(|_| Silence::Down)?;
    let c = Arc::new(versions.with_root_certificates(roots).with_no_client_auth());
    *crate::util::lock(&KEPT) = Some(c.clone());
    Ok(c)
}
/// One connection, kept between requests. Who is on the other side is checked when it opens, before a single byte leaves,
/// and stays true for as long as it lasts: a port can change hands, a connection cannot.
pub struct Line {
    to: Origin,
    owner: Owner,
    wire: Option<Wire>,
    /// Time spent opening connections. On macOS, asking who is on the other side may take seconds, and none of that is work for T3 Code.
    pub opening: Duration,
}
impl Line {
    pub fn new(to: &Origin, owner: Owner) -> Self {
        Self { to: to.clone(), owner, wire: None, opening: Duration::ZERO }
    }
    async fn open(&self) -> Result<Wire, Silence> {
        for a in self.to.addresses().await {
            let Ok(Ok(s)) = tokio::time::timeout(PICK, TcpStream::connect(a)).await else { continue };
            if self.to.https {
                return wire(shake_hands(&self.to.host, s).await?).await;
            }
            let (Ok(ours), Ok(theirs)) = (s.local_addr(), s.peer_addr()) else { continue };
            match (self.owner)(ours, theirs).await {
                Who::Ours | Who::Untold => {}
                Who::Unproven => return Err(Silence::Unproven),
                Who::Stranger => return Err(Silence::Stranger),
            }
            return wire(s).await;
        }
        Err(Silence::Down)
    }
    pub async fn call(&mut self, method: Method, path: &str, headers: &[(&str, &str)], body: String, limit: Duration) -> Result<Answer, Silence> {
        let body = Bytes::from(body);
        let request = || {
            let mut r = Request::builder().method(method.clone()).uri(path).header("host", self.to.authority());
            for (k, v) in headers {
                r = r.header(*k, *v);
            }
            r.body(Full::new(body.clone())).map_err(|_| Silence::Down)
        };
        let (first, again) = (request()?, request()?);
        // Taken out while in use: an answer cut short never leaves a half-read connection behind.
        let kept = self.wire.take().filter(|w| !w.send.is_closed());
        let done = tokio::time::timeout(limit, async {
            if let Some(mut w) = kept {
                if let Some(a) = w.ask(first).await {
                    return Ok((w, a));
                }
                // It had been closed from the other side while it rested.
            }
            let began = tokio::time::Instant::now();
            let opened = self.open().await;
            self.opening += began.elapsed();
            let mut w = opened?;
            let a = w.ask(again).await.ok_or(Silence::Down)?;
            Ok((w, a))
        })
        .await
        .unwrap_or(Err(Silence::Down));
        done.map(|(w, a)| {
            self.wire = Some(w);
            a
        })
    }
}

pub fn owner(ours: SocketAddr, theirs: SocketAddr) -> Pin<Box<dyn Future<Output = Who> + Send>> {
    Box::pin(same_user(ours, theirs))
}
/// How long whoever answers has to pick our connection up. Until then the system cannot say whose it is.
const PICK_UP: Duration = Duration::from_secs(1);
async fn same_user(ours: SocketAddr, theirs: SocketAddr) -> Who {
    let began = tokio::time::Instant::now();
    loop {
        let said = look(ours, theirs).await;
        if matches!(said, Who::Ours | Who::Untold) || began.elapsed() >= PICK_UP {
            return said;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
#[cfg(target_os = "linux")]
async fn look(ours: SocketAddr, theirs: SocketAddr) -> Who {
    let mut table = match tokio::fs::read_to_string("/proc/net/tcp").await {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Who::Untold,
        Err(_) => return Who::Unproven,
    };
    table += &tokio::fs::read_to_string("/proc/net/tcp6").await.unwrap_or_default();
    from_proc(&table, ours, theirs)
}
/// `lsof` ships with macOS. It shows a normal user only their own programs, so here a stranger is never more than unproven.
#[cfg(target_os = "macos")]
async fn look(ours: SocketAddr, theirs: SocketAddr) -> Who {
    let mut c = tokio::process::Command::new("/usr/sbin/lsof");
    c.args(["-nP", &format!("-iTCP:{}", theirs.port()), "-FpunT"]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(2), c.output()).await;
    let ours = out.is_ok_and(|o| o.is_ok_and(|o| from_lsof(&String::from_utf8_lossy(&o.stdout), std::process::id(), ours, theirs)));
    if ours {
        Who::Ours
    } else {
        Who::Unproven
    }
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
async fn look(_: SocketAddr, _: SocketAddr) -> Who {
    Who::Untold
}
/// Who holds the far end of this very connection? Who listens at the port says nothing: a listener may have
/// arrived after somebody else took the connection.
#[cfg(any(target_os = "linux", test))]
fn from_proc(table: &str, ours: SocketAddr, theirs: SocketAddr) -> Who {
    // Each group of 8 hex digits is one 32-bit word, printed in the byte order of the machine.
    let address = |s: &str| -> Option<SocketAddr> {
        let (ip, port) = s.split_once(':')?;
        let words = (0..ip.len()).step_by(8).map(|i| u32::from_str_radix(ip.get(i..i + 8)?, 16).ok()).collect::<Option<Vec<_>>>()?;
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_ne_bytes).collect();
        let ip = match <[u8; 4]>::try_from(bytes.as_slice()) {
            Ok(v4) => IpAddr::from(v4),
            Err(_) => IpAddr::from(<[u8; 16]>::try_from(bytes.as_slice()).ok()?).to_canonical(),
        };
        Some(SocketAddr::new(ip, u16::from_str_radix(port, 16).ok()?))
    };
    let owner = |here: SocketAddr, there: SocketAddr| {
        table.lines().find_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let this = address(f.get(1)?)? == here && address(f.get(2)?)? == there && *f.get(3)? == "01";
            // Until a program accepts it, a connection has inode 0, and user 0 whoever it is for.
            (this && *f.get(9)? != "0").then(|| f[7])
        })
    };
    match (owner(ours, theirs), owner(theirs, ours)) {
        (Some(me), Some(them)) if me == them => Who::Ours,
        (Some(_), Some(_)) => Who::Stranger,
        _ => Who::Unproven,
    }
}
/// Reads `lsof -FpunT`: one field per line, `p` and `u` for a program, then `n` and `TST=` for each of its connections.
#[cfg(any(target_os = "macos", test))]
fn from_lsof(out: &str, pid: u32, ours: SocketAddr, theirs: SocketAddr) -> bool {
    let (mut p, mut u, mut name) = ("", "", "");
    let mut rows = vec![];
    for l in out.lines() {
        match l.split_at_checked(1) {
            Some(("p", v)) => p = v,
            Some(("u", v)) => u = v,
            Some(("n", v)) => name = v,
            _ if l.starts_with("TST=") => rows.push((p, u, name, &l[4..])),
            _ => {}
        }
    }
    let me = rows.iter().find(|r| r.0 == pid.to_string() && r.2 == format!("{ours}->{theirs}")).map(|r| r.1);
    // Only the other end of this very connection proves anything, and it shows up once a program accepts it.
    me.is_some_and(|me| rows.iter().any(|r| r.1 == me && r.2 == format!("{theirs}->{ours}") && r.3 == "ESTABLISHED"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn http_stays_here_and_https_goes_anywhere() {
        for (s, want) in [
            ("http://localhost:3773", "http://localhost:3773"),
            (" http://127.0.0.1:3773/mcp ", "http://127.0.0.1:3773"),
            ("HTTP://LocalHost:1", "http://localhost:1"),
            ("http://[::1]:9/", "http://[::1]:9"),
            ("https://t3.example.com/mcp", "https://t3.example.com"),
            ("HTTPS://T3.Example.com:443/mcp/", "https://t3.example.com"),
            ("https://t3.example.com:8443", "https://t3.example.com:8443"),
            ("https://localhost:3773", "https://localhost:3773"),
            ("https://192.0.2.7", "https://192.0.2.7"),
            ("https://[2001:DB8::1]/mcp", "https://[2001:db8::1]"),
        ] {
            let o = Origin::parse(s).unwrap();
            assert_eq!((o.to_string().as_str(), o.local()), (want, want.starts_with("http:")));
        }
        for s in ["http://example.com", "http://localhost.example.com:3773", "http://127.0.0.2:1", "http://0.0.0.0:1", "http://192.0.2.7:3773/mcp"] {
            assert_eq!(Origin::read(s), Err(Bad::Plain), "{s}");
        }
        for s in [
            "https://",
            "https://t3.example.com@evil.example",
            "https://t3..example.com",
            "https://t3.example.com.",
            "https://-t3.example.com",
            "https://t3.example.com:0",
            "https://exämple.com",
            "https://a b",
            "https://t3.example.com%2f.evil.example",
            "https://[::1",
            "http://localhost@example.com",
            // In two parts, so secret scanners do not take the port for a password.
            concat!("http://127.0.0.1:3773", "@example.com/"),
            "http://localhost:",
            "http://localhost:x",
            "http://localhost:0",
            "http://localhost:99999",
            "http://[::1",
            "http://[::1]x",
            "localhost:3773",
            "http://localhost\\@example.com",
            "file:///x",
            "é",
            "",
        ] {
            assert_eq!(Origin::read(s), Err(Bad::Other), "{s}");
        }
    }
    #[test]
    fn endpoints_stay_at_the_origin() {
        let o = Origin::parse("http://localhost:3773").unwrap();
        assert_eq!(o.path_of("http://localhost:3773/oauth/token"), Some("/oauth/token"));
        for u in ["http://localhost:3774/x", "http://127.0.0.1:3773/x", "https://localhost:3773/x", "http://example.com/x", "http://localhost:3773", "http://localhost:3773/a b", "x"] {
            assert_eq!(o.path_of(u), None, "{u}");
        }
        let o = Origin::parse("https://t3.example.com").unwrap();
        assert_eq!((o.path_of("https://t3.example.com/mcp"), o.path_of("https://T3.example.com:443/mcp")), (Some("/mcp"), Some("/mcp")));
        for u in [
            "http://t3.example.com/mcp",
            "https://t3.example.com:8443/mcp",
            "https://t3.example.com.evil.example/mcp",
            "https://t3.example.com@evil.example/mcp",
            "https://evil.example/https://t3.example.com/mcp",
            "//t3.example.com/mcp",
            "/mcp",
        ] {
            assert_eq!(o.path_of(u), None, "{u}");
        }
        assert!(o.is("https://t3.example.com") && o.is("https://t3.example.com/") && !o.is("https://t3.example.com/x") && !o.is("http://t3.example.com"));
    }
    fn at(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }
    #[test]
    fn linux_says_who_answers() {
        // The kernel prints addresses in the byte order of the machine.
        let hex = |a: SocketAddr| {
            let words: Vec<u8> = match a.ip() {
                IpAddr::V4(v) => v.octets().to_vec(),
                IpAddr::V6(v) => v.octets().to_vec(),
            };
            words.chunks(4).map(|w| format!("{:08X}", u32::from_ne_bytes(w.try_into().unwrap()))).collect::<String>() + &format!(":{:04X}", a.port())
        };
        let row = |a: &str, b: &str, st: &str, uid: u32, inode: u32| format!("   0: {} {} {st} 00000000:00000000 00:00000000 00000000  {uid}        0 {inode} 1 0 100 0 0 10 0\n", hex(at(a)), hex(at(b)));
        let head = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
        let (ours, t3) = ("127.0.0.1:50000", "127.0.0.1:3773");
        let me = |uid| row(ours, t3, "01", uid, 7);
        let says = |rows: &[String]| from_proc(&(head.to_string() + &rows.concat()), at(ours), at(t3));
        let listens = |uid| row(t3, "0.0.0.0:0", "0A", uid, 8);
        assert_eq!(says(&[me(1000), row(t3, ours, "01", 1000, 9)]), Who::Ours);
        assert_eq!(says(&[me(1000), row("[::ffff:127.0.0.1]:3773", "[::ffff:127.0.0.1]:50000", "01", 1000, 9)]), Who::Ours);
        assert_eq!(says(&[me(1000), row(t3, ours, "01", 1001, 9)]), Who::Stranger);
        // The race: a stranger took the connection, and only then our own T3 Code began to listen.
        assert_eq!(says(&[me(1000), listens(1000), row(t3, ours, "01", 1001, 9)]), Who::Stranger);
        assert_eq!(says(&[me(1000), listens(1000)]), Who::Unproven, "a listener alone proves nothing");
        // Not accepted yet: user 0 is not the administrator, not even when we are.
        for uid in [1000, 0] {
            assert_eq!(says(&[me(uid), row(t3, ours, "01", 0, 0)]), Who::Unproven);
        }
        assert_eq!(says(&[me(0), row(t3, ours, "01", 0, 9)]), Who::Ours);
        // Closing, another connection, and a table without us prove nothing.
        for rows in [vec![me(1000), row(t3, ours, "08", 1000, 9)], vec![me(1000), row(t3, "127.0.0.1:50001", "01", 1000, 9)], vec![], vec![row(t3, ours, "01", 1000, 9)]] {
            assert_eq!(says(&rows), Who::Unproven, "{rows:?}");
        }
    }
    #[test]
    fn macos_says_who_answers() {
        let (ours, t3) = ("127.0.0.1:50000", "127.0.0.1:3773");
        let row = |name: &str, st: &str| format!("f12\nn{name}\nTST={st}\nTQR=0\nTQS=0\n");
        let me = format!("p7\nu501\n{}", row("127.0.0.1:50000->127.0.0.1:3773", "ESTABLISHED"));
        let says = |more: &str| from_lsof(&(me.clone() + more), 7, at(ours), at(t3));
        let (far, listens) = (row("127.0.0.1:3773->127.0.0.1:50000", "ESTABLISHED"), row(t3, "LISTEN"));
        assert!(says(&format!("p8\nu501\n{far}")) && says(&format!("p8\nu501\n{}{far}", row("*:3773", "LISTEN"))));
        // Someone else's program is simply not there.
        assert!(!says("") && !says(&format!("p8\nu502\n{far}")));
        // The race: a stranger took the connection, and only then our own T3 Code began to listen.
        assert!(!says(&format!("p8\nu501\n{listens}")) && !says(&format!("p8\nu501\n{listens}p9\nu502\n{far}")));
        assert!(!says(&format!("p8\nu501\n{listens}{}", row("127.0.0.1:3773->127.0.0.1:50001", "ESTABLISHED"))), "another connection");
        assert!(!says(&format!("p8\nu501\n{}", row("127.0.0.1:3773->127.0.0.1:50000", "CLOSE_WAIT"))));
        assert!(!from_lsof("", 7, at(ours), at(t3)) && !from_lsof(&(me.clone() + "p8\nu501\n" + &far), 9, at(ours), at(t3)));
    }
}
