//! Takes private data out of a text that a program sent, before anything else sees it. What it cannot take out, it refuses.
//! It knows forms, not meanings: `docs/doors.md` lists what it takes by mistake and what it does not know.
use crate::util;
use base64::{engine::general_purpose, Engine};
use regex_lite::Regex;
use std::sync::OnceLock;

mod read;
use read::{Page, Read};

#[derive(Debug, PartialEq)]
pub struct Clean {
    pub text: String,
    /// How many pieces were taken out.
    pub removed: i64,
}
/// While a text is being read, a mark is one character that no text from outside can have: `visible` takes those out. So
/// nobody writes one to pass for clean, and no pattern takes one for text.
const KINDS: [&str; 11] = ["private key", "authorization", "password", "token", "email", "cnpj", "cpf", "card", "phone", "number", "encoded"];
const FIRST: u32 = 0xe000;
fn mark(what: &str) -> char {
    let n = KINDS.iter().position(|k| *k == what).expect("a kind of ours");
    char::from_u32(FIRST + n as u32).expect("a private character")
}
fn kind(c: char) -> Option<&'static str> {
    KINDS.get(u32::from(c).checked_sub(FIRST)? as usize).copied()
}
/// The marks as a person reads them.
fn told(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match kind(c) {
            Some(what) => out.extend(["[removed: ", what, "]"]),
            None => out.push(c),
        }
    }
    out
}

/// The text with a mark in place of each private piece. `None`: there is something private that cannot be cut out.
pub fn clean(text: &str) -> Option<Clean> {
    let text = visible(&uncolored(text));
    // Written in another way inside another way, more times than a program does by accident.
    let coded = decoded(&text).ok()?.is_some();
    let (text, a) = cut(&text);
    let (text, b) = unwrap_words(&text);
    // Half a key, a piece written in another way across several words, or one that only appeared once another was gone.
    let half = text.contains("-----") && text.to_ascii_uppercase().contains("PRIVATE KEY");
    if half || a + b > 0 && cut(&text).1 > 0 || coded && decoded(&text).ok()?.is_some_and(|t| cut(&t).1 > 0) {
        return None;
    }
    Some(Clean { text: told(&text), removed: a + b })
}
/// Without the codes that give colors to a terminal, and the links in it, also when they are written: `\x1b[39m`, `\033[39m`,
/// `\E[39m`, `\u{1b}[39m`, and `^[[39m` of `cat -v`. They come between a name and its value. In `screen` and `tmux` the last one has a
/// `0x0F` after it, which is written too. `ESC ( B` is there too: `tput sgr0` writes it before `ESC [ m`. With no number, only the codes that
/// programs use count, so that `ESC [password` does not lose its first letter.
fn uncolored(s: &str) -> std::borrow::Cow<'_, str> {
    static CODE: OnceLock<Regex> = OnceLock::new();
    if !s.contains(['\u{1b}', '\u{9b}']) && !(s.contains('\\') && s.contains(['[', '('])) && !s.contains("^[") {
        return s.into();
    }
    let code = CODE.get_or_init(|| {
        let find = r"(?:\x1b\[|\x{9b})(?:[0-?]+[ -/]*[@-~]|[ -/]+[@-~]|[HJKm])|\x1b[()*+][0-9A-Z]|\x1b\][^\x07\x1b\n]*(?:\x07|\x1b\\)|(?:\\+(?:[xX]1[bB]|u001[bB]|u\{0*1[bB]\}|033|[eE])|\^\[)(?:\[[0-9;:]*[mK]|[()*+][0AB])(?:\\+(?:[xX]0[fF]|u000[fF]|u\{0*[fF]\}|017)|\^O)?";
        Regex::new(find).expect("a pattern of ours")
    });
    code.replace_all(s, "")
}
/// Without what a person would not see: control characters, marks of direction, characters of no width.
/// Wide letters, other digits, and rare spaces and dashes become the common ones, so they do not hide a number.
fn visible(s: &str) -> String {
    let digit = |c: char, zero: u32| char::from_digit((u32::from(c) - zero) % 10, 10);
    s.chars()
        .filter_map(|c| match c {
            '\n' | '\t' => Some(c),
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0),
            '\u{2010}' | '\u{2011}' | '\u{2212}' | '\u{fe63}' => Some('-'),
            '\u{fe6b}' => Some('@'),
            '\u{660}'..='\u{669}' => digit(c, 0x660),
            '\u{6f0}'..='\u{6f9}' => digit(c, 0x6f0),
            '\u{1d7ce}'..='\u{1d7ff}' => digit(c, 0x1d7ce),
            '\r'
            | '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e0fff}' => None,
            c if c.is_control() || kind(c).is_some() => None,
            c if c.is_whitespace() => Some(' '),
            c => Some(c),
        })
        .collect()
}

