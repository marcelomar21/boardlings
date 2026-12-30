//! A made-up account provider that follows OpenID Connect, and can be told to lie in every way the board has to notice.
use super::*;
use aws_lc_rs::{
    hmac,
    rand::SystemRandom,
    rsa::{KeyPair as RsaKeyPair, KeySize},
    signature::{self, EcdsaKeyPair, KeyPair, RsaPublicKeyComponents},
};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use boardlings::people::By;
use std::sync::LazyLock;

pub const CLIENT: &str = "board-client";
/// Made up. The characters that a form changes are on purpose.
pub const SECRET: &str = "made up+secret/for=tests%only";
pub const NAME: &str = "board.example";
/// The cookie of a board behind https.
pub const SESSION: &str = "__Host-boardlings_session";

/// Making a key takes a moment, so every test uses the same ones.
pub static RSA: [LazyLock<RsaKeyPair>; 2] = [const { LazyLock::new(|| RsaKeyPair::generate(KeySize::Rsa2048).unwrap()) }; 2];
static EC: LazyLock<EcdsaKeyPair> = LazyLock::new(|| EcdsaKeyPair::generate(&signature::ECDSA_P256_SHA256_FIXED_SIGNING).unwrap());
pub fn b64(b: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(b)
}
pub fn rsa_key(n: usize) -> Value {
    let k = RsaPublicKeyComponents::<Vec<u8>>::from(RSA[n].public_key());
    json!({ "kty": "RSA", "use": "sig", "alg": "RS256", "kid": format!("key-{n}"), "n": b64(&k.n), "e": b64(&k.e) })
}
pub fn ec_key() -> Value {
    let p = EC.public_key().as_ref().to_vec();
    json!({ "kty": "EC", "crv": "P-256", "kid": "key-ec", "x": b64(&p[1..33]), "y": b64(&p[33..]) })
}

type Change = Box<dyn Fn(&mut Value) + Send>;
pub struct Odd {
    pub keys: Vec<Value>,
    /// Changes the head and the claims of the next tokens.
    pub head: Change,
    pub claims: Change,
    /// How they are signed: `RS256` with one of `RSA`, `ES256`, `HS256` with the public key, or `none`.
    pub signs: (&'static str, usize),
    /// Changes the finished token.
    pub token: Box<dyn Fn(String) -> String + Send>,
    pub ways: Value,
    pub issuer: Option<String>,
    pub down: bool,
    pub slow: Duration,
    /// Requests that arrived, by path.
    pub asked: Vec<String>,
    /// What came to the token door: the authorization header and the form.
    pub came: Vec<(String, HashMap<String, String>)>,
    codes: HashMap<String, (HashMap<String, String>, Value)>,
}
#[derive(Clone)]
pub struct Provider {
    pub port: u16,
    pub issuer: String,
    pub on: Arc<Mutex<Odd>>,
}
type P = State<Provider>;
pub async fn provider() -> Provider {
    let l = net::listen("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = l.local_addr().unwrap().port();
    let odd = Odd {
        keys: vec![rsa_key(0)],
        head: Box::new(|_| {}),
        claims: Box::new(|_| {}),
        signs: ("RS256", 0),
        token: Box::new(|t| t),
        ways: json!(["client_secret_basic", "client_secret_post"]),
        issuer: None,
        down: false,
        slow: Duration::ZERO,
        asked: vec![],
        came: vec![],
        codes: HashMap::new(),
    };
    // A path in the issuer, as some have.
    let p = Provider { port, issuer: format!("http://127.0.0.1:{port}/accounts"), on: Arc::new(Mutex::new(odd)) };
    let r = Router::new()
        .route(
            "/accounts/.well-known/openid-configuration",
            get(|State(p): P| async move {
                let (o, i) = (p.on.lock().unwrap(), &p.issuer);
                Json(json!({ "issuer": o.issuer.as_ref().unwrap_or(i), "authorization_endpoint": format!("{i}/authorize?flow=web"), "token_endpoint": format!("{i}/token"), "jwks_uri": format!("{i}/keys"),
                    "token_endpoint_auth_methods_supported": o.ways, "somethingNew": 1 }))
            }),
        )
        .route("/accounts/keys", get(|State(p): P| async move { Json(json!({ "keys": p.on.lock().unwrap().keys })) }))
        .route("/accounts/token", post(token))
        .layer(axum::middleware::from_fn_with_state(p.clone(), |State(p): P, r: axum::extract::Request, next: axum::middleware::Next| async move {
            let (down, slow) = {
                let mut o = p.on.lock().unwrap();
                o.asked.push(r.uri().path().into());
                (o.down, o.slow)
            };
            tokio::time::sleep(slow).await;
            if down {
                return StatusCode::BAD_GATEWAY.into_response();
            }
            next.run(r).await
        }))
        .with_state(p.clone());
    tokio::spawn(net::serve(l, r, Duration::from_secs(30)));
    p
}
async fn token(State(p): P, h: HeaderMap, Form(f): Form<HashMap<String, String>>) -> Response {
    let mut o = p.on.lock().unwrap();
    let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    o.came.push((auth.clone(), f.clone()));
    let no = |why: &str| (StatusCode::BAD_REQUEST, Json(json!({ "error": why }))).into_response();
    let basic = format!("Basic {}", STANDARD.encode(format!("{}:{}", util::encode(CLIENT), util::encode(SECRET))));
    let known = if o.ways == json!(["client_secret_post"]) { f.get("client_id").map(String::as_str) == Some(CLIENT) && f.get("client_secret").map(String::as_str) == Some(SECRET) } else { auth == basic && !f.contains_key("client_secret") };
    if !known {
        return no("invalid_client");
    }
    // Good for one use.
    let Some((asked, claims)) = o.codes.remove(&f["code"]) else { return no("invalid_grant") };
    if util::sha_b64(&f["code_verifier"]) != asked["code_challenge"] || f["redirect_uri"] != asked["redirect_uri"] || f["grant_type"] != "authorization_code" {
        return no("invalid_grant");
    }
    Json(json!({ "access_token": "not-for-the-board", "token_type": "Bearer", "expires_in": 3600, "id_token": o.sign(claims) })).into_response()
}
impl Odd {
    pub fn sign(&self, mut claims: Value) -> String {
        (self.claims)(&mut claims);
        let (alg, n) = self.signs;
        let mut head = json!({ "alg": alg, "typ": "JWT", "kid": if alg == "ES256" { "key-ec".into() } else { format!("key-{n}") } });
        (self.head)(&mut head);
        let text = format!("{}.{}", b64(head.to_string()), b64(claims.to_string()));
        let rng = SystemRandom::new();
        let mark = match alg {
            "RS256" => {
                let mut s = vec![0; RSA[n].public_modulus_len()];
                RSA[n].sign(&signature::RSA_PKCS1_SHA256, &rng, text.as_bytes(), &mut s).unwrap();
                s
            }
            "ES256" => EC.sign(&rng, text.as_bytes()).unwrap().as_ref().to_vec(),
            // The old trick: the key everybody can read, used as a password.
            "HS256" => hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, rsa_key(0)["n"].as_str().unwrap().as_bytes()), text.as_bytes()).as_ref().to_vec(),
            _ => vec![],
        };
        (self.token)(format!("{text}.{}", b64(mark)))
    }
}
impl Provider {
    pub fn set(&self, f: impl FnOnce(&mut Odd)) {
        f(&mut self.on.lock().unwrap())
    }
    /// The person proves who they are, and the browser goes back with this path.
    pub fn approve(&self, url: &str, email: &str) -> String {
        let q = query(url);
        assert!(url.starts_with(&format!("{}/authorize?flow=web&", self.issuer)), "{url}");
        let (code, now) = (util::random(12), util::now_s());
        let claims = json!({ "iss": self.issuer, "aud": CLIENT, "sub": format!("account of {}", email.to_lowercase()), "exp": now + 300, "iat": now, "nonce": q["nonce"], "email": email, "email_verified": true });
        self.on.lock().unwrap().codes.insert(code.clone(), (q.clone(), claims));
        format!("/signin/back?code={code}&state={}", util::encode(&q["state"]))
    }
}

