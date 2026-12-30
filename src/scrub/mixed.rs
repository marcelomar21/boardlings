//! Every name of a password with every way to write its value. The filter came back more than once with a form that no list of
//! examples had, and it was always two known things put together: so here they are put together by the program.
use super::clean;

/// It cannot come from anything else in these texts.
const LEFT: &str = "x1Y2z3Qq";
#[rustfmt::skip]
const NAMES: &[&str] = &[
    "password", "Password", "DB_PASSWORD", "DbPassword", "Passwort", "passwd", "passphrase", "passcode", "pwd", "senha", "contraseña", "contrasena", "secret", "secrets", "client_secret", "segredo", "token", "access_token",
    "api_key", "apiKey", "api-key", "app_key", "auth_key", "access_key", "AccountKey", "private_key", "signing_key", "encryption_key", "master_key", "chave_api", "chave_secreta", "credential", "credentials", "session_id",
    "PHPSESSID", "connect.sid", "laravel_session", "pass", "PASS", "DB_PASS", "smtp.pass", "passe", "pw", "DB_PW", "dbpass", "bindpw", "ldappass", "smtpPass", "dbPw", "SSHPASS", "PGPASS", "redis_auth", "NEO4J_AUTH", "_auth",
    "Authorization", "Cookie", "Set-Cookie", "X-Api-Key", "x-auth-token", "access key", "chave de acesso", "mot de passe", "palavra-passe",
];
/// What a password may have inside: the signs that also end a name, and other names.
const VALUES: &[&str] = &["?", "abc:?", "abc=?", "?:abc", "?=abc", "pass:?", "token=?", "password:?", "a:b=c:?", "?/a+b==", "$?!", "a=>?", "{?}", "a,b;?"];
/// How a value is written after its name.
#[rustfmt::skip]
const ALL: &[&str] = &[
    "?", "\"?\"", "'?'", "\\\"?\\\"", "\"two ? z\"", "'two ? z'", "\\\"two ? z\\\"", "\"two ? z", "'it''s ? z'", "\"it\"\"s ? z\"", "\"it\\\"s ? z\"", "'it\\'s ? z'", "'it'\\''s ? z'", "'two'\"? z\"", "\"\"\"two ? z\"\"\"",
    "'''two ? z'''", "\"\"two ? z\"\"", "b'two ? z'", "r\"two ? z\"", "\\\\\\\"two ? z\\\\\\\"", "[\"two ? z\"]", "['?']", "[ \"two\", \"? z\" ]", "`?`", "(?)", "<?>",
];
/// Where the form is made of quotes, and where it has its own.
const QUOTED: &[&str] = &["\"?\"", "'?'", "\\\"?\\\"", "\"two ? z\"", "'two ? z'", "\\\"two ? z\\\"", "'it''s ? z'", "\"it\\\"s ? z\"", "\"two ? z"];
const TAG: &[&str] = &["\"?\"", "'?'", "\"two ? z\"", "'two ? z'", "\\\"two ? z\\\""];
const SHELL: &[&str] = &["?", "\"?\"", "'?'", "\"two ? z\"", "'two ? z'", "\"two ? z"];
const BARE: &[&str] = &["?"];
/// `~` is the name, and `?` the value.
const WAYS: &[(&str, &[&str])] = &[
    ("~: ?", ALL),
    ("~:?", ALL),
    ("~=?", ALL),
    ("~ = ?", ALL),
    ("~ => ?", ALL),
    ("~ := ?", ALL),
    ("\"~\": ?", ALL),
    ("\"~\":?", ALL),
    ("'~': ?", ALL),
    ("'~' => ?", ALL),
    ("[~] => ?", ALL),
    ("[\"~\"]=>\n  string(8) ?", ALL),
    ("\\\"~\\\": ?", ALL),
    ("~:\n  ?", ALL),
    ("~:\n  - ?", ALL),
    ("~:\\n  ?", ALL),
    ("~: |\n  ?", ALL),
    ("~: >-\n    ?\n", ALL),
    ("~: |\\n  ?", ALL),
    ("~: | # why\n\n  ?", ALL),
    ("~: # why\n  ?", ALL),
    ("~: !!str ?", ALL),
    ("~[0]=?", ALL),
    ("~: !vault |\n  ?", ALL),
    ("?a=1&~=?", BARE),
    ("--~=?", ALL),
    ("--~ ?", ALL),
    ("[\"~\", ?]", QUOTED),
    ("[\"~\",\n  ?]", QUOTED),
    ("('~', ?)", QUOTED),
    ("('~', ?, 50)", QUOTED),
    ("<~>?</~>", BARE),
    ("<~><![CDATA[?]]></~>", ALL),
    ("<a name=\"~\" value=?/>", TAG),
    ("<~ value=?/>", TAG),
    ("<a value=? name=\"~\"/>", TAG),
    ("<x name=\"~\">?</x>", BARE),
    ("<x key='~' type='x'>\n  ?\n</x>", BARE),
    ("<x name=\"~\"><![CDATA[?]]></x>", ALL),
    ("[~:protected] => ?", ALL),
    ("[~:Db:private] => ?", ALL),
    ("[\"~\":protected]=>\n  string(8) ?", ALL),
    ("[\"~\":\"Db\":private]=>\n  string(8) ?", ALL),
    ("Key (~)=(?) already exists.", ALL),
    ("Key (id, lower(~::text))=(7, ?) is not here", ALL),
    ("~\u{1b}[39m: \u{1b}[32m?\u{1b}[39m", ALL),
    ("\u{1b}[1;33m~\u{1b}[0m=?", ALL),
    ("~\\u001b[39m: ?", ALL),
    ("\u{1b}[1m~\u{1b}(B\u{1b}[m=?", ALL),
    ("~\\x1b(B\\x1b[m: ?", ALL),
    ("\\033[1m~\\033[m\\017=?", ALL),
    ("~\\u{1b}[39m: ?", ALL),
    ("~\\E(B\\E[m=?", ALL),
    ("^[[1m~^[[0m^O: ?", ALL),
    ("{\"name\":\"~\",\"value\":?}", QUOTED),
    ("- name: ~\n  value: ?", ALL),
    ("- name: ~\n  # why: it is new\n\n  value: ?", ALL),
    ("- name: ~ # why\n  value: ?", ALL),
    ("- name: ~\n  value: >-\n    ?\n- name: PORT", ALL),
    ("- name: ~\\n  value: ?", ALL),
    ("{ name: '~', value: ? }", ALL),
    // These have no name, but may come after one.
    ("sshpass -p ?", ALL),
    ("sshpass -v -p?", SHELL),
    ("--user bob:?", SHELL),
    ("postgres://bob:?@db/x", BARE),
    ("bob:?@tcp(db)/x", BARE),
    ("IDENTIFIED BY '?'", BARE),
    ("WITH PASSWORD '?'", BARE),
    ("CREATE ROLE app WITH LOGIN PASSWORD '?'", BARE),
    ("ALTER USER app PASSWORD '?'", BARE),
    ("alter user app with login password '?'", BARE),
    ("'set-cookie': [\n  'sid=one; Path=/',\n  'refresh=?'\n]", BARE),
];
/// Another name before it, `~`, or two. `?` is all of the above.
#[rustfmt::skip]
const UNDER: &[&str] = &[
    "~:\n  ?", "~:\n    - ?", "a:\n  ~:\n    ^:\n      ?", "~: ?", "~=?", "Invalid ~: ?", "~: ^: ?", "~: ^: ~: ?", "~=^=?", "~: { ? }", "~={?}", "{\"~\": {?}}", "{\"~\":{\"^\":{?}}}", "[~] => Array\n(\n  ?\n)", "~: [?]", "[\"~\", ?]",
    "~: \"?\"", "~: '?'", "{\"~\":\"?\"}", "--~ ?", "<~>?</~>", "~: abc ?", "~: abc\n?", "? ~: abc", "- name: ~\n  value: ?", "- name: ^\n  ~: ?", "<a name=\"~\" value=\"?\">", "~: |\n  ?",
];
const AROUND: &[&str] = &["?", "Error: ?", "before ? after", "at 10:20 ?, next: 1", "a=1 ? b=2", "?\nnext line\n", "line\n?\nPORT: 80", "  ?", "(?)", "?;", "host: db\n  ?\n  port: 1", "{ a: 1, ?, b: 2 }", "\"?\"", "log: '?'"];
/// What it does not know, as `docs/doors.md` says. Each one leaves the value where it is: when it does not any more, it goes from
/// here, from there and to the list above.
const UNKNOWN: &[(&str, &str)] = &[
    ("in a comparison", "~ == '?'"),
    ("a long name after only one dash", "-~ ?"),
    ("with spaces and no quotes", "~: two ?"),
    ("on the next line, and not further in", "~:\n?"),
    ("the second line of a list", "~:\n  - one\n  - ?"),
    ("under a name it does not know, inside one that it knows", "~: { a: '?' }"),
    ("in a tag inside the tag with its name", "<a name=\"~\"><value>?</value></a>"),
    ("before its name", "- value: ?\n  name: ~"),
    ("with another field between the name and the value", "- name: ~\n  type: text\n  value: ?"),
    ("among the values of an INSERT", "INSERT INTO users (id, ~) VALUES (7, '?')"),
    ("the new one of two", "~ = \"a\" -> \"?\""),
    ("after its type", "~: string = '?'"),
    ("after its type", "~: String = \"?\""),
    ("in the place of one that is not there", "~ = process.env.SHOP || '?'"),
    ("after an arrow of Scala", "~ -> ?"),
    ("the argument after `-u`, in a list", "['-u', 'bob:?']"),
    ("SQL of Oracle", "IDENTIFIED BY \"?\""),
    ("a form in parts", "Content-Disposition: form-data; name=\"~\"\n\n?"),
    ("the settings of Hadoop", "<name>~</name><value>?</value>"),
    ("`_auth` in a tag with a prefix", "<x:_auth>?</x:_auth>"),
    ("a message that repeats what it refused", "~ has to have 8 letters, and '?' has fewer"),
];