/// A form of private data.
struct Form {
    what: &'static str,
    /// Without one of these, in small letters, the pattern cannot be there. Looking for them is much quicker than the pattern.
    hints: &'static [&'static str],
    find: Regex,
    /// How to read what goes, when the pattern is only the name before it. Without this, it is the group 1 of the pattern.
    value: Option<Read>,
    /// Whether this really is one.
    is: fn(&str) -> bool,
}
/// Where the name of a field says that its value is private.
const SECRET: &str = r"pass(?:wor[dt]|wd|phrase|code)|pwd|senha|contrase(?:[ñÑ]|n\u{303}?)a|secret|segredo|token|(?:api|app|auth|access|account|private|signing|encryption|master)[ _-]?key|chave[ _-]?(?:(?:de|da|do)[ _-])?(?:acesso|api|secreta|privada)|credential|session[ _-]?id|phpsessid|connect\.sid|_session";
const SECRETS: &[&str] = &["pass", "pw", "senha", "contrase", "secret", "segredo", "token", "key", "chave", "auth", "credential", "session", "phpsessid", "connect.sid"];
/// The same, with the names of headers.
const NAMES: &[&str] = &["pass", "pw", "senha", "contrase", "secret", "segredo", "token", "key", "chave", "auth", "credential", "session", "phpsessid", "connect.sid", "cookie"];
/// Names so short that they are inside common words, such as `passed` and `compass`. They count as the whole name or the end of it.
const SHORT: &str = "(?:passe?|pw)";
/// What comes right before a short name when nothing is between them: `dbpass`, and the hump of `smtpPass`.
const GLUED: &str = "(?:db|user|smtp|mail|my|ftp|admin|root|redis|mysql|bind|ldap)";
/// The same, for two that are also a program and a file: `sshpass: command not found`. Only where something else says that it is a name.
const TOLD: &str = "(?:ssh|pg)";
const HUMP: &str = "(?-i:[a-z0-9]P(?:ass|w|W))";
/// The tokens that say what they are. From the documentation of each service, and from the lists that scanners of repositories keep.
const TOKENS: &[(&[&str], &str)] = &[
    (&["gh", "glpat", "gl"], r"gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|gl(?:pat|dt|rt|ptt|ft|soat|cbt|imt|agent|oas)-[\w.-]{16,}"),
    // Stripe, and those that copied its form. Then Square, Mercado Pago and Asaas.
    (&["_live_", "_test_", "whsec_", "sq0", "eaa", "app_usr-", "test-", "$aact_"], r"[a-z]k_(?:live|test)_\w{10,}|whsec_\w{16,}|sq0[a-z]{3}-[\w-]{20,}|EAA[\w-]{50,}|APP_USR-[\w-]{20,}|TEST-\d{10,}-[\w-]{10,}|\$aact_[\w:=+/-]{20,}"),
    (&["akia", "asia", "absk", "q~", "aiza", "ya29.", "gocspx-"], r"(?:AKIA|ASIA)[A-Z0-9]{16}|ABSK[\w+/=]{60,}|[\w~.]{3}\dQ~[\w~.-]{30,}|AIza[\w-]{30,}|ya29\.[\w.-]{20,}|GOCSPX-[\w-]{20,}"),
    (&["xox", "xapp-", ":", "sk", "key-", "sg."], r"xox[abeoprs]-[\w-]{10,}|xapp-[\w-]{10,}|(?i:bot)?\d{5,16}:[\w-]{34,}|SK[0-9a-f]{32}|key-[0-9a-f]{32}|SG\.[\w-]{16,}\.[\w-]{16,}"),
    (
        &["npm_", "pypi-", "hf_", "dckr_", "do", "shp", "rubygems_", "pul-", "pmak-"],
        r"npm_[A-Za-z0-9]{30,}|pypi-[\w-]{40,}|hf_[A-Za-z0-9]{30,}|dckr_[op]at_[\w-]{20,}|do[opr]_v1_\w{40,}|shp(?:at|ca|pa|ss)_\w{20,}|rubygems_\w{40,}|pul-[0-9a-f]{40}|PMAK-[\w-]{50,}",
    ),
    (
        &["eyj", "bl_", "bd_", "age-secret-key-", "sbp_", "sb_secret_", "ntn_", "secret_", "lin_"],
        r"eyJ[\w-]{6,}\.[\w-]{6,}(?:\.[\w-]*)?|b[ld]_[\w-]{43}|AGE-SECRET-KEY-1[A-Z0-9]{50,}|sbp_\w{36,}|sb_secret_[\w-]{20,}|ntn_\w{40,}|secret_[A-Za-z0-9]{40,}|lin_(?:api|oauth)_\w{32,}",
    ),
    (&["hv", "dapi", "gsk_", "xai-", "pplx-", "fig", "atatt", "atctt", "atbb"], r"hv[bsr]\.[\w-]{24,}|dapi[0-9a-f]{32}|gsk_\w{40,}|xai-\w{60,}|pplx-\w{40,}|fig[dour][hr]?_[\w-]{36,}|AT(?:ATT|CTT)3[\w=+/-]{20,}|ATBB\w{20,}"),
    (&["sntry", "glsa_", "glc_", "hrku-", "pscale_", "nrak-", "dp."], r"sntry[a-z]_[\w=+/-]{20,}|glsa_\w{32,}|glc_[\w+/=]{32,}|HRKU-[\w-]{50,}|pscale_(?:tkn|pw|oauth)_[\w.=-]{32,}|NRAK-\w{27}|dp\.(?:pt|st|ct|sa)\.\w{40,}"),
    // A bot of Discord. Then the key of Mailgun that signs.
    (&["."], r"[MNO][\w-]{23,27}\.[\w-]{6}\.[\w-]{27,}"),
    (&["-"], r"[0-9a-f]{32}-[0-9a-f]{8}-[0-9a-f]{8}"),
];
/// First the ones that look at names, and then the ones that know what is private by itself.
fn forms() -> &'static [Vec<Form>; 2] {
    static ALL: OnceLock<[Vec<Form>; 2]> = OnceLock::new();
    ALL.get_or_init(|| {
        let form = |what, hints, find: &str, is| Form { what, hints, find: Regex::new(find).expect("a pattern of ours"), value: None, is };
        let after = |what, hints, find: &str, value: Read, is| Form { value: Some(value), ..form(what, hints, find, is) };
        let any = |_: &str| true;
        const M: &str = r"\u{e000}-\u{e00f}";
        // In quotes, in quotes that are escaped, or in quotes that never close.
        let quoted = r#""""[\s\S]*?"""|\\+"(?:.*?)\\+"|"(?:[^"\\\n]|\\.|"")*"|'(?:[^'\\\n]|\\.|''|'\\'')*'|["'][^\n]*"#;
        // After a name: `:`, `=` or `=>`, with a line of its own for the value when that one goes further in.
        let next = r"[ \t]*(?:(?:(?:\\+r)?(?:\n|\\+n)[ \t]*)+[ \t](?:-[ \t]+)?)?(?:string\(\d+\)[ \t]*)?";
        let then = format!(r#"(?:\[\w*\])?[\\"'\]]*[ \t]*(?:=>|:=|[:=]){next}"#);
        let header = r"authorization|cookies?|\bx-[\w-]*(?:key|token|auth|secret)[\w-]*";
        let part = format!(r#"[^\s@<>"'(),;:=\[\]\\/|{M}]"#);
        let line = r"[ \t]*\n[ \t]*";
        let start = r"(?:^|[^A-Za-z0-9]|\\[nrt])";
        // The name of a field that ends in a short one. `inside`: what a name is made of there. `gap`: what is between its words.
        let short = |inside: &str, gap: &str| format!("(?:{inside}*(?:{gap}|{GLUED}|{TOLD}))?{SHORT}|{inside}*{HUMP}|{inside}*(?:redis|neo4j)[ _.-]?auth|-*_auth");
        let named = format!(r"(?:(?:{SECRET})[\w.-]*|{start}(?:{SHORT}|_auth|(?:redis|neo4j)[_-]?auth)|{GLUED}{SHORT}|(?-i:SSHPASS|PGPASS)|{HUMP})");
        let (in_quotes, in_line, in_pair, in_tag) = (short(r"[\w .-]", "[ _.-]"), short(r"[\w :.-]", "[ :_.-]"), short(r#"[^"'\n]"#, r#"[^A-Za-z0-9"'\n]"#), short(r"[\w:.-]", "[:_.-]"));
        let in_key = short(r"[^=\n]", r"[^A-Za-z0-9=\n]");
        let comment = r"#(?:[^\n\\]|\\[^nr])*(?:\n|\\n)";
        // `key="DbPassword"`, inside a tag.
        let attribute = format!(r#"\b(?:name|key)\s*=\s*\\*["'](?:[^"'\n]*(?:{SECRET}|authorization|cookie)[^"'\n]*|{in_pair})\\*["']"#);
        // `bob:x`, as a shell reads it: in quotes, with only the password in them, or bare. `bare`: what is before the `:` there.
        let login = |bare: &str| {
            let closed = [r#"\\+"[^"\n:]*:.*?\\+"\S*"#, r#"\\+'[^'\n:]*:.*?\\+'\S*"#, r#""(?:[^"\\:\n]|\\.)*:(?:[^"\\\n]|\\.)*"\S*"#, r"'[^':\n]*:[^'\n]*'\S*"].join("|");
            format!(r#"{closed}|["'][^"'\s:]*:[^\n]*|{bare}+:(?:{quoted})\S*|{bare}+:\S+"#)
        };
        let names = vec![
            form("private key", &["private key"], r"(?i)(-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----)", any),
            // An object of PHP says who may see a field: `[password:protected] => x`, `["password":"Db":private]=>`.
            after("password", &["protected]", "private]"], &format!(r#"(?i)\[\\*["']?(?:[\w .-]*(?:{SECRET}|authorization|cookie)[\w .-]*|{in_quotes})\\*["']?(?::[\w\\"']+)?:(?:protected|private)\][ \t]*=>{next}"#), read::value, said),
            // The row of a database that is there already: `Key (token)=(x) already exists.`
            after("password", &[")=("], &format!(r"(?i)\((?:[^=\n]*(?:{SECRET}|authorization|cookie)[^=\n]*|(?:{in_key}|[^=\n]*_auth)(?:[^\w=\n][^=\n]*)?)\)=\("), read::key, said),
            // To the end of the line: what comes after a header is part of it more often than not.
            after("authorization", &["authorization", "cookie", "x-"], &format!(r"(?i)(?:{header}){then}"), read::header, said),
            form("password", &["://"], r#"(?i)[a-z][a-z0-9+.-]*://([^\s/"'<>@:]*:[^\s"'<>]*|[^\s/"'<>@]+)@"#, said),
            after("password", SECRETS, &format!(r"(?i){named}{then}"), read::value, said),
            after("password", NAMES, &format!(r#"(?i)(?:--[\w.-]*(?:{SECRET}|cookie|authorization|_auth|(?:redis|neo4j)-?auth)[\w.-]*|(?:^|[^\w-])--?(?:[\w.-]*[_.-]|{GLUED}|{TOLD}|store|key)?{SHORT}) +"#), read::value, said),
            // With an `=`, or with quotes around both, to say what they are.
            after("password", &["sshpass", "pgpass", "api.key"], &format!(r#"(?i)(?:{TOLD}pass|api\.key)["']?[ \t]*=>?[ \t]*"#), read::value, said),
            after("password", &["sshpass", "pgpass", "api.key"], &format!(r#"(?i)\\*["'][\w.-]*(?:{TOLD}pass|api\.key)\\*["'][ \t]*:[ \t]*"#), read::text, said),
            // The address of a database, as Go writes it.
            form("password", &["@tcp(", "@unix("], r"(?i)([\w.%-]+:\S+?)@(?:tcp|unix)\(", said),
            // SQL. In small letters `identified by 'x'` is also English.
            form("password", &["identified"], r#"IDENTIFIED(?:[ \t]+WITH[ \t]+\S+)?[ \t]+BY[ \t]+(?:PASSWORD[ \t]+)?('(?:[^'\n]|'')*')"#, said),
            form("password", &["password"], r"(?i)\bwith[ \t]+(?:encrypted[ \t]+)?password[ \t]+('(?:[^'\n]|'')*')", said),
            after("password", &["password"], r"\bPASSWORD\s+|(?i)\b(?:create|alter)\s+(?:role|user)\s[^;]*?\bpassword\s+", read::text, said),
            // A pair: `('password', 'x')`. In a list the next word may be another name, so there it has to look like a value.
            after("password", NAMES, &format!(r#"(?i)\([ \t]*(?:b|u)?\\*["'](?:[\w .-]*(?:{SECRET}|authorization|cookie)[\w .-]*|{in_quotes})\\*["'][ \t]*,[ \t]*"#), read::second, said),
            after("password", NAMES, &format!(r#"(?i)\\*["'](?:[\w .-]*(?:{SECRET}|authorization|cookie)[\w .-]*|{in_quotes})\\*["'][ \t]*,\s*"#), read::text, numbered),
            after("password", &["value"], &format!(r#"(?i)\\*["'](?:name|key)\\*["'][ \t]*:[ \t]*\\*["'](?:[^"'\n]*(?:{SECRET}|authorization|cookie)[^"'\n]*|{in_pair})\\*["'][ \t]*,\s*\\*["']value\\*["'][ \t]*:[ \t]*"#), read::text, said),
            after("password", &["value"], &format!(r#"(?i)<(?:[\w:.-]*(?:{SECRET}|authorization|cookie)[\w:.-]*|{in_tag})\s[^<>]*?\bvalue\s*=\s*"#), read::text, said),
            // The name in one attribute and the value in another, whichever comes first.
            after("password", &["value"], &format!(r#"(?i)<[^<>]*?{attribute}[^<>]*?\bvalue\s*=\s*"#), read::text, said),
            form("password", &["value"], &format!(r#"(?i)<[^<>]*?\bvalue\s*=\s*(\\+"[^"\n]*\\+"|"[^"\n]*"|'[^'\n]*')[^<>]*?{attribute}"#), said),
            after("password", &["name", "key"], &format!(r#"(?i)<[^<>]*?{attribute}(?:[^<>]*[^<>/])?>"#), read::tagged, said),
            // The same in YAML, on two lines, and in an object that Node.js prints: `{{ name: 'password', value: 'x' }}`.
            after(
                "password",
                &["value"],
                &format!(r#"(?i)(?:^|[\s{{,-]|\\n)(?:name|key)[ \t]*:[ \t]*["']?(?:[\w :.-]*(?:{SECRET}|authorization|cookie)[\w :.-]*|{in_line})["']?[ \t]*(?:,|\n|\\n|{comment})(?:\s|\\n|{comment})*value[ \t]*:[ \t]*"#),
                read::line,
                said,
            ),
            form("password", &["<![cdata["], &format!(r"(?i)<(?:[\w:.-]*(?:{SECRET}|authorization|cookie)[\w:.-]*|{in_tag})(?:\s[^<>]*)?>\s*<!\[CDATA\[([\s\S]*?)(?:\]\]>|$)"), said),
            form("password", &["</"], &format!(r"(?i)<(?:[\w:.-]*(?:{SECRET}|authorization|cookie)[\w:.-]*|{in_tag})(?:[ \t][^<>\n]*)?>([^<]+)</"), said),
            // The signature of an address is what opens it.
            form("password", &["sig=", "signature=", "hmac="], r#"(?i)[?&;](?:sig|signature|x-amz-signature|x-goog-signature|hmac)=([^&\s"'<>\\]{8,})"#, said),
            form("password", &["-u", "--user"], &format!(r#"(?:^|[^\w-])(?:-u|--user)[ =]+({})"#, login(r"[^\s:]")), said),
            // The same with nothing between them, or after other letters of curl that take no value: `-ubob:x`, `-sSu bob:x`.
            form("password", &["curl"], &format!(r#"(?:^|[^\w-])-[sSfgikLlnNqvaGIO#0-9]*[uU][ =]*({})"#, login(r#"[^\s:"']"#)), said),
            after("password", &["sshpass"], r#"\bsshpass[ \t]+(?:-[vV]+[ \t]+|-P[ \t]*(?:"[^"\n]*"|'[^'\n]*'|\S+)[ \t]+)*-p[ \t]*"#, read::value, said),
            form("authorization", &["bearer", "basic"], r#"(?i)\b(?:bearer|basic) +[\\"']*([A-Za-z0-9._~+/=-]{8,})"#, odd),
        ];
        let mut all: Vec<Form> = Vec::new();
        all.extend(TOKENS.iter().map(|(hints, find)| form("token", *hints, &format!("{start}({find})"), any)));
        all.extend([
            form("token", &["sk-"], &format!(r"{start}(sk-[\w-]{{20,}})"), odd),
            form("token", &["hooks.slack.com", "/api/webhooks/", "webhook.office.com"], r#"(?i)(?:hooks\.slack\.com/(?:services|workflows|triggers)|discord(?:app)?\.com/api/webhooks|webhook\.office\.com)/([^\s"'<>\\]+)"#, said),
            form("email", &["@"], &format!(r"({part}+@{part}+\.[A-Za-z\u{{a1}}-\u{{d7ff}}]{{2,}})"), any),
            // Broken by the width of a line. Code also puts an `@` at the start of one, so here the end has to be a known one.
            form("email", &["@"], &format!(r"(?i)({part}+(?:{line}@|@{line}|@{part}+{line}){part}*\.(?:com|net|org|edu|gov|info|dev|io|co|br|pt|me|ai)(?:\.[a-z]{{2}})?)(?:[^\w.-]|\.?$|\.\s)"), any),
            form("cnpj", &["/"], r"(?i)\b([0-9A-Z]{2}\.[0-9A-Z]{3}\.[0-9A-Z]{3}/[0-9A-Z]{4}[-–—]\d{2})\b", any),
            form("cnpj", &[""], r"(?i)\b([0-9A-Z]{12}\d{2})\b", cnpj),
            // Next to its name, a number in any form.
            form(
                "number",
                &["cpf", "cnpj", "phone", "tel", "celular", "whatsapp", "mobile", "fone"],
                r#"(?i)(?:^|[^a-z])(?:cpf|cnpj|phone|telephone|telefone|tel|celular|whatsapp|mobile|fone)(?:[ _-]?(?:number|numero|número))?[\\"']*[ \t]*[:=#]?[ \t]*[\\"']*(\+?\(?\d[\d ().\-–—_/]{6,22}\d)"#,
                |s| s.bytes().filter(u8::is_ascii_digit).count() >= 8,
            ),
        ]);
        [names, all]
    })
}
/// A value, and not a mark of ours or a word that says there is none.
fn said(v: &str) -> bool {
    // None of these words is long, and to look at all of a long one takes time.
    if v.len() > 100 {
        return v.contains(|c: char| !c.is_whitespace());
    }
    let bare = v.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let none = ["", "null", "undefined", "none", "nil", "true", "false", "missing", "required", "invalid", "expired", "empty", "at", "string", "object", "line", "jwt", "yes", "no", "not"];
    !none.contains(&bare.as_str())
}
/// Not a common word: it has a number, or letters of both sizes in the middle.
fn odd(v: &str) -> bool {
    let inside = v.get(1..).unwrap_or("");
    v.contains(|c: char| c.is_ascii_digit() || c == '=') || (inside.contains(|c: char| c.is_ascii_uppercase()) && v.contains(|c: char| c.is_ascii_lowercase()))
}
fn numbered(v: &str) -> bool {
    let start = v.trim_start_matches(['"', '\'']);
    // A name is not as long as this.
    v.len() > 400 || v.contains(|c: char| c.is_ascii_digit()) || ["bearer ", "basic "].iter().any(|s| start.get(..s.len()).is_some_and(|v| v.eq_ignore_ascii_case(s)))
}

/// What goes: from where, to where, and what it is.
type Piece = (usize, usize, &'static str);
impl Form {
    fn look(&self, text: &str, found: &mut Vec<Piece>) {
        let (mut at, before, page) = (0, found.len(), Page::of(text));
        while let Some((c, name)) = self.find.captures_at(text, at).and_then(|c| c.get(0).map(|m| (c, m.range()))) {
            // The value of a name may be, or have inside, the name of what is private: `credentials: { password: "x y" }`. So the
            // search goes on from the last sign of this name, and not from the end of its value.
            let resume = if self.value.is_some() { text[..name.end].char_indices().next_back().map_or(0, |(i, _)| i) } else { name.end };
            at = resume.max(name.start + text[name.start..].chars().next().map_or(1, char::len_utf8));
            let value = self.value.map_or_else(|| c.get(1).map(|m| (m.start(), m.end())), |read| read(&page, name.end));
            if let Some((from, to)) = value.filter(|v| (self.is)(&text[v.0..v.1])) {
                match found[before..].last_mut() {
                    Some(last) if name.start < last.1 => last.1 = last.1.max(to),
                    _ => found.push((from, to, self.what)),
                }
            }
            if at > text.len() {
                break;
            }
        }
    }
}
/// Puts the marks, and says how many.
fn cut(text: &str) -> (String, i64) {
    let small = text.to_ascii_lowercase();
    let there = |f: &&Form| f.hints.iter().any(|h| small.contains(h));
    let [names, others] = forms();
    // All of these look at the same text. If one took its piece out before the next one looked, it could take the name that the
    // next one needs, and leave the password.
    let mut found = vec![];
    names.iter().filter(there).for_each(|f| f.look(text, &mut found));
    let found = joined(found);
    let (mut text, mut n) = (marked(text, &found), found.len());
    for f in others.iter().filter(there) {
        let mut found = vec![];
        f.look(&text, &mut found);
        n += found.len();
        text = marked(&text, &found);
    }
    let found = numbers(&text);
    (marked(&text, &found), (n + found.len()) as i64)
}
/// In the order of the text, with the ones that share a part made one. It is what the first form that found it says.
fn joined(found: Vec<Piece>) -> Vec<Piece> {
    let mut found: Vec<_> = found.into_iter().enumerate().collect();
    found.sort_by_key(|(_, p)| p.0);
    let mut all: Vec<(usize, Piece)> = vec![];
    for (n, p) in found {
        match all.last_mut() {
            Some((first, last)) if p.0 < last.1 => {
                last.1 = last.1.max(p.1);
                if n < *first {
                    (*first, last.2) = (n, p.2);
                }
            }
            _ => all.push((n, p)),
        }
    }
    all.into_iter().map(|(_, p)| p).collect()
}
fn marked(text: &str, found: &[Piece]) -> String {
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    for (from, to, what) in found {
        out += &text[at..*from];
        out.push(mark(what));
        at = *to;
    }
    out + &text[at..]
}

// ---- numbers that are of somebody ----
/// Looks at each row of groups of digits, and at every part of it from group to group, the longest first. So a year before a card
/// does not hide it.
fn numbers(text: &str) -> Vec<(usize, usize, &'static str)> {
    static ROW: OnceLock<[Regex; 3]> = OnceLock::new();
    let [row, group, uuid] = ROW.get_or_init(|| [r"\d+(?:[ \t\n().\-–—_·/]{1,4}\d+)*", r"\d+", r"(?i)[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}"].map(|p| Regex::new(p).expect("a pattern of ours")));
    let ids: Vec<_> = uuid.find_iter(text).map(|m| m.range()).collect();
    let mut found = vec![];
    for r in row.find_iter(text) {
        if r.len() < 9 || ids.iter().any(|u| u.start < r.end() && r.start() < u.end) {
            continue;
        }
        let groups: Vec<_> = group.find_iter(r.as_str()).map(|g| (r.start() + g.start(), r.start() + g.end())).collect();
        let mut i = 0;
        while i < groups.len() {
            let from = groups[i].0;
            let hit = (i..groups.len().min(i + 8)).rev().find_map(|j| whose(text, &groups[i..=j]).map(|what| (j, groups[j].1, what)));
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
/// What the number made of these groups of digits is, from the way it is written.
fn whose(text: &str, groups: &[(usize, usize)]) -> Option<&'static str> {
    let (from, to) = (groups[0].0, groups[groups.len() - 1].1);
    let (before, after) = (&text[..from], &text[to..]);
    let sizes: Vec<usize> = groups.iter().map(|g| g.1 - g.0).collect();
    let count: usize = sizes.iter().sum();
    if !(8..=19).contains(&count) {
        return None;
    }
    let d: Vec<u32> = text[from..to].chars().filter_map(|c| c.to_digit(10)).collect();
    // What is between the groups, with one dash for all dashes and no space around it. `loose`: it had more than that.
    let raw: Vec<&str> = groups.windows(2).map(|g| &text[g[0].1..g[1].0]).collect();
    let gaps: Vec<String> = raw.iter().map(|g| g.chars().filter(|c| !c.is_whitespace()).map(|c| if "–—".contains(c) { '-' } else { c }).collect::<String>()).map(|g| if g.is_empty() { " ".into() } else { g }).collect();
    let lines = raw.iter().filter(|g| g.contains('\n')).count();
    let loose = lines > 0 || raw.iter().any(|g| g.chars().count() > 1);
    let (single, only) = (gaps.iter().all(|g| g.chars().count() == 1), |of: &str| gaps.iter().all(|g| g.chars().all(|c| of.contains(c))));
    let bare = sizes.len() == 1;
    let (left, right) = (before.chars().next_back(), after.chars().next());
    let glued = [left, right].into_iter().flatten().any(char::is_alphanumeric);
    // 0.3333333333333333 is a measure. More than one line is a list.
    if bare && before.strip_suffix('.').is_some_and(|b| b.ends_with(|c: char| c.is_ascii_digit())) || lines > 1 {
        return None;
    }
    let even = gaps.windows(2).all(|g| g[0] == g[1]) && only(" -._");
    // Inside a longer code of letters from a to f, one in ten would pass.
    let hex = [left, right].into_iter().flatten().any(|c| c.is_ascii_hexdigit());
    if count >= 13 && (2..=6).contains(&d[0]) && even && (bare || sizes[0] == 4) && !hex && luhn(&d) {
        return Some("card");
    }
    if count == 14 && single {
        let formal = !loose && !glued && gaps.iter().any(|g| g == "/") && (sizes == [2, 3, 3, 4, 2] && only("./- ") || sizes == [8, 4, 2] && only("/-"));
        if formal || cnpj(&digits(&d)) {
            return Some("cnpj");
        }
    }
    if count == 11 && single {
        let three = sizes == [3, 3, 3, 2];
        // Four groups with only dots are an address of a network.
        let network = only(".") && groups.iter().all(|g| text[g.0..g.1].parse::<u16>().is_ok_and(|n| n < 256));
        // Written the usual way it is one even when it is mistyped. In any other way it has to be right.
        if three && !loose && !glued && gaps == [".", ".", "-"] || (three && !network || bare || sizes == [9, 2]) && cpf(&d) {
            return Some("cpf");
        }
    }
    if glued || lines > 0 || gaps.iter().any(|g| g == "/") {
        return None;
    }
    let open = before.ends_with('(');
    let plus = before.trim_end_matches('(').ends_with('+') && d[0] != 0 && count <= 15;
    // Brazil, with or without the code of the country.
    let brazil = |d: &[u32], sizes: &[usize]| {
        let area = d.len() >= 10 && d[0] > 0 && d[1] > 0;
        let mobile = d.len() == 11 && d[2] == 9;
        let fixed = d.len() == 10 && (2..=5).contains(&d[2]) && sizes.len() > 1;
        let shape = [&[11][..], &[2, 9], &[2, 5, 4], &[2, 1, 4, 4], &[7, 4], &[2, 8], &[2, 4, 4], &[6, 4]].contains(&sizes);
        // 30.987654321 is a measure too.
        area && (mobile || fixed) && shape && !(sizes == [2, 9] && only("."))
    };
    let abroad = d.starts_with(&[5, 5]) && (if sizes[0] == 2 { brazil(&d[2..], &sizes[1..]) } else { sizes[0] == 13 && brazil(&d[2..], &[11]) });
    // Without the area. When it has no dash either, what comes after may say that it is an amount.
    let amount = ["b", "bytes", "kb", "ns", "us", "µs", "ms", "s", "rows", "times"].contains(&after.trim_start().split(|c: char| !c.is_alphabetic()).next().unwrap_or(""));
    let local = d[0] == 9 && (sizes == [5, 4] && only("-") || bare && count == 9 && d[1] > 0 && !amount);
    let american = (sizes == [3, 3, 4] && d[0] > 1 && d[3] > 1 || sizes == [1, 3, 3, 4] && d[0] == 1 && d[1] > 1) && (open || !only(" "));
    (plus || brazil(&d, &sizes) || abroad || local || american).then_some("phone")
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
    checked(&s.to_ascii_uppercase().bytes().map(|b| u32::from(b) - 48).collect::<Vec<_>>(), 9)
}

// ---- written in another way ----
/// How many times a text may be written in another way inside another. Past this it is refused, and not read.
const LAYERS: usize = 4;
/// The signs that have a name in HTML and matter here.
const NAMED: [(&str, &str); 14] =
    [("commat", "@"), ("period", "."), ("colon", ":"), ("equals", "="), ("sol", "/"), ("hyphen", "-"), ("dash", "-"), ("lowbar", "_"), ("quot", "\""), ("apos", "'"), ("lt", "<"), ("gt", ">"), ("nbsp", " "), ("amp", "&")];
/// `%40`, `\u0040`, `\x40`, `&#64;`, `&#x40;` and `&commat;`, also inside each other. A number needs no `;` at its end, as in
/// a browser. `None`: there was nothing to read.
/// An error: there are too many layers.
fn decoded(text: &str) -> Result<Option<String>, ()> {
    static CODES: OnceLock<Regex> = OnceLock::new();
    if !text.contains(['%', '\\', '&']) {
        return Ok(None);
    }
    let codes = CODES.get_or_init(|| Regex::new(r"(?i)(?:%[0-9a-f]{2})+|\\+u(?:\{([0-9a-f]{1,6})\}|([0-9a-f]{4}))|\\+x([0-9a-f]{2})|&#x([0-9a-f]{1,8});?|&#(\d{1,9});?|&([a-z]{2,6});").expect("a pattern of ours"));
    let mut now = text.to_string();
    for layer in 0.. {
        let next = codes
            .replace_all(&now, |c: &regex_lite::Captures| {
                let whole = &c[0];
                if whole.starts_with('%') {
                    let bytes: Vec<u8> = whole.split('%').skip(1).filter_map(|h| u8::from_str_radix(h, 16).ok()).collect();
                    return String::from_utf8_lossy(&bytes).into_owned();
                }
                if let Some(name) = c.get(6) {
                    let name = name.as_str().to_ascii_lowercase();
                    return NAMED.iter().find(|(n, _)| *n == name).map_or(whole, |(_, sign)| sign).to_string();
                }
                let hex = (1..=4).find_map(|i| c.get(i)).map(|m| u32::from_str_radix(m.as_str(), 16));
                let n = hex.or(c.get(5).map(|m| m.as_str().parse()));
                n.and_then(Result::ok).and_then(char::from_u32).map_or(whole.to_string(), String::from)
            })
            .into_owned();
        if next == now {
            break;
        }
        if layer == LAYERS {
            return Err(());
        }
        now = next;
    }
    Ok((now != text).then(|| visible(&now)))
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
        let hides = decoded(w.as_str()).ok().flatten().is_some_and(|t| cut(&t).1 > 0)
            || w.len() >= 16 && chunk.find_iter(w.as_str()).flat_map(|c| [c.as_str()].into_iter().chain(c.as_str().split('/').filter(move |p| p.len() >= 16 && p.len() < c.len()))).filter_map(base64).any(|t| cut(&visible(&t)).1 > 0);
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
mod mixed;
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
    fn hex(n: usize) -> String {
        "3f9a1c7be2d84056".chars().cycle().take(n).collect()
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
            long("sq0atp-", 22),
            long("APP_USR-1234567890123456-123012-", 40),
            long("$aact_prod_", 60),
            long("ak_live_", 30),
            long("SK", 0) + &hex(32),
            long("key-", 0) + &hex(32),
            format!("{}-{}-{}", hex(32), hex(8), hex(8)),
            long("sbp_", 0) + &hex(40),
            long("sb_secret_", 31),
            long("ntn_", 46),
            long("lin_api_", 40),
            long("hvs.", 90),
            long("dapi", 0) + &hex(32),
            long("gsk_", 52),
            long("xai-", 80),
            long("dckr_pat_", 27),
            long("figd_", 40),
            long("ATATT3xFfGF0", 100),
            format!("{}.{}.{}", long("M", 23), long("", 6), long("", 38)),
            long("sntrys_", 60),
            format!("{}8Q~{}", long("", 3), long("", 34)),
        ] {
            is(&format!("Refused ({t}) by the server"), "Refused ([removed: token]) by the server");
            is(&format!("{t}\nnext line"), "[removed: token]\nnext line");
            is(&format!("a\\n{t}"), "a\\n[removed: token]");
        }
        // The address of a bot of Telegram has its token after a word, with nothing between them: both go.
        let bot = format!("7123456789:{}", long("", 35));
        is(&format!("request to https://api.telegram.org/bot{bot}/sendMessage failed"), "request to https://api.telegram.org/[removed: token]/sendMessage failed");
        is(&format!("https://x.webhook.office.com/webhookb2/{}@{}/IncomingWebhook/{}", hex(32), hex(32), hex(32)), "https://x.webhook.office.com/[removed: token]");
        is(&format!("https://x.blob.core.windows.net/a?sv=2026&sig={}%3D&se=1", long("", 43)), "https://x.blob.core.windows.net/a?sv=2026&sig=[removed: password]&se=1");
        is(&format!("https://s3.example.com/x?X-Amz-Signature={}", hex(64)), "https://s3.example.com/x?X-Amz-Signature=[removed: password]");
        is(&format!("AccountName=x;AccountKey={}==", long("", 86)), "AccountName=x;AccountKey=[removed: password]");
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
            (format!("AWS Secret Access Key: {p}"), "AWS Secret Access Key: [removed: password]".into()),
            (format!("[password] => {p}\n)"), "[password] => [removed: password]\n)".into()),
            (format!("[\"password\"]=>\n  string(7) \"{p}\""), "[\"password\"]=>\n  string(7) [removed: password]".into()),
            (format!("<password>{p}</password>"), "<password>[removed: password]</password>".into()),
            (format!("<w:Password Type=\"x\">{p}</w:Password>"), "<w:Password Type=\"x\">[removed: password]</w:Password>".into()),
            (format!("password      = {p}"), "password      = [removed: password]".into()),
            (format!("password:\n  {p}"), "password:\n  [removed: password]".into()),
            ("('password', 'x')".into(), "('password', [removed: password])".into()),
            (format!("[ 'Authorization', 'Bearer {p}' ]"), "[ 'Authorization', [removed: password] ]".into()),
            (format!("{{\"name\":\"password\",\"value\":\"{p}\"}}"), "{\"name\":\"password\",\"value\":[removed: password]}".into()),
            (format!("cookies: {{ sid: '{p}' }} x"), "cookies: [removed: authorization] x".into()),
            (format!("PHPSESSID={p}"), "PHPSESSID=[removed: password]".into()),
            (format!("connect.sid={p}"), "connect.sid=[removed: password]".into()),
            // Whoever writes a mark, or something that turns into one, hides nothing with it.
            (format!("password=\"[removed: {p}\""), "password=[removed: password]".into()),
            (format!("password: \"{p} [removed: token]\""), "password: [removed: password]".into()),
            (format!("password=\"{p} http://u:abc@h\""), "password=[removed: password]".into()),
            (format!("password=\"\u{e002}{p}\""), "password=[removed: password]".into()),
        ] {
            is(&text, &clean);
        }
        let key = |end: &str| format!("before -----BEGIN RSA {}-----\n{}\n{end} after", "PRIVATE KEY", long("", 60));
        is(&key(&format!("-----END RSA {}-----", "PRIVATE KEY")), "before [removed: private key] after");
        assert_eq!(clean(&key("")), None, "half a key cannot be cut out");
    }
    #[test]
    fn a_short_name_of_a_password() {
        let p = ["hun", "ter2"].concat();
        let gone = "[removed: password]";
        for text in [
            "DB_PASS=? DB_HOST=db",
            "SMTP_PASS=?",
            "export MYSQL_PASS=?\nnext",
            "MAIL_PASS: ?",
            "redis_pass = ?",
            "db.pass=?",
            "db-pass := ?",
            "pass: ?",
            "PASS=?",
            "$pass = ?\n",
            "pass:\n  ?",
            "a\\npass=?",
            "dbpass=?",
            "smtpPass: ?",
            "[pass] => ?\n)",
            "[\"pass\"]=>\n  string(7) \"?\"",
            "auth: { user: 'loja', pass: \"?\" }",
            "{\"user\":\"loja\",\"pass\":\"?\"}",
            "{\"user\":\"loja\",\"smtp_pass\": \"?\", \"port\": 25}",
            "'pass' => \"?\", 'port' => 25",
            "('pass', \"?\")",
            "(\"smtp_pass\", \"?\")",
            "[\"pass\", \"?\"]",
            "[\"--db-pass\", \"?\"]",
            "{\"name\":\"DB_PASS\",\"value\":\"?\"}",
            "<pass>?</pass>",
            "<smtp_pass type=\"x\">?</smtp_pass>",
            "<dbPass>?</dbPass>",
            "run --pass ? now",
            "run --pass=?",
            "run --db-pass ? now",
            "keytool -storepass ? -list",
            // Others that are a password too.
            "REDIS_AUTH=?",
            "//registry.example/:_auth=?",
            "auth_key=?",
            "{\"authKey\": \"?\"}",
            "DB_PW=?",
            "passe: ?",
            "mot de passe: ?",
            "palavra-passe = ?",
            "contraseña: ?",
            "CONTRASEÑA=?",
            "contrasena: ?",
            "chave de acesso: ?",
            "chave_api=?",
            "sshpass -p ? ssh db",
            "sshpass -v -p? ssh db",
            // Two that are also a program and a file, and two of a directory of people.
            "SSHPASS=? ssh db",
            "SSHPASS: ?",
            "sshpass=?",
            "export PGPASS=?",
            "{\"PGPASS\": \"?\"}",
            "pgpass = ?",
            "bindpw=?",
            "bindpw: ?",
            "ldapsearch -bindpw ? -b x",
            "ldappass=?",
            "NEO4J_AUTH=?",
            "Passwort: ?",
            "spring.ai.api.key=?",
        ] {
            is(&text.replace('?', &p), &text.replace("\"?\"", gone).replace('?', gone));
        }
        is(&format!("APP_KEY=base64:{}=", long("", 43)), "APP_KEY=[removed: password]");
        is(&format!("run --password '{p} and more' now"), "run --password [removed: password] now");
        let curl = |rest: &str| ["cu", "rl ", rest].concat();
        for (said, left) in [("-ubob:? http://x", "-u"), ("-sSubob:? http://x", "-sSu"), ("-sSu bob:? http://x", "-sSu "), ("-u'bob:?' http://x", "-u")] {
            is(&curl(&said.replace('?', &p)), &curl(&format!("{left}{gone} http://x")));
        }
        is(&curl("-XPUT -HAccept:x http://x:80/a"), &curl("-XPUT -HAccept:x http://x:80/a"));
    }
    /// The name in one place and the value in another, and a password with spaces: no half of it stays.
    #[test]
    fn a_password_that_is_not_right_after_its_name() {
        let (p, gone) = (["hun", "ter2"].concat(), "[removed: password]");
        for (text, clean) in [
            ("<property name=\"password\" value=\"?\"/>", "<property name=\"password\" value=~/>"),
            ("<add key=\"DbPassword\" value=\"?\"/>", "<add key=\"DbPassword\" value=~/>"),
            ("<add key='DbPass' value='two ?' />", "<add key='DbPass' value=~ />"),
            ("<add value=\"?\" key=\"DbPassword\"/>", "<add value=~ key=\"DbPassword\"/>"),
            ("<property\n  name=\"smtp.pass\"\n  value=\"?\"/>", "<property\n  name=\"smtp.pass\"\n  value=~/>"),
            ("\"<add key=\\\"DbPassword\\\" value=\\\"two ?\\\"/>\"", "\"<add key=\\\"DbPassword\\\" value=~/>\""),
            ("<a name=\"x\" value=\"1\"/><a name=\"token\" value=\"?\"/>", "<a name=\"x\" value=\"1\"/><a name=\"token\" value=~/>"),
            ("env:\n  - name: DB_PASSWORD\n    value: ?\n  - name: PORT\n    value: 80", "env:\n  - name: DB_PASSWORD\n    value: ~\n  - name: PORT\n    value: 80"),
            ("- name: \"SMTP_PASS\" # the shop\n  value: \"two ?\"\n", "- name: \"SMTP_PASS\" # the shop\n  value: ~\n"),
            ("- name: API_KEY\n  value: two ?\n", "- name: API_KEY\n  value: ~\n"),
            ("- name: DB_PASSWORD\\n  value: ?\\n- name: PORT", "- name: DB_PASSWORD\\n  value: ~\\n- name: PORT"),
            ("[ { name: 'password', value: '?', id: 7 } ]", "[ { name: 'password', value: ~, id: 7 } ]"),
            ("<password><![CDATA[?]]></password>", "<password><![CDATA[~]]></password>"),
            ("<db:Pass kind=\"x\">\n  <![CDATA[a<b> ?]]>\n</db:Pass>", "<db:Pass kind=\"x\">\n  <![CDATA[~]]>\n</db:Pass>"),
            ("<password><![CDATA[?", "<password><![CDATA[~"),
            ("run -u 'bob:two ?' now", "run -u ~ now"),
            ("run -u \"bob:two ?\" now", "run -u ~ now"),
            ("run -u bob:'two ?' now", "run -u ~ now"),
            ("run --user \"bob:two ?\" now", "run --user ~ now"),
            ("run --user='bob:two ?' now", "run --user=~ now"),
            ("\"run -u \\\"bob:two ?\\\" now\"", "\"run -u ~ now\""),
            ("run -u \"bob\":\"two ?\" now", "run -u ~ now"),
            ("run -u bob:? now", "run -u ~ now"),
            ("run -u 'bob:two ? never closed", "run -u ~"),
            ("open root:?@tcp(127.0.0.1:3306)/shop", "open ~@tcp(127.0.0.1:3306)/shop"),
            ("CREATE USER shop WITH PASSWORD '?'", "CREATE USER shop WITH PASSWORD ~"),
            ("alter role shop with encrypted password 'it''s ?';", "alter role shop with encrypted password ~;"),
            ("CREATE USER 'shop'@'%' IDENTIFIED BY '?'", "CREATE USER 'shop'@'%' IDENTIFIED BY ~"),
            ("IDENTIFIED WITH caching_sha2_password BY '?'", "IDENTIFIED WITH caching_sha2_password BY ~"),
        ] {
            is(&text.replace('?', &p), &clean.replace('~', gone));
        }
        let curl = |rest: &str| ["cu", "rl ", rest].concat();
        for (said, left) in [("-u 'bob:two ?' http://x", "-u "), ("-sSu\"bob:two ?\" http://x", "-sSu"), ("-U bob:'two ?' http://x", "-U ")] {
            is(&curl(&said.replace('?', &p)), &curl(&format!("{left}{gone} http://x")));
        }
    }
    /// The value of a name may be another name, with the password after it. And the ways to write a value that take more than a word.
    #[test]
    fn a_name_right_after_another() {
        let (p, gone) = (["hun", "ter2"].concat(), "[removed: password]");
        for (text, clean) in [
            ("neo4j_auth:\n  password: ?", "neo4j_auth:\n  ~"),
            ("bindpw:\n  password: ?\nport: 1", "bindpw:\n  ~\nport: 1"),
            ("Passwort:\n  password: ?", "Passwort:\n  ~"),
            ("SSHPASS: password: ? x", "SSHPASS: ~ x"),
            ("secrets:\n  db_password: ?", "secrets:\n  ~"),
            ("credentials:\n  password: \"two ?\"", "credentials:\n  ~"),
            ("credentials:\n  user: bob\n  password: ?", "credentials:\n  ~ bob\n  password: ~"),
            ("credentials={'password': '?'}", "credentials=~}"),
            ("credentials: { user: 'bob', password: 'two ?' }", "credentials: { user: 'bob', password: ~ }"),
            ("Invalid credentials: password: ?", "Invalid credentials: ~"),
            ("--sshpass -p ? ssh db", "--sshpass ~ ~ ssh db"),
            // Three, four, and with something else at the end.
            ("token: secret: password: ? x", "token: ~ x"),
            ("a:\n  auth_key:\n    secrets:\n      pass: ?\nport: 1", "a:\n  auth_key:\n    ~\nport: 1"),
            ("secret=token=pw=?", "secret=~"),
            ("credentials: run -u 'bob:two ?' x", "credentials: ~ -u ~ x"),
            ("secret: postgres://bob:?@db/x", "secret: ~"),
            ("secret:\n  name: DB_PASSWORD\n  value: ?", "secret:\n  ~ DB_PASSWORD\n  value: ~"),
            ("password: Authorization: Bearer ?", "password: ~ [removed: authorization]"),
            // A password that has the form of a name and its value goes whole.
            ("password: abc:? x", "password: ~ x"),
            ("password=abc=? x", "password=~ x"),
            ("password=pass:? x", "password=~ x"),
            ("password=\"token=?: x\" x", "password=~ x"),
            // On the lines after it, with what YAML may say before.
            ("password: |\n  ?\n  ?\nport: 1", "password: |\n  ~\nport: 1"),
            ("- name: DB_PASSWORD\n  value: >-\n    two ?\n- name: PORT", "- name: DB_PASSWORD\n  value: >-\n    ~\n- name: PORT"),
            ("- name: DB_PASSWORD\n  value: |\n    ?\n  id: 1", "- name: DB_PASSWORD\n  value: |\n    ~\n  id: 1"),
            ("- name: DB_PASSWORD\n  # of the shop: new\n\n  value: ?", "- name: DB_PASSWORD\n  # of the shop: new\n\n  value: ~"),
            ("password: !vault |\n  1;AES\n  ?\nport: 1", "password: ~\nport: 1"),
            ("password: # new\n  ?", "password: ~"),
            ("password:\n\n  ?", "password:\n\n  ~"),
            // Quotes inside quotes, on many lines, and the ones that code has.
            ("password: 'it''s ?' x", "password: ~ x"),
            ("password: 'it is '' ?' x", "password: ~ x"),
            ("password = \"\"\"two\n?\n\"\"\" x", "password = ~ x"),
            ("password=b'two ?' x", "password=~ x"),
            ("(b'authorization', b'Bearer ?')", "(b'authorization', ~)"),
            ("passwords: ['a b', 'two ?'] x", "passwords: ~ x"),
            ("{\"pgpass\":\"?\"}", "{\"pgpass\":~}"),
            ("{'sshpass': 'two ?', 'port': 1}", "{'sshpass': ~, 'port': 1}"),
            ("<password value=\"?\"/>", "<password value=~/>"),
            // The name in an attribute, and the value between the tags.
            ("<property name=\"connection.password\">?</property>", "<property name=\"connection.password\">~</property>"),
            ("<Parameter name=\"DbPassword\" type=\"String\">two ?</Parameter>", "<Parameter name=\"DbPassword\" type=\"String\">~</Parameter>"),
            ("<entry key='smtp.pass'>\n  ?\n</entry>", "<entry key='smtp.pass'>~</entry>"),
            ("<string name=\"api_key\">?</string><string name=\"title\">Shop</string>", "<string name=\"api_key\">~</string><string name=\"title\">Shop</string>"),
            ("<entry key=\"token\"><![CDATA[a<b ?]]></entry>", "<entry key=\"token\"><![CDATA[~]]></entry>"),
            ("<entry key=\\\"token\\\">?<\\/entry>", "<entry key=\\\"token\\\">~<\\/entry>"),
            // An object of PHP.
            ("[password:protected] => ?\n[port] => 1", "[password:~ => ~\n[port] => 1"),
            ("[pass:private] => ?", "[pass:~ => ~"),
            ("[token:Db:private] => ?", "[token:~ => ~"),
            ("[\"password\":protected]=>\n  string(7) \"?\"", "[\"password\":~\n  string(7) ~"),
            ("[\"smtp_pass\":\"App\\Mail\":private]=>\n  string(7) \"?\"", "[\"smtp_pass\":~]=>\n  string(7) ~"),
            // SQL, and what a database says of a row.
            ("CREATE ROLE app WITH LOGIN PASSWORD '?' VALID", "CREATE ROLE app WITH LOGIN PASSWORD ~ VALID"),
            ("ALTER USER app PASSWORD 'it''s ?';", "ALTER USER app PASSWORD ~;"),
            ("DETAIL: Key (token)=(?) already exists.", "DETAIL: Key (token)=(~) already exists."),
            ("Key (shop_id, lower(pass::text))=(7, a) ?) already exists.", "Key (shop_id, lower(pass:~) already exists."),
            ("Key (token)=(?) already exists.] [insert into sessions (token) values (:1)]", "Key (token)=(~) already exists.] [insert into sessions (token) values (:1)]"),
            ("create role app\n  with login password '?';", "create role app\n  with login password ~;"),
            // Cut before the end of the tag.
            ("<entry key=\"token\">?\n    at load (/srv/app/src/load.js:7:3)", "<entry key=\"token\">~\n    at load (/srv/app/src/load.js:7:3)"),
            // With colors, as a terminal gets them.
            ("password\u{1b}[39m: \u{1b}[32m'two ?'\u{1b}[39m, port: 1", "password: ~, port: 1"),
            ("\u{1b}[1;33mDB_PASS\u{1b}[0m=?", "DB_PASS=~"),
            ("password\\x1b[39m: \\x1b[32m'two ?'\\x1b[39m, port: 1", "password: ~, port: 1"),
            // As `tput bold` and `tput sgr0` write them.
            ("\u{1b}[1mDB_PASSWORD\u{1b}(B\u{1b}[m=?", "DB_PASSWORD=~"),
            ("\u{1b}[31mtoken\u{1b}(B\u{1b}[m: ?", "token: ~"),
            ("token\\x1b(B\\x1b[m: ?", "token: ~"),
            ("token\\033(B\\033[m: ?", "token: ~"),
            ("\\033[1mDB_PASSWORD\\033[m\\017=?$", "DB_PASSWORD=~"),
            ("token\\x1b[0m\\x0f: ?", "token: ~"),
            ("token\\u001b[m\\u000f: ?", "token: ~"),
            ("\\E[1mDB_PASSWORD\\E(B\\E[m=?", "DB_PASSWORD=~"),
            ("token\\u{1b}[39m\\u{f}: ?", "token: ~"),
            ("^[[1mDB_PASSWORD^[(B^[[m^O=?", "DB_PASSWORD=~"),
            ("DB_\\x1b[01;31m\\x1b[KPASSWORD\\x1b[m\\x1b[K=?", "DB_PASSWORD=~"),
            ("\u{1b}[password: ?", "[password: ~"),
        ] {
            is(&text.replace('?', &p), &clean.replace('~', gone));
        }
    }
    /// Each cookie of a list that has a line for each.
    #[test]
    fn a_list_of_cookies() {
        let p = ["hun", "ter2"].concat();
        for name in ["'set-cookie'", "\"Set-Cookie\"", "cookies"] {
            let text = format!("headers: {{\n  {name}: [\n    'sid={p}; Path=/',\n    'refresh={p}; Path=/',\n    'theme={p}'\n  ],\n  age: 1");
            is(&text, &format!("headers: {{\n  {name}: [removed: authorization]\n  ],\n  age: 1"));
        }
    }
    /// What `docs/doors.md` says that it does not know. When one of these changes, so does the page.
    #[test]
    fn what_it_does_not_know() {
        for text in [
            "if password == 'x1y2z3'",
            "Connect-Shop -Password x1y2z3",
            "api.key: x1y2z3",
            "pass1=x1y2z3",
            "create user shop identified by 'x1y2z3'",
            "<setting name=\"password\"><value>x1y2z3</value></setting>",
            "- value: x1y2z3\n  name: DB_PASSWORD",
        ] {
            is(text, text);
        }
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
            ("ana&#64example.com or ana&#064 example", "[removed: encoded] or ana&#064 example"),
            ("ana&commat;example.com", "[removed: encoded]"),
            ("ana&amp;commat;example.com", "[removed: encoded]"),
            ("ana@example\n.com.br, ana\n@example.com and", "[removed: email], [removed: email] and"),
            ("529.982.247–25 529_982_247_25 user52998224725", "[removed: cpf] [removed: cpf] user[removed: cpf]"),
            ("529.982.\n247-25 or 529.982.247.25", "[removed: cpf] or [removed: cpf]"),
            ("12abc34501de35 or 12.abc.345/01de-35", "[removed: cnpj] or [removed: cnpj]"),
            ("4111.1111.1111.1111 or 4111  1111  1111  1111", "[removed: card] or [removed: card]"),
            ("4111–1111–1111–1111 or 111.222.333—44", "[removed: card] or [removed: cpf]"),
            ("nothing was \u{e002}taken out", "nothing was taken out"),
            ("11 98765–4321 or 987654321.", "[removed: phone] or [removed: phone]."),
        ] {
            is(text, clean);
        }
        is(&general_purpose::STANDARD.encode("user ana@example.com failed"), "[removed: encoded]");
        assert_eq!(clean("password%3D x1y2z3"), None, "written in another way, across words");
        assert_eq!(clean(&format!("ana%{}40example.com", "25".repeat(8))), None, "too many layers to read");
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
            "TypeError: Cannot read properties of undefined (reading 'token')",
            "ReferenceError: password is not defined",
            "SyntaxError: Unexpected token '}' in JSON at position 1043",
            "Unexpected token: |\n  12 | const a = b || c\n     |           ^\n    at parse (/srv/app/src/parse.js:12:9)",
            "SyntaxError: Unexpected token: >\n  <Shop / >\n    at parse (/srv/app/src/parse.js:12:9)\n    at run (/srv/app/src/run.js:3:1)",
            "Expected token: >\n  let x = y\n    at 3:14",
            "<h2><a name=\"reset_password\">How to make another</a></h2><button name=\"reset_password\">Make another</button>",
            "Element <input name=\"password\"> is not visible\n    at click (/srv/app/src/login.js:12:9)\n    at run (/srv/app/src/run.js:3:1)",
            "<Field name=\"password\"> has to be in a form\n    at render (/srv/app/src/login.js:12:9)",
            "<Field name=\"password\">\n    at Field (/srv/app/src/Field.tsx:12:9)\n    at run (/srv/app/src/run.js:3:1)",
            "<textarea name=\"secret\">: element is not attached to the page",
            "alter user app: the password is too short",
            "<label><input name=\"password\"> Your password</label> <p key=\"title\">Shop</p>",
            "Key (id)=(48213) already exists. Key (shop_id, email)=(7, x) is not here",
            "ERROR: password column of PASSWORD type is not known",
            "[passed:protected] => 12 [name:private] => shop",
            "JsonWebTokenError: invalid token",
            "TokenExpiredError: jwt expired at 2026-12-30T10:20:30.987Z",
            "Invalid token:\n    at parse (/srv/app/src/parse.js:12:9)",
            "KeyError: 'password'",
            "KeyError: 'access_token'",
            "AttributeError: 'NoneType' object has no attribute 'session_id'",
            "ValueError: could not convert string to float: '12,5'",
            "TypeError: __init__() missing 1 required positional argument: 'api_key'",
            "django.db.utils.OperationalError: FATAL: password authentication failed for user \"app\"",
            "psycopg2.errors.UniqueViolation: duplicate key value violates unique constraint \"orders_pkey\" DETAIL: Key (id)=(1234567890) already exists.",
            "psycopg2.errors.NotNullViolation: null value in column \"token\" of relation \"sessions\" violates not-null constraint",
            "ERROR 1045 (28000): Access denied for user 'app'@'localhost' (using password: YES)",
            "MongoServerError: E11000 duplicate key error collection: shop.orders index: _id_ dup key: { _id: ObjectId('65a1b2c3d4e5f60718293a4b') }",
            "redis.exceptions.ResponseError: WRONGPASS invalid username-password pair or user is disabled.",
            "connect ECONNREFUSED 10.20.100.15:5432",
            "connect ETIMEDOUT 192.168.100.10:443",
            "getaddrinfo ENOTFOUND db.example.com",
            "Error: socket hang up at TLSSocket.socketOnEnd (node:_http_client:524:23)",
            "java.lang.NullPointerException: Cannot invoke \"com.example.shop.Token.getValue()\" because \"token\" is null",
            "Exception in thread \"main\" java.lang.OutOfMemoryError: Java heap space",
            "org.springframework.beans.factory.BeanCreationException: Error creating bean with name 'tokenService'",
            "java.sql.SQLException: ORA-12505, TNS:listener does not currently know of SID given in connect descriptor (CONNECT_DATA=(SID=ORCL))",
            "thread 'main' panicked at src/main.rs:42:17: index out of bounds: the len is 3 but the index is 7",
            "error[E0308]: mismatched types expected `Option<Token>`, found `Vec<Token>`",
            "panic: runtime error: invalid memory address or nil pointer dereference [signal SIGSEGV: segmentation violation code=0x1 addr=0x0 pc=0x4a5b6c]",
            "goroutine 18 [running]: main.(*Server).handle(0xc000123456, 0x1)",
            "System.NullReferenceException: Object reference not set to an instance of an object. at Shop.TokenStore.Get(String key) in /src/TokenStore.cs:line 88",
            "NoMethodError: undefined method `token' for nil:NilClass",
            "ActiveRecord::RecordNotFound: Couldn't find Order with 'id'=48213",
            "PHP Fatal error: Uncaught Error: Call to a member function getToken() on null in /var/www/src/Pay.php:77",
            "Undefined array key \"password\" in /var/www/login.php on line 12",
            "{\"error\":\"invalid_grant\",\"error_description\":\"Bad credentials\"}",
            "{\"code\":401,\"message\":\"Missing required header: Authorization\"}",
            "{\"fields\":[\"password\",\"email\",\"createdAt\"],\"message\":\"required\"}",
            "missing fields ('password', 'required')",
            "CSRF token mismatch.",
            "GET /assets/app.3f9a1c7be2d84056.js 404 in 12 ms",
            "npm ERR! code ERESOLVE could not resolve react@18.2.0 from @testing/library@14.0.0",
            "Module not found: Can't resolve '@/components/Button' in '/srv/app/src'",
            "Cannot find module '@scope/pkg' or its corresponding type declarations",
            "class A:\n    x = 1\n    @property\n    def total(self): ...",
            "warning: unused variable at line 10\n@media (max-width: 390px)",
            "ENOSPC: no space left on device, 987654321 bytes needed",
            "took 987654321 ns, 30.987654321 s in all",
            "2026-12-30T10:20:30.987654321Z level=error msg=\"job failed\" job=48213 attempt=3",
            "2026-12-30 10:20:30,123 ERROR [worker-7] order 1234567890 failed after 3 tries",
            "at 1767100000 and 1767100000123 and 1767100000123456",
            "exit status 137, OOMKilled, container 4f5e6d7c8b9a0123456789abcdef0123456789abcdef0123456789abcdef0123",
            "commit 01ee786f0a4b7c8d9e01ee786f0a4b7c8d9e0123 failed the build 20261230.7",
            "trace_id=4bf92f3577b34da6a3ce929d0e0e4736 span_id=00f067aa0ba902b7",
            "request id 550e8400-e29b-41d4-a716-446655440000 was refused",
            "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08 does not match",
            "layer 3: 12 34 56 78 90 11 22 33",
            "sizes 120 340 560 78, limits 100-200-300-40",
            "version 1.2.3-4, build 2026.12.30, node v22.11.0",
            "range 1000-2000, 3000-4000 and 5000-6000 are not contiguous",
            "coordinates -22.8789, -42.0186 are out of the map",
            "0.12345678909 is not 0.12345678910",
            "Sort key: createdAt is not indexed",
            "Primary key: id must be unique",
            "Partition key: orders-2026 not found",
            "translation key: checkout.title is missing",
            "Session: closed by the server",
            "Error: secret \"db-credentials\" not found",
            "credentials: not provided",
            "x-request-id: 7f3a9c is unknown",
            "Set-Cookie header was ignored because it had no value",
            "Cookie \"theme\" has been rejected",
            "token bucket is empty, retry in 30 s",
            "usage: 1200 tokens, limit: 1000 tokens",
            "expected token: string, got number",
            "auth: token has 3 parts, want 5",
            "passed: 12, failed: 1, skipped: 0",
            "compass: north",
            "bypass: true",
            "bypass: enabled, trespass = 3",
            "pass 12, fail 1",
            "# pass 12\n# fail 1",
            "passenger: 3 of 4, passes: 7",
            "redis.exceptions.AuthenticationError: AUTH called without any password configured",
            "chave duplicada: pedido 48213",
            "a chave: pedidos.id não existe na tabela",
            "bash: line 1: sshpass: command not found",
            "cat: /root/.pgpass: Permission denied",
            "/etc/shop/api.key: Permission denied",
            "the order identified by 'orders/7' was not found",
            "<add key=\"Theme\" value=\"dark\"/><input name=\"email\" value=\"\">",
            "<input type=\"text\" name=\"password\" required>",
            "- name: PORT\n  value: 8080\n- name: DB_PASSWORD\n  valueFrom:\n    fieldRef: shop",
            "{ name: 'width', value: '390' }",
            "<title><![CDATA[Pay later]]></title>",
            "dial tcp 10.0.0.1:3306: root@tcp(10.0.0.1:3306) refused",
            "docker run -u 'app' --user \"app\" image: not found",
            "NEO4J_AUTH=none",
        ] {
            is(text, text);
        }
        let code = ["app = Flask(__name__)\n@app", ".route(\"/pay\")\ndef pay(): ..."].concat();
        is(&code, &code);
        let name = ["sk", "-with-a-very-long-name-in-the-middle"].concat();
        is(&name, &name);
    }
    /// The mistakes that were accepted, as `docs/doors.md` tells them. When one of these changes, so does the page.
    #[test]
    fn mistakes_that_were_accepted() {
        is(&["missing file logo", "@2x.png"].concat(), "missing file [removed: email]");
        is(&["password=\"x1", "y2z3\"y z"].concat(), "password=[removed: password]");
        for (text, clean) in [
            ("order 11987650000 was not paid", "order [removed: phone] was not paid"),
            ("order 4000000000000002 was not paid", "order [removed: card] was not paid"),
            ("token: unexpected end", "token: [removed: password] end"),
            ("Authorization: failed for the route /pay", "Authorization: [removed: authorization]"),
            ("https://example.com:8080/npm/@scope/pkg", "https://[removed: password]@scope/pkg"),
            ("order 987654321 was not paid", "order [removed: phone] was not paid"),
            ("Unexpected token: punc (,)", "Unexpected token: [removed: password] (,)"),
            ("{\"password\":[\"is too short\"]}", "{\"password\":[removed: password]"),
            ("<string name=\"forgot_password\">Forgot it?</string>", "<string name=\"forgot_password\">[removed: password]</string>"),
            ("credentials: username: bob", "credentials: [removed: password] bob"),
            ("/orders?page=2&token_type=bearer", "/orders?page=2&token_type=[removed: password]"),
            ("session_id: 48213 not found", "session_id: [removed: password] not found"),
            ("secret: projects/shop/db not found", "secret: [removed: password] not found"),
            ("max tokens: 4096 is above the limit", "max tokens: [removed: password] is above the limit"),
            ("lexer: token = IDENT at 3:14", "lexer: token = [removed: password] at 3:14"),
            ("--- PASS: TestPay (0.00s)", "--- PASS: [removed: password] (0.00s)"),
            ("first pass: 3 files changed", "first pass: [removed: password] files changed"),
            ("pw:api navigating to /pay", "pw:[removed: password] navigating to /pay"),
            ("tests/pass:12", "tests/pass:[removed: password]"),
            ("- name: max_tokens\n  value: 4096", "- name: max_tokens\n  value: [removed: password]"),
        ] {
            is(text, clean);
        }
    }
    #[test]
    fn it_counts_and_long_text_is_quick() {
        let p = ["hun", "ter2"].concat();
        let text = format!("password={p} Authorization: x{p}\nana@example.com 123.456.789-09 a%40b.co");
        let once = clean(&text).unwrap();
        assert_eq!(once.removed, 5);
        let start = std::time::Instant::now();
        for s in ["1 ", "a@", "%41", "token", "-----", "9-", "://a:"] {
            clean(&s.repeat(4000 / s.len()));
        }
        // A name inside the value of another, all the way, and longer than what comes in.
        for s in [
            "pass:",
            "pass=\"",
            "pass=\\\"",
            "pass=b'",
            "pass: [ ",
            "pass=[\"a\",",
            "('pass','",
            "cookie: ",
            "pass: |\n ",
            "pass: # ",
            "pass='a'\"",
            "name: pass\n#",
            "sshpass -p",
            "cookie: [\n'a',",
            "[pass:private] =>",
            "(pass)=(",
            "<a name='pass'>",
            "<x name='pass'>",
            "alter user password ",
            "\\x1b[0m",
            "\u{1b}[0mpass",
            "\u{1b}(",
            "\\x1b(",
            "\\x1b[0",
            "\\u{000",
            "^[[1;",
        ] {
            clean(&s.repeat(12_000 / s.len()));
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
