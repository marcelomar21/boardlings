//! Entering with an account, over OpenID Connect: any provider that follows the standard. The board asks with a code, PKCE, a state and a
//! nonce, and checks all of the answer by itself: who signed it, for whom, until when, and that the email address is verified. What this
//! account may open is not here: that is the list in `people.rs`.
use crate::access::SESSION_DAYS;
use crate::client::{Answer, Line, Origin, Owner};
use crate::http::{aside, App, Input, Sees};
use crate::people::{By, Opened, Person};
use crate::said::Entry;
use crate::store::{Fail, Res};
use crate::util;
use aws_lc_rs::{hmac, signature};
use axum::body::Body;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Semaphore};

/// Where a browser starts, and where the provider sends it back to. The second one is what the person registers at the provider.
pub const START: &str = "/signin";
pub const BACK: &str = "/signin/back";
pub const SECRET: &str = "BOARDLINGS_CLIENT_SECRET";
/// The browser that started is the only one that can finish. `__Host-`: neither plain http nor a neighbor's name can put this cookie there.
const COOKIE: &str = "__Host-boardlings_signin";
const MINUTES: i64 = 10;
const WAIT: Duration = Duration::from_secs(10);
/// How long the addresses and the keys of the provider are good for. A key that is not there is looked for again at once.
const FRESH: Duration = Duration::from_secs(3600);
/// A provider that did not answer is left alone for a moment.
const REST: Duration = Duration::from_secs(3);
/// Answers checked with the provider at the same time, and how long the next ones wait. Whoever is inside does not depend on any of this.
const AT_ONCE: usize = 4;
const IN_LINE: Duration = Duration::from_secs(8);
const PLACES: usize = 32;
/// How far ahead the clock of the provider may be.
const AHEAD: i64 = 300;

/// Not `Debug`: the secret must not end up in a log.
pub struct Config {
    /// The address of the provider, as its documents write it: `https://accounts.example.com`.
    pub issuer: String,
    pub client: String,
    pub secret: String,
    /// The name of the board, made by `http::public_host`. The way back is built with it, never with what a request says.
    pub public: String,
    pub owner: Owner,
}
type Door = (Origin, String);
#[derive(Clone)]
struct Provider {
    issuer: String,
    authorize: String,
    token: Door,
    keys_at: Door,
    keys: Vec<Value>,
    /// The secret goes in the header. Otherwise, in the form.
    basic: bool,
    /// What is asked for: the address, and the name where the provider knows how to give it.
    scope: &'static str,
}
#[derive(Default)]
struct Known {
    provider: Option<(Provider, Instant)>,
    silent: Option<Instant>,
}
pub struct SignIn {
    config: Config,
    document: Door,
    known: Mutex<Known>,
    asking: Semaphore,
    /// Places for whoever is signing in. They are not those of the board, nor those of the access key.
    pub places: Semaphore,
    /// Marks the cookies as ours. It is new each time the board starts: a sign-in that was half done then starts again.
    stamp: hmac::Key,
}
fn door(url: &str) -> Option<Door> {
    let o = Origin::parse(url)?;
    let path = o.path_of(url)?.to_string();
    Some((o, path))
}
fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