/// Always the same numbers, so that what fails once fails again.
struct Turn(u64);
impl Turn {
    fn of<'a, T: ?Sized>(&mut self, all: &[&'a T]) -> &'a T {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        all[(self.0 >> 33) as usize % all.len()]
    }
}
/// Puts a text in the place of `?`, with its other lines as far in as the first.
fn within(outside: &str, text: &str) -> String {
    // The first `?` of an address is its own.
    let at = outside.rfind('?').expect("a place for it");
    let line = &outside[outside[..at].rfind('\n').map_or(0, |n| n + 1)..at];
    let far = " ".repeat(line.len() - line.trim_start_matches([' ', '-']).len());
    format!("{}{}{}", &outside[..at], text.replace('\n', &format!("\n{far}")), &outside[at + 1..])
}
fn written(way: &str, name: &str, quotes: &str, value: &str) -> String {
    let value = quotes.replace('?', &value.replace('?', LEFT));
    let at = way.rfind('?').expect("a place for it");
    [&way[..at].replace('~', name), &value, &way[at + 1..].replace('~', name)].map(String::as_str).concat()
}
/// What nobody writes: a name with spaces in a flag or in a tag, and in an address the signs that end it.
fn nobody(way: &str, name: &str, value: &str) -> bool {
    let word = ["--~", "<~"].iter().any(|w| way.contains(w));
    word && name.contains(' ') || (way.contains("://") || way.contains("@tcp") || way.contains("<~>?") || way.contains('&')) && value.contains(['>', '{', ';', '/'])
}

