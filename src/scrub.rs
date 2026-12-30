//! Takes private data out of a text that a program sent, before anything else sees it. What it cannot take out, it refuses.
//! It knows forms, not meanings: `docs/doors.md` lists what it takes by mistake and what it does not know.
use crate::util;
use base64::{engine::general_purpose, Engine};
use regex_lite::Regex;
use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
pub struct Clean {
    pub text: String,
    /// How many pieces were taken out.
    pub removed: i64,
}
const MARK: &str = "[removed: ";
fn mark(what: &str) -> String {
    format!("{MARK}{what}]")
}

/// The text with a mark in place of each private piece. `None`: there is something private that cannot be cut out.
pub fn clean(text: &str) -> Option<Clean> {
    let (text, a) = cut(&visible(text));
    let (text, b) = unwrap_words(&text);
    // Half a key, a piece written in another way across several words, or one that only appeared once another was gone.
    let half = text.contains("PRIVATE KEY") && text.contains("-----");
    if half || cut(&text).1 > 0 || decoded(&text).is_some_and(|t| cut(&t).1 > 0) {
        return None;
    }
    Some(Clean { text, removed: a + b })
}
/// Without what a person would not see: control characters, marks of direction, characters of no width.
/// Wide letters and rare spaces and dashes become the common ones, so they do not hide a number.
fn visible(s: &str) -> String {
    s.chars()
        .filter_map(|c| match c {
            '\n' | '\t' => Some(c),
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0),
            '\u{2010}' | '\u{2011}' | '\u{2212}' => Some('-'),
            '\r' | '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{e0000}'..='\u{e0fff}' => None,
            c if c.is_control() => None,
            c if c.is_whitespace() => Some(' '),
            c => Some(c),
        })
        .collect()
}