impl SignIn {
    /// `None`: the address of the provider is not one. https, or http on this computer, to try things out.
    pub fn new(config: Config) -> Option<Self> {
        if config.issuer.contains(['?', '#']) {
            return None;
        }
        let document = door(&format!("{}/.well-known/openid-configuration", config.issuer.trim().trim_end_matches('/')))?;
        let stamp = hmac::Key::new(hmac::HMAC_SHA256, util::random(32).as_bytes());
        Some(Self { config, document, known: Default::default(), asking: Semaphore::new(AT_ONCE), places: Semaphore::new(PLACES), stamp })
    }
    /// The name of the provider in the list of accounts. The slash at the end comes and goes with whoever writes it.
    fn provider_name(&self) -> &str {
        self.config.issuer.trim().trim_end_matches('/')
    }
    fn back(&self) -> String {
        format!("https://{}{BACK}", self.config.public)
    }
    async fn ask(&self, at: &Door, method: Method, headers: &[(&str, &str)], body: String) -> Result<Answer, Entry> {
        let mut line = Line::new(&at.0, self.config.owner);
        line.call(method, &at.1, headers, body, WAIT).await.map_err(|why| {
            crate::err!("the account provider did not answer at {}: {why:?}", at.0);
            Entry::Silent
        })
    }
    async fn read(&self, at: &Door) -> Result<Value, Entry> {
        let a = self.ask(at, Method::GET, &[("accept", "application/json")], String::new()).await?;
        a.json().filter(|v| a.status == 200 && v.is_object()).ok_or_else(|| {
            crate::err!("the account provider answered {} at {}{}", a.status, at.0, at.1);
            Entry::Silent
        })
    }
    async fn keys(&self, at: &Door) -> Result<Vec<Value>, Entry> {
        Ok(self.read(at).await?["keys"].as_array().cloned().unwrap_or_default())
    }
    async fn discover(&self) -> Result<Provider, Entry> {
        let d = self.read(&self.document).await?;
        let strange = |what: &str| {
            crate::err!("the account provider did not give a good {what}");
            Entry::Silent
        };
        let text = |k: &str| d[k].as_str().ok_or_else(|| strange(k));
        let issuer = text("issuer")?;
        if issuer.trim_end_matches('/') != self.provider_name() {
            return Err(strange("issuer: it is not the one given with --sign-in"));
        }
        let at = |k: &str| door(text(k)?).ok_or_else(|| strange(k));
        let authorize = text("authorization_endpoint")?;
        door(authorize).ok_or_else(|| strange("authorization_endpoint"))?;
        let ways = d["token_endpoint_auth_methods_supported"].as_array();
        // The standard says that a provider that does not tell takes the header.
        let basic = ways.is_none_or(|w| w.iter().any(|w| w == "client_secret_basic"));
        let named = d["scopes_supported"].as_array().is_none_or(|s| s.iter().any(|s| s == "profile"));
        let scope = if named { "openid email profile" } else { "openid email" };
        let keys_at = at("jwks_uri")?;
        let keys = self.keys(&keys_at).await?;
        Ok(Provider { issuer: issuer.into(), authorize: authorize.into(), token: at("token_endpoint")?, keys_at, keys, basic, scope })
    }
    /// The provider, as it described itself in the last hour. When it does not answer, an older description will do.
    async fn provider(&self) -> Result<Provider, Entry> {
        let mut k = self.known.lock().await;
        if let Some((p, _)) = k.provider.as_ref().filter(|p| p.1.elapsed() < FRESH) {
            return Ok(p.clone());
        }
        let resting = k.silent.is_some_and(|t| t.elapsed() < REST);
        let found = if resting { Err(Entry::Silent) } else { self.discover().await };
        match (found, &k.provider) {
            (Ok(p), _) => {
                *k = Known { provider: Some((p.clone(), Instant::now())), silent: None };
                Ok(p)
            }
            (Err(e), old) => {
                let old = old.as_ref().map(|p| p.0.clone());
                if !resting {
                    k.silent = Some(Instant::now());
                }
                old.ok_or(e)
            }
        }
    }
    /// The provider changes its keys from time to time, and signs with the new one before the hour is over.
    async fn new_keys(&self, p: &mut Provider) -> Result<(), Entry> {
        p.keys = self.keys(&p.keys_at).await?;
        if let Some((kept, _)) = &mut self.known.lock().await.provider {
            kept.keys = p.keys.clone();
        }
        Ok(())
    }