#[test]
fn no_password_stays_in_any_mix_of_known_forms() {
    let (mut turn, mut texts) = (Turn(7), std::collections::BTreeSet::new());
    let mut add = |turn: &mut Turn, way: &str, name: &str, quotes: &str, value: &str, under: &str, outer: &str| {
        if nobody(way, name, value) || nobody(under, outer, "") {
            return;
        }
        let text = written(way, name, quotes, value);
        let text = if under == "?" { text } else { within(&under.replace('~', outer).replace('^', turn.of(NAMES)), &text) };
        texts.insert(within(turn.of(AROUND), &text));
    };
    for (way, quotes) in WAYS {
        for name in NAMES {
            let (q, v) = (turn.of(quotes), turn.of(VALUES));
            add(&mut turn, way, name, q, v, "?", "");
        }
        for q in *quotes {
            for v in VALUES {
                let (name, under, outer) = (turn.of(NAMES), turn.of(UNDER), turn.of(NAMES));
                add(&mut turn, way, name, q, v, under, outer);
            }
        }
    }
    for under in UNDER {
        for outer in NAMES {
            let (name, v) = (turn.of(NAMES), turn.of(VALUES));
            for (way, quotes) in [WAYS[0], WAYS[2]] {
                let q = turn.of(quotes);
                add(&mut turn, way, name, q, v, under, outer);
            }
        }
    }
    let texts: Vec<_> = texts.into_iter().collect();
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let (mut left, mut refused) = (vec![], 0);
    std::thread::scope(|scope| {
        let parts: Vec<_> = texts.chunks(texts.len().div_ceil(threads)).map(|part| scope.spawn(|| part.iter().map(|t| (t, clean(t))).collect::<Vec<_>>())).collect();
        for (text, clean) in parts.into_iter().flat_map(|p| p.join().unwrap()) {
            match clean {
                Some(c) if c.text.contains(LEFT) => left.push(format!("{text:?}\n   {:?}", c.text)),
                Some(_) => {}
                None => refused += 1,
            }
        }
    });
    assert!(left.is_empty(), "{} of {} stay:\n{}", left.len(), texts.len(), left[..left.len().min(40)].join("\n"));
    // To refuse a report keeps the password out, and the error too.
    assert!(texts.len() > 15_000 && refused * 50 < texts.len(), "{refused} refused of {}", texts.len());
}
#[test]
fn what_is_said_to_be_unknown_is() {
    for (why, way) in UNKNOWN {
        let text = written(way, "password", "?", "?");
        assert!(clean(&text).is_some_and(|c| c.text.contains(LEFT)), "{why}: {text}");
    }
}