/// A form of private data. The group 1 of the pattern is what goes.
struct Form {
    what: &'static str,
    find: Regex,
    /// Whether this really is one.
    is: fn(&str) -> bool,
}
fn forms() -> &'static [Form] {
    static ALL: OnceLock<Vec<Form>> = OnceLock::new();
    ALL.get_or_init(|| {
        let form = |what, find: &str, is| Form { what, find: Regex::new(find).expect("a pattern of ours"), is };
        let any = |_: &str| true;
        // After a name and `:`, `=` or `=>`: in quotes, in quotes that are escaped, or in quotes that never close.
        let quoted = r#"\\+"(?:.*?)\\+"|"(?:[^"\\\n]|\\.)*"|'[^'\n]*'|["'][^\n]*"#;
        let then = r#"(?:\\*["'])?[ \t]{0,3}(?:=>|[:=])[ \t]{0,3}"#;
        let secret = "password|passwd|passphrase|pwd|senha|secret|segredo|token|api[ _-]?key|access[_-]?key|private[_-]?key|credential|session[_-]?id";
        vec![
            form("private key", r"(-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----)", any),
            // To the end of the line: what comes after a header is part of it more often than not.
            form("authorization", &format!(r"(?i)(?:authorization|cookie|\bx-[\w-]*(?:key|token|auth|secret)[\w-]*){then}({quoted}|[^\n]+)"), said),
            form("password", r#"(?i)[a-z][a-z0-9+.-]*://([^\s/"'<>@:]*:[^\s"'<>]*|[^\s/"'<>@]+)@"#, any),
            form("password", &format!(r"(?i)(?:{secret})[\w.-]*{then}({quoted}|\S+)"), said),
            form("password", &format!(r"(?i)--[\w-]*(?:{secret})[\w-]* +(\S+)"), said),
            form("password", r"(?:^|\s)(?:-u|--user)[ =]+([^\s:]+:\S+)", any),
            form("authorization", r"(?i)\b(?:bearer|basic) +([A-Za-z0-9._~+/=-]{8,})", odd),
            form("token", r"(?:^|[^A-Za-z0-9])(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|glpat-[\w-]{16,}|[srpw]k_(?:live|test)_\w{10,}|whsec_\w{16,}|(?:AKIA|ASIA)[A-Z0-9]{16}|xox[abeoprs]-[\w-]{10,}|xapp-[\w-]{10,}|AIza[\w-]{30,}|ya29\.[\w.-]{20,}|GOCSPX-[\w-]{20,}|npm_[A-Za-z0-9]{30,}|pypi-[\w-]{40,}|hf_[A-Za-z0-9]{30,}|SG\.[\w-]{16,}\.[\w-]{16,}|dop_v1_\w{40,}|shp(?:at|ca|pa|ss)_\w{20,}|\d{8,10}:[\w-]{35}|eyJ[\w-]{6,}\.[\w-]{6,}(?:\.[\w-]*)?|b[ld]_[\w-]{43}|AGE-SECRET-KEY-1[A-Z0-9]{50,})", any),
            form("token", r"(?:^|[^A-Za-z0-9])(sk-[\w-]{20,})", odd),
            form("token", r"(?i)(?:hooks\.slack\.com/services|discord(?:app)?\.com/api/webhooks)/([\w/-]+)", any),
            form("email", r#"([^\s@<>"'(),;:=\[\]\\/|]+@[^\s@<>"'(),;:=\[\]\\/|]+\.[A-Za-z]{2,})"#, any),
            form("cnpj", r"\b([0-9A-Z]{2}\.[0-9A-Z]{3}\.[0-9A-Z]{3}/[0-9A-Z]{4}-\d{2})\b", any),
            form("cnpj", r"\b([0-9A-Z]{12}\d{2})\b", cnpj),
            // Next to its name, a number in any form.
            form("number", r#"(?i)(?:^|[^a-z])(?:cpf|cnpj|phone|telephone|telefone|tel|celular|whatsapp|mobile|fone)(?:[ _-]?(?:number|numero|número))?[\\"']*[ \t]*[:=#]?[ \t]*[\\"']*(\+?\(?\d[\d ().\-/]{6,22}\d)"#, |s| s.bytes().filter(u8::is_ascii_digit).count() >= 8),
        ]
    })
}
/// A value, and not a mark of ours or a word that says there is none.
fn said(v: &str) -> bool {
    let bare = v.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let none = ["", "null", "undefined", "none", "nil", "true", "false", "missing", "required", "invalid", "expired", "empty"];
    !v.contains(MARK) && v != MARK.trim_end() && !none.contains(&bare.as_str())
}
/// Not a common word: it has a number, or letters of both sizes in the middle.
fn odd(v: &str) -> bool {
    let inside = v.get(1..).unwrap_or("");
    v.contains(|c: char| c.is_ascii_digit() || c == '=') || (inside.contains(|c: char| c.is_ascii_uppercase()) && v.contains(|c: char| c.is_ascii_lowercase()))
}

/// Puts the marks, and says how many.
fn cut(text: &str) -> (String, i64) {
    let (mut text, mut n) = (text.to_string(), 0);
    for f in forms() {
        let found: Vec<_> = f.find.captures_iter(&text).filter_map(|c| c.get(1)).filter(|m| (f.is)(m.as_str())).map(|m| (m.start(), m.end(), f.what)).collect();
        n += found.len() as i64;
        text = marked(&text, &found);
    }
    let found = numbers(&text);
    (marked(&text, &found), n + found.len() as i64)
}
fn marked(text: &str, found: &[(usize, usize, &str)]) -> String {
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for (from, to, what) in found {
        out += &text[at..*from];
        out += &mark(what);
        at = *to;
    }
    out + &text[at..]
}

// ---- numbers that are of somebody ----
/// Looks at each row of groups of digits, and at every part of it from group to group, the longest first. So a year before a card
/// does not hide it.
fn numbers(text: &str) -> Vec<(usize, usize, &'static str)> {
    static ROW: OnceLock<[Regex; 3]> = OnceLock::new();
    let [row, group, uuid] = ROW.get_or_init(|| [r"\d+(?:[ ().\-/]{1,3}\d+)*", r"\d+", r"(?i)[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}"].map(|p| Regex::new(p).expect("a pattern of ours")));
    let ids: Vec<_> = uuid.find_iter(text).map(|m| m.range()).collect();
    let mut found = vec![];
    for r in row.find_iter(text) {
        if ids.iter().any(|u| u.start < r.end() && r.start() < u.end) {
            continue;
        }
        let groups: Vec<_> = group.find_iter(r.as_str()).map(|g| (r.start() + g.start(), r.start() + g.end())).collect();
        let mut i = 0;
        while i < groups.len() {
            let from = groups[i].0;
            let hit = (i..groups.len().min(i + 8)).rev().find_map(|j| {
                let to = groups[j].1;
                let glued = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                if glued(text[..from].chars().next_back()) || glued(text[to..].chars().next()) {
                    return None;
                }
                whose(&text[..from], &text[from..to], &groups[i..=j].iter().map(|g| g.1 - g.0).collect::<Vec<_>>()).map(|what| (j, to, what))
            });
            match hit {
                Some((j, to, what)) => {
                    // The sign and the parenthesis go with the number.
                    let sign = text[..from].len() - text[..from].trim_end_matches(['+', '(']).len();
                    found.push((from - sign, to, what));
                    i = j + 1;
                }
                None => i += 1,
            }
        }
    }
    found
}
/// What a number is, from the way it is written. `sizes`: how many digits each group has.
fn whose(before: &str, s: &str, sizes: &[usize]) -> Option<&'static str> {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    let seps: String = s.chars().filter(|c| !c.is_ascii_digit()).collect();
    let (bare, only) = (sizes.len() == 1, |of: &str| seps.chars().all(|c| of.contains(c)));
    let single = seps.len() + 1 == sizes.len();
    // 0.3333333333333333 is a measure.
    if bare && before.strip_suffix('.').is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit())) {
        return None;
    }
    if (13..=19).contains(&d.len()) && (2..=6).contains(&d[0]) && single && (only(" ") || only("-")) && (bare || sizes[0] == 4) && luhn(&d) {
        return Some("card");
    }
    if d.len() == 14 && single && (sizes == [2, 3, 3, 4, 2] && only("./- ") || sizes == [8, 4, 2] && only("/-")) && seps.contains('/') || d.len() == 14 && (bare || single) && cnpj(&digits(&d)) {
        return Some("cnpj");
    }
    // Four groups with only dots are an address of a network.
    if d.len() == 11 && single && (sizes == [3, 3, 3, 2] && only(".- ") && !only(".") || (bare || sizes == [9, 2] && only("-")) && cpf(&d)) {
        return Some("cpf");
    }
    let open = before.ends_with('(');
    if seps.contains('/') {
        return None;
    }
    let plus = before.trim_end_matches('(').ends_with('+') && d[0] != 0 && (8..=15).contains(&d.len());
    // Brazil, with or without the code of the country.
    let brazil = |d: &[u32], sizes: &[usize]| {
        let area = d.len() >= 10 && d[0] > 0 && d[1] > 0;
        let mobile = d.len() == 11 && d[2] == 9;
        let fixed = d.len() == 10 && (2..=5).contains(&d[2]) && sizes.len() > 1;
        let shape = [&[11][..], &[2, 9], &[2, 5, 4], &[2, 1, 4, 4], &[7, 4], &[2, 8], &[2, 4, 4], &[6, 4]].contains(&sizes);
        area && (mobile || fixed) && shape
    };
    let abroad = d.starts_with(&[5, 5]) && (if sizes[0] == 2 { brazil(&d[2..], &sizes[1..]) } else { sizes[0] == 13 && brazil(&d[2..], &[11]) });
    let local = sizes == [5, 4] && seps == "-" && d[0] == 9;
    let american = (sizes == [3, 3, 4] && d[0] > 1 && d[3] > 1 || sizes == [1, 3, 3, 4] && d[0] == 1 && d[1] > 1) && (open || !only(" "));
    (plus || brazil(&d, sizes) || abroad || local || american).then_some("phone")
}
fn digits(d: &[u32]) -> String {
    d.iter().filter_map(|n| char::from_digit(*n, 10)).collect()
}
fn luhn(d: &[u32]) -> bool {
    d.iter().rev().enumerate().map(|(i, n)| if i % 2 == 0 { *n } else { n * 2 / 10 + n * 2 % 10 }).sum::<u32>() % 10 == 0
}
/// The last two digits come from the others. `top`: where the weights start again.
fn checked(d: &[u32], top: u32) -> bool {
    let n = d.len() - 2;
    let digit = |n: usize| {
        let sum: u32 = d[..n].iter().rev().zip((2..=top).cycle()).map(|(x, w)| x * w).sum();
        [0, 11 - sum % 11][usize::from(sum % 11 > 1)]
    };
    d.windows(2).any(|w| w[0] != w[1]) && digit(n) == d[n] && digit(n + 1) == d[n + 1]
}
fn cpf(d: &[u32]) -> bool {
    checked(d, 11)
}
/// Since 2026 the first twelve may be letters.
fn cnpj(s: &str) -> bool {
    checked(&s.bytes().map(|b| u32::from(b) - 48).collect::<Vec<_>>(), 9)
}