    /// Where to send the browser, and the cookie it has to bring back. Everything the end needs is in that cookie, so nobody can fill the
    /// memory of the board with sign-ins that never finish.
    async fn start(&self, choose: bool) -> Result<(String, String), Entry> {
        let p = self.provider().await?;
        let (state, nonce, verifier) = (util::random(24), util::random(24), util::random(48));
        let kept = format!("{}.{state}.{nonce}.{verifier}", util::now_s() + MINUTES * 60);
        let (back, challenge) = (self.back(), util::sha_b64(&verifier));
        let mut ask = vec![
            ("response_type", "code"),
            ("client_id", self.config.client.as_str()),
            ("redirect_uri", back.as_str()),
            ("scope", p.scope),
            ("state", state.as_str()),
            ("nonce", nonce.as_str()),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
        ];
        if choose {
            ask.push(("prompt", "select_account"));
        }
        let url = format!("{}{}{}", p.authorize, if p.authorize.contains('?') { '&' } else { '?' }, util::form(&ask));
        let mark = b64(hmac::sign(&self.stamp, kept.as_bytes()).as_ref());
        Ok((url, format!("{kept}.{mark}")))
    }
    /// The state, the nonce and the verifier, when the cookie is ours and still good.
    fn kept(&self, cookie: &str) -> Option<[String; 3]> {
        let (kept, mark) = cookie.rsplit_once('.')?;
        hmac::verify(&self.stamp, kept.as_bytes(), &URL_SAFE_NO_PAD.decode(mark).ok()?).ok()?;
        let mut parts = kept.split('.');
        let until: i64 = parts.next()?.parse().ok()?;
        let all = [parts.next()?.into(), parts.next()?.into(), parts.next()?.into()];
        (until > util::now_s()).then_some(all)
    }
    /// Whoever came back, once everything about the answer was checked.
    async fn finish(&self, cookie: Option<&str>, q: &HashMap<String, String>) -> Result<Came, Entry> {
        let [state, nonce, verifier] = cookie.and_then(|c| self.kept(c)).ok_or(Entry::OldLink)?;
        // Nothing is asked of the provider for an answer that this browser did not start.
        if q.get("state") != Some(&state) {
            return Err(Entry::OldLink);
        }
        if q.contains_key("error") {
            return Err(Entry::Denied);
        }
        let code = q.get("code").filter(|c| !c.is_empty()).ok_or(Entry::OldLink)?;
        let Ok(Ok(_place)) = tokio::time::timeout(IN_LINE, self.asking.acquire()).await else { return Err(Entry::Crowded) };
        let mut p = self.provider().await?;
        if q.get("iss").is_some_and(|i| *i != p.issuer) {
            crate::err!("a sign-in was refused: it came back from another provider");
            return Err(Entry::Refused);
        }
        let back = self.back();
        let (client, secret) = (self.config.client.as_str(), self.config.secret.as_str());
        let mut form = vec![("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", back.as_str()), ("code_verifier", verifier.as_str())];
        let pass = format!("Basic {}", STANDARD.encode(format!("{}:{}", util::encode(client), util::encode(secret))));
        let mut headers = vec![("accept", "application/json"), ("content-type", "application/x-www-form-urlencoded")];
        if p.basic {
            headers.push(("authorization", pass.as_str()));
        } else {
            form.extend([("client_id", client), ("client_secret", secret)]);
        }
        let a = self.ask(&p.token, Method::POST, &headers, util::form(&form)).await?;
        if a.status != 200 {
            // The name of the error helps whoever sets this up, and is one of a short list. Nothing else of the answer is repeated.
            let why = a.json().and_then(|v| v["error"].as_str().filter(|e| e.len() < 40 && e.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')).map(String::from));
            crate::err!("the account provider refused a sign-in: {} {}", a.status, why.unwrap_or_default());
            return Err(if a.status >= 500 { Entry::Silent } else { Entry::Refused });
        }
        let token = a.json().and_then(|v| v["id_token"].as_str().map(String::from)).unwrap_or_default();
        let mut said = check(&token, &p.keys, &p.issuer, client, &nonce, util::now_s());
        if said == Err(No::Key) {
            self.new_keys(&mut p).await?;
            said = check(&token, &p.keys, &p.issuer, client, &nonce, util::now_s());
        }
        said.map_err(|no| {
            crate::err!("a sign-in was refused: {}", no.why());
            if no == No::Unverified {
                Entry::Unverified
            } else {
                Entry::Refused
            }
        })
    }
}

/// Somebody the provider vouches for.
#[derive(Debug, PartialEq)]
pub struct Came {
    pub email: String,
    /// The `sub`. See `Access::open_session`.
    pub account: String,
    pub name: Option<String>,
}
/// Why an id token is not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    Shape,
    Algorithm,
    /// None of the keys we have fits.
    Key,
    Signature,
    Issuer,
    Audience,
    Expired,
    Early,
    Nonce,
    Unverified,
    Email,
    Subject,
}
impl No {
    fn why(self) -> &'static str {
        match self {
            Self::Shape => "the id token is malformed",
            Self::Algorithm => "the id token is signed in a way that is not accepted",
            Self::Key => "the provider does not publish the key that signed the id token",
            Self::Signature => "the signature of the id token is wrong",
            Self::Issuer => "the id token is from another provider",
            Self::Audience => "the id token is for another program",
            Self::Expired => "the id token has expired",
            Self::Early => "the id token is from the future; is the clock of this computer right?",
            Self::Nonce => "the id token belongs to another sign-in",
            Self::Unverified => "the provider does not say that the email address is verified",
            Self::Email => "the id token has no email address",
            Self::Subject => "the id token does not say which account it is about",
        }
    }
}
/// Does this key sign this way, and did it sign this? `None`: it is a key for something else.
fn signed(key: &Value, alg: &str, text: &[u8], signature: &[u8]) -> Option<bool> {
    let says = |k: &str, want: &str| key[k].is_null() || key[k] == want;
    if !says("use", "sig") || !says("alg", alg) {
        return None;
    }
    let number = |k: &str| {
        let b = URL_SAFE_NO_PAD.decode(key[k].as_str()?.trim_end_matches('=')).ok()?;
        let zeros = b.iter().take_while(|x| **x == 0).count();
        Some(b[zeros..].to_vec())
    };
    let rsa = match alg {
        "RS256" => &signature::RSA_PKCS1_2048_8192_SHA256,
        "RS384" => &signature::RSA_PKCS1_2048_8192_SHA384,
        "RS512" => &signature::RSA_PKCS1_2048_8192_SHA512,
        "PS256" => &signature::RSA_PSS_2048_8192_SHA256,
        "ES256" if key["kty"] == "EC" && key["crv"] == "P-256" => {
            let coordinate = |k: &str| URL_SAFE_NO_PAD.decode(key[k].as_str()?).ok().filter(|b| b.len() == 32);
            let point = [vec![4], coordinate("x")?, coordinate("y")?].concat();
            return Some(signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, point).verify(text, signature).is_ok());
        }
        _ => return None,
    };
    if key["kty"] != "RSA" {
        return None;
    }
    Some(signature::RsaPublicKeyComponents { n: number("n")?, e: number("e")? }.verify(rsa, text, signature).is_ok())
}
/// Checks an id token as the standard asks, and gives whoever it is about. The signature comes first: nothing else is believed before.
pub fn check(token: &str, keys: &[Value], issuer: &str, client: &str, nonce: &str, now: i64) -> Result<Came, No> {
    let part = |s: &str| URL_SAFE_NO_PAD.decode(s).ok();
    let object = |s: &str| part(s).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(Value::is_object).ok_or(No::Shape);
    let (text, mark) = token.rsplit_once('.').ok_or(No::Shape)?;
    let (head, body) = text.split_once('.').ok_or(No::Shape)?;
    let (head, mark) = (object(head)?, part(mark).ok_or(No::Shape)?);
    // `none` and the ones with a shared secret are not here, and `crit` asks for rules that we do not know.
    let alg = head["alg"].as_str().filter(|a| ["RS256", "RS384", "RS512", "PS256", "ES256"].contains(a)).ok_or(No::Algorithm)?;
    if !head["crit"].is_null() {
        return Err(No::Algorithm);
    }
    let named = keys.iter().filter(|k| head["kid"].is_null() || k["kid"] == head["kid"]);
    let tried: Vec<bool> = named.filter_map(|k| signed(k, alg, text.as_bytes(), &mark)).collect();
    if tried.is_empty() {
        return Err(No::Key);
    }
    if !tried.contains(&true) {
        // Without a name on the token, the key may be one that we have not seen yet.
        return Err(if head["kid"].is_null() { No::Key } else { No::Signature });
    }
    let c = object(body)?;
    if c["iss"] != issuer {
        return Err(No::Issuer);
    }
    // Only for us: a token that others may use too could have come from one of them.
    let ours = match &c["aud"] {
        Value::Array(a) => !a.is_empty() && a.iter().all(|a| a == client),
        a => a == client,
    };
    if !ours || (!c["azp"].is_null() && c["azp"] != client) {
        return Err(No::Audience);
    }
    let time = |k: &str| c[k].as_f64().map(|t| t as i64);
    if time("exp").ok_or(No::Shape)? <= now {
        return Err(No::Expired);
    }
    if time("iat").ok_or(No::Shape)? > now + AHEAD || time("nbf").is_some_and(|t| t > now + AHEAD) {
        return Err(No::Early);
    }
    if c["nonce"] != nonce {
        return Err(No::Nonce);
    }
    let email = c["email"].as_str().and_then(crate::people::address).ok_or(No::Email)?;
    if c["email_verified"] != true {
        return Err(No::Unverified);
    }
    // The standard asks for one, of up to 255 characters.
    let account = c["sub"].as_str().filter(|s| !s.trim().is_empty() && s.len() <= 255).ok_or(No::Subject)?;
    Ok(Came { email, account: account.into(), name: c["name"].as_str().map(String::from) })
}