pub const JSON: (&str, &str) = ("Content-Type", "application/json");
pub const OURS: (&str, &str) = ("X-Boardlings", "1");
/// What the browser was told to keep, by name. Empty means that it was told to forget.
pub fn cookies(r: &Reply) -> HashMap<String, String> {
    r.head.lines().filter_map(|l| l.split_once(": ")).filter(|h| h.0.eq_ignore_ascii_case("set-cookie")).filter_map(|h| h.1.split(';').next()?.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()
}
impl Board {
    /// The way of a browser that opened the board at its public name.
    pub async fn at(&self, cookie: &str, method: &str, path: &str, body: Option<Value>) -> Reply {
        let b = body.map(|b| b.to_string());
        let write: &[(&str, &str)] = if b.is_some() { &[OURS, JSON] } else { &[] };
        raw(self.port, method, path, &[&[("Host", NAME), ("Cookie", cookie)], write].concat(), b.as_deref()).await
    }
    /// Starts a sign-in: the address of the provider, and the cookie that only this browser has.
    pub async fn begin(&self) -> (String, String) {
        let r = self.at("", "POST", "/signin", Some(json!({}))).await;
        assert_eq!(r.status, 200, "{}", r.body);
        (r.json()["url"].as_str().unwrap().into(), format!("__Host-boardlings_signin={}", cookies(&r)["__Host-boardlings_signin"]))
    }
    /// All of it, up to the page the provider sends the browser back to.
    pub async fn come_in(&self, p: &Provider, email: &str) -> Reply {
        let (url, cookie) = self.begin().await;
        self.at(&cookie, "GET", &p.approve(&url, email), None).await
    }
    /// The cookie of somebody who is in.
    pub async fn inside(&self, p: &Provider, email: &str) -> String {
        let r = self.come_in(p, email).await;
        assert_eq!(r.status, 200, "{}", r.body);
        session(&r)
    }
}
pub fn session(r: &Reply) -> String {
    format!("{SESSION}={}", cookies(r)[SESSION])
}
pub fn door(p: &Provider) -> boardlings::signin::SignIn {
    let config = boardlings::signin::Config { issuer: p.issuer.clone(), client: CLIENT.into(), secret: SECRET.into(), public: NAME.into(), owner: super::owner };
    boardlings::signin::SignIn::new(config).unwrap()
}
/// A board with `ana@example.com` as an owner, and two spaces.
pub async fn signed(p: &Provider, s: Setup) -> Board {
    let b = board(Setup { public: Some("https://board.example"), provider: Some(p.clone()), ..s }).await;
    boardlings::spaces::create(&b.dir.0, &b.app.access, "Studio").unwrap();
    b.app.access.set_person("ana@example.com", true, false, &[], By::Terminal).unwrap();
    b
}