// ---- written in another way ----
/// `%40`, `\u0040`, `\x40`, `&#64;` and `&#x40;`, also inside each other. `None`: there was nothing to read.
fn decoded(text: &str) -> Option<String> {
    static CODES: OnceLock<Regex> = OnceLock::new();
    let codes = CODES.get_or_init(|| Regex::new(r"(?i)(?:%[0-9a-f]{2})+|\\+u(?:\{([0-9a-f]{1,6})\}|([0-9a-f]{4}))|\\+x([0-9a-f]{2})|&#x([0-9a-f]{1,6});|&#(\d{1,7});").expect("a pattern of ours"));
    let mut now = text.to_string();
    for _ in 0..4 {
        let next = codes
            .replace_all(&now, |c: &regex_lite::Captures| {
                let whole = &c[0];
                if whole.starts_with('%') {
                    let bytes: Vec<u8> = whole.split('%').skip(1).filter_map(|h| u8::from_str_radix(h, 16).ok()).collect();
                    return String::from_utf8_lossy(&bytes).into_owned();
                }
                let hex = (1..=4).find_map(|i| c.get(i)).map(|m| u32::from_str_radix(m.as_str(), 16));
                let n = hex.or(c.get(5).map(|m| m.as_str().parse()));
                n.and_then(Result::ok).and_then(char::from_u32).map_or(whole.to_string(), String::from)
            })
            .into_owned();
        if next == now {
            break;
        }
        now = next;
    }
    (now != text).then(|| visible(&now))
}
/// Takes out the whole word when what is private is written in another way inside it.
fn unwrap_words(text: &str) -> (String, i64) {
    static CHUNK: OnceLock<[Regex; 2]> = OnceLock::new();
    let [word, chunk] = CHUNK.get_or_init(|| [r"\S+", r"[A-Za-z0-9+/_-]{16,}"].map(|p| Regex::new(p).expect("a pattern of ours")));
    let base64 = |s: &str| {
        let bytes = general_purpose::STANDARD_NO_PAD.decode(s).or_else(|_| general_purpose::URL_SAFE_NO_PAD.decode(s)).ok()?;
        String::from_utf8(bytes).ok().filter(|t| !t.chars().any(|c| c.is_control() && !c.is_whitespace()))
    };
    let mut found = vec![];
    for w in word.find_iter(text) {
        let hides = decoded(w.as_str()).is_some_and(|t| cut(&t).1 > 0) || chunk.find_iter(w.as_str()).filter_map(|c| base64(c.as_str())).any(|t| cut(&visible(&t)).1 > 0);
        if hides {
            found.push((w.start(), w.end(), "encoded"));
        }
    }
    (marked(text, &found), found.len() as i64)
}
/// Cleans, and cuts to `most` characters: a mark may be longer than what it replaced.
pub fn clean_to(text: &str, most: usize) -> Option<Clean> {
    clean(text).map(|c| Clean { text: util::clip(&c.text, most), ..c })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn is(text: &str, clean: &str) {
        assert_eq!(super::clean(text).map(|c| c.text).as_deref(), Some(clean), "{text}");
    }
    /// The made-up secrets are put together here, so that no scanner takes them for real ones.
    fn long(start: &str, n: usize) -> String {
        start.chars().chain("aB3dE5gH7jK9mN1pQ2rS4tU6vW8xY0z".chars().cycle().take(n)).collect()
    }
    #[test]
    fn known_tokens() {
        let jwt = format!("{}.{}.{}", long("eyJ", 20), long("eyJ", 30), long("", 40));
        let upper = |s: String| s.to_uppercase();
        for t in [
            long("ghp_", 36),
            long("gho_", 36),
            long("github_pat_", 60),
            long("glpat-", 20),
            long("sk-", 40),
            long("sk-ant-api03-", 60),
            long("sk_live_", 24),
            long("whsec_", 32),
            upper(long("AKIA", 16)),
            long("xoxb-", 40),
            long("AIza", 35),
            long("ya29.", 60),
            long("npm_", 36),
            long("hf_", 34),
            format!("{}.{}", long("SG.", 22), long("", 43)),
            format!("123456789:{}", long("", 35)),
            jwt,
            long("bl_", 43),
            long("bd_", 43),
        ] {
            is(&format!("Refused ({t}) by the server"), "Refused ([removed: token]) by the server");
            is(&format!("{t}\nnext line"), "[removed: token]\nnext line");
        }
        is(&format!("POST https://hooks.slack.com/services/{}/{}", long("T", 8), long("", 24)), "POST https://hooks.slack.com/services/[removed: token]");
    }
    #[test]
    fn passwords_and_headers() {
        let p = ["hun", "ter2"].concat();
        for (text, clean) in [
            (format!("postgres://app:{p}@db.example.com:5432/shop"), "postgres://[removed: password]@db.example.com:5432/shop".into()),
            (format!("redis://:{p}/x@cache:6379"), "redis://[removed: password]@cache:6379".into()),
            (format!("clone https://{p}@git.example.com/a.git"), "clone https://[removed: password]@git.example.com/a.git".to_string()),
            (format!("Authorization: Bearer {p}\nHost: x"), "Authorization: [removed: authorization]\nHost: x".into()),
            (format!("{{\"authorization\":\"Basic {p}\",\"path\":\"/a\"}}"), "{\"authorization\":[removed: authorization],\"path\":\"/a\"}".into()),
            (format!("{{\\\"authorization\\\":\\\"{p}\\\",\\\"a\\\":1}}"), "{\\\"authorization\\\":[removed: authorization],\\\"a\\\":1}".into()),
            (format!("Set-Cookie: sid={p}; Path=/"), "Set-Cookie: [removed: authorization]".into()),
            (format!("X-Api-Key: {p}"), "X-Api-Key: [removed: authorization]".into()),
            (format!("sent bearer {p}abc to it"), "sent bearer [removed: authorization] to it".into()),
            (format!("DB_PASSWORD={p} DB_HOST=db"), "DB_PASSWORD=[removed: password] DB_HOST=db".into()),
            (format!("senha: '{p} e mais'"), "senha: [removed: password]".into()),
            (format!("password=\"{p} never closed"), "password=[removed: password]".into()),
            (format!("{{\"clientSecret\": \"{p}\", \"id\": 7}}"), "{\"clientSecret\": [removed: password], \"id\": 7}".into()),
            (format!("GET /pay?access_token={p}&page=2"), "GET /pay?access_token=[removed: password]".into()),
            (format!("run --db-password {p} now"), "run --db-password [removed: password] now".into()),
            (["cu", &format!("rl -u app:{p} http://x")].concat(), "curl -u [removed: password] http://x".into()),
        ] {
            is(&text, &clean);
        }
        let key = |end: &str| format!("before -----BEGIN RSA {}-----\n{}\n{end} after", "PRIVATE KEY", long("", 60));
        is(&key(&format!("-----END RSA {}-----", "PRIVATE KEY")), "before [removed: private key] after");
        assert_eq!(clean(&key("")), None, "half a key cannot be cut out");
    }
    #[test]
    fn data_of_people() {
        for (text, clean) in [
            ("no account for ana.souza+shop@mail.example.com.", "no account for [removed: email]."),
            ("joão@example.com, <rui@example.com>", "[removed: email], <[removed: email]>"),
            ("CPF 123.456.789-09 and 12345678909", "CPF [removed: number] and [removed: cpf]"),
            ("of 111.222.333-44, mistyped", "of [removed: cpf], mistyped"),
            ("company 11.222.333/0001-81 or 11222333000181", "company [removed: cnpj] or [removed: cnpj]"),
            ("company 12.ABC.345/01DE-35 or 12ABC34501DE35", "company [removed: cnpj] or [removed: cnpj]"),
            ("card 4111 1111 1111 1111 and 5500-0000-0000-0004", "card [removed: card] and [removed: card]"),
            ("in 2026 4111111111111111 12/29", "in 2026 [removed: card] 12/29"),
            ("in 2026 4111 1111 1111 1111 12", "in 2026 [removed: card] 12"),
            ("call (11) 98765-4321 or 11987654321", "call [removed: phone] or [removed: phone]"),
            ("call +55 11 98765-4321, +5511987654321, 5511987654321", "call [removed: phone], [removed: phone], [removed: phone]"),
            ("call (21) 2345-6789 or 98765-4321", "call [removed: phone] or [removed: phone]"),
            ("call (555) 234-5678, +44 20 7946 0958", "call [removed: phone], [removed: phone]"),
            ("phone=02079460958 cpf12345678909", "phone=[removed: number] cpf[removed: number]"),
            // Written to be missed.
            ("１２３.４５６.７８９-０９", "[removed: cpf]"),
            ("ana\u{200b}@exa\u{200d}mple.com", "[removed: email]"),
            ("from ana%40example.com here", "from [removed: encoded] here"),
            ("from ana%2540example.com here", "from [removed: encoded] here"),
            ("{\"a\":\"ana\\u0040example.com\"}", "[removed: encoded]"),
            ("ana&#64;example.com", "[removed: encoded]"),
        ] {
            is(text, clean);
        }
        is(&general_purpose::STANDARD.encode("user ana@example.com failed"), "[removed: encoded]");
        assert_eq!(clean("password%3D x1y2z3"), None, "written in another way, across words");
    }
    #[test]
    fn what_an_error_usually_says_stays() {
        for text in [
            "TypeError: Cannot read properties of undefined (reading 'map')\n\tat list (src/api/notes.ts:42:17)",
            "2026-12-30T10:20:30.123456789Z 2026-12-30 10:20:30 took 1234.5678 ms",
            "at 1767100000, 1767100000123 and 0.12345678909",
            "trace 550e8400-e29b-41d4-a716-446655440000, commit 01ee786f0a4b7c8d9e01ee786f0a4b7c8d9e0123",
            "connect ECONNREFUSED 192.168.100.10:5432 and 10.0.0.1",
            "SyntaxError: Unexpected token '<', \"<!DOCTYPE \"... is not valid JSON",
            "token: null, password: undefined, secret=\"\", token expired",
            "react@18.2.0 needs node@22, see https://registry.example/@scope/pkg",
            "Basic authentication failed for the bearer certificate",
            "task-with-a-very-long-name-in-the-middle ",
            "order 1234567890, 99 of 1000000 rows, build 20261230.7, version 1.2.3-4",
            "emoji 🚨 e acentuação ção",
        ] {
            is(text, text);
        }
        let name = ["sk", "-with-a-very-long-name-in-the-middle"].concat();
        is(&name, &name);
    }
    /// The mistakes that were accepted, as `docs/doors.md` tells them. When one of these changes, so does the page.
    #[test]
    fn mistakes_that_were_accepted() {
        is(&["missing file logo", "@2x.png"].concat(), "missing file [removed: email]");
        for (text, clean) in [
            ("order 11987650000 was not paid", "order [removed: phone] was not paid"),
            ("order 4000000000000002 was not paid", "order [removed: card] was not paid"),
            ("token: unexpected end", "token: [removed: password] end"),
            ("Authorization: failed for the route /pay", "Authorization: [removed: authorization]"),
            ("https://example.com:8080/npm/@scope/pkg", "https://[removed: password]@scope/pkg"),
        ] {
            is(text, clean);
        }
    }
    #[test]
    fn cleaning_twice_changes_nothing_and_long_text_is_quick() {
        let p = ["hun", "ter2"].concat();
        let text = format!("password={p} Authorization: x{p}\nana@example.com 123.456.789-09 a%40b.co");
        let once = clean(&text).unwrap();
        assert_eq!((once.removed, clean(&once.text)), (5, Some(Clean { text: once.text.clone(), removed: 0 })));
        let start = std::time::Instant::now();
        for s in ["1 ", "a@", "%41", "token", "-----", "9-", "://a:"] {
            clean(&s.repeat(4000 / s.len()));
        }
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