/// The secret of the client, from a file or from the environment: never on the command line, where every user of the computer can read it.
pub fn secret(file: Option<&PathBuf>) -> Result<String, String> {
    let s = match file {
        Some(f) => {
            let s = std::fs::read_to_string(f).map_err(|e| format!("Could not read {}: {e}", f.display()))?;
            if let Some(warning) = too_open(f) {
                crate::err!("{warning}");
            }
            s
        }
        None => std::env::var(SECRET).unwrap_or_default(),
    };
    let s = s.trim();
    if s.is_empty() {
        return Err(format!("--sign-in needs the secret your provider gave you. Put it in a file and use --client-secret-file <file>, or in the variable {SECRET}."));
    }
    Ok(s.into())
}

/// Says so when other users of the computer can read the secret, or a group can change it. A group may read it: that is how a service gets it.
#[cfg(unix)]
fn too_open(f: &std::path::Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = f.metadata().ok()?.permissions().mode() & 0o777;
    (mode & 0o027 != 0).then(|| format!("Warning: other users of this computer can read or change {} (its mode is {mode:03o}). Close it with: chmod 600 {}", f.display(), f.display()))
}
/// Windows has no mode, and a file there gets the rights of its folder.
#[cfg(not(unix))]
fn too_open(_: &std::path::Path) -> Option<String> {
    None
}

// ---- the doors ----
pub(crate) fn no_door() -> Fail {
    Fail(404, "not_found", "This board does not open with an account.".into())
}
fn set(r: &mut Response, value: &str, seconds: i64) {
    // Lax: the provider sends the browser back from another site, and this cookie has to come along.
    if let Ok(v) = HeaderValue::from_str(&format!("{COOKIE}={value}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age={seconds}")) {
        r.headers_mut().append(header::SET_COOKIE, v);
    }
}
fn at_home(a: &App, h: &HeaderMap) -> bool {
    let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    a.hosts.public.as_ref().is_some_and(|p| p.eq_ignore_ascii_case(host))
}
pub(crate) async fn start(State(a): State<Arc<App>>, h: HeaderMap, Input(b): Input) -> Response {
    let Some(s) = &a.signin else { return no_door().into_response() };
    // The way back only works at the name of the board, so that is where the sign-in has to begin.
    if !at_home(&a, &h) {
        return Json(json!({ "url": format!("https://{}/enter", s.config.public) })).into_response();
    }
    match s.start(b["choose"] == true).await {
        Ok((url, cookie)) => {
            let mut r = Json(json!({ "url": url })).into_response();
            set(&mut r, &cookie, MINUTES * 60);
            r
        }
        Err(e) => Fail(e.status(), e.code(), e.sentence().into()).into_response(),
    }
}
pub(crate) async fn back(State(a): State<Arc<App>>, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(s) = a.signin.as_ref().filter(|_| at_home(&a, &h)) else { return no_door().into_response() };
    let cookies = h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'));
    let cookie = cookies.filter_map(|p| p.trim().split_once('=')).find(|c| c.0 == COOKIE).map(|c| c.1);
    let done = match s.finish(cookie, &q).await {
        Ok(c) => match a.access.open_session(&c.email, s.provider_name(), &c.account, c.name.as_deref()) {
            Ok(Opened::In(session)) => Ok(session),
            Ok(Opened::NotListed) => Err(Entry::NotListed),
            Ok(Opened::OtherAccount) => Err(Entry::OtherAccount),
            Err(_) => Err(Entry::Failed),
        },
        Err(e) => Err(e),
    };
    let said = done.as_ref().err().copied().unwrap_or(Entry::Welcome);
    // Always to the board, and never to a place that came with the request. It is this page that goes there, and not a redirection: the
    // browser would still see the other site behind it, and would keep the session, which is Strict, to itself.
    let (title, key, go, (go_key, go_text)) = match done {
        Ok(_) => ("Welcome", "inWelcome", "/", ("inOpen", "Open the board")),
        Err(_) => ("You are not in", "inNot", "/enter#other", ("inAgain", "Try again")),
    };
    let (code, text) = (said.code(), said.sentence());
    let page = format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title} · Boardlings</title><link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\"><link rel=\"stylesheet\" href=\"/base.css\"><link rel=\"stylesheet\" href=\"/enter.css\"><script type=\"module\" src=\"/back.js\" blocking=\"render\"></script><main><h1 data-t=\"{key}\">{title}</h1><p data-t=\"in_{code}\">{text}</p><p class=\"after\"><a class=\"button strong\" href=\"{go}\" data-t=\"{go_key}\">{go_text}</a></p></main></html>");
    let status = StatusCode::from_u16(said.status()).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
    let mut r = (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], Body::from(page)).into_response();
    if let Ok(session) = done {
        r.headers_mut().insert(header::REFRESH, HeaderValue::from_static("0;url=/"));
        a.set_cookie(&mut r, &session, SESSION_DAYS * 86400);
    }
    // Good for one try, whatever came of it.
    set(&mut r, "", 0);
    r
}

// ---- the list, for the owners ----
async fn list(a: &App, sees: &Sees) -> Res<Json<Value>> {
    let (settlers, known) = (a.settlers()?, a.names().await?);
    let told = |p: Person| {
        let name = known.get(&p.id).and_then(|k| k.name.as_ref()).unwrap_or(&p.name);
        let mut v = json!({ "email": p.email, "name": name, "role": p.role(), "t3": p.t3, "spaces": p.spaces, "created": p.created, "linked": p.linked });
        if !p.owner {
            // Only where they get in.
            v["settles"] = json!(settlers.get(&p.email).into_iter().flatten().filter(|s| p.spaces.contains(s)).collect::<Vec<_>>());
        }
        v
    };
    let all: Vec<Value> = a.access.people()?.into_iter().map(told).collect();
    Ok(Json(json!({ "people": all, "me": sees.person.as_ref().map(|p| &p.email), "signIn": a.signin.is_some() })))
}
/// Whoever asks on the board. An owner until the last moment: `people.rs` looks again in the step that writes.
fn by(sees: &Sees) -> By<'_> {
    By::Board(sees.person.as_ref().map(|p| p.email.as_str()))
}
fn nobody() -> Fail {
    Fail(404, "nobody", "This person is not on the list.".into())
}
pub(crate) async fn people(State(a): State<Arc<App>>, Extension(sees): Extension<Sees>) -> Res<Json<Value>> {
    list(&a, &sees).await
}
pub(crate) async fn set_person(State(a): State<Arc<App>>, Extension(sees): Extension<Sees>, Input(b): Input) -> Res<Json<Value>> {
    let bad = || Fail(422, "bad_field", "Send { \"email\": address, \"role\": \"owner\" or \"guest\", \"spaces\": [space], \"t3\": true or false }.".into());
    let owner = match b["role"].as_str() {
        Some("owner") => true,
        Some("guest") => false,
        _ => return Err(bad()),
    };
    let spaces = match &b["spaces"] {
        Value::Null => vec![],
        Value::Array(l) => l.iter().map(|s| s.as_str().map(String::from)).collect::<Option<Vec<_>>>().ok_or_else(bad)?,
        _ => return Err(bad()),
    };
    let t3 = if b["t3"].is_null() { false } else { b["t3"].as_bool().ok_or_else(bad)? };
    a.access.set_person(b["email"].as_str().ok_or_else(bad)?, owner, t3, &spaces, by(&sees))?;
    list(&a, &sees).await
}
pub(crate) async fn remove_person(State(a): State<Arc<App>>, Extension(sees): Extension<Sees>, Path(email): Path<String>) -> Res<Json<Value>> {
    // It compares the names once more, to leave the right one on the cards.
    let (access, who) = (a.access.clone(), sees.clone());
    if !aside(move || access.remove_person(&email, by(&who))).await? {
        return Err(nobody());
    }
    list(&a, &sees).await
}
pub(crate) async fn release_person(State(a): State<Arc<App>>, Extension(sees): Extension<Sees>, Path(email): Path<String>) -> Res<Json<Value>> {
    if !a.access.release_person(&email, by(&sees))? {
        return Err(nobody());
    }
    list(&a, &sees).await
}
