//! The people who enter with an account: who they are, what each one opens, and their sessions. Everything is in tables of its own, in
//! `board.db`: an earlier version does not read them, so it lets none of these people in.
use crate::access::{has_space, Access, SESSION_DAYS};
use crate::spaces::no_space;
use crate::store::{fail, Fail, Res};
use crate::util::{self, lock};
use axum::http::Method;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

pub const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS people(email TEXT PRIMARY KEY, owner INTEGER NOT NULL, t3 INTEGER NOT NULL, created TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS people_spaces(email TEXT NOT NULL, space TEXT NOT NULL, PRIMARY KEY(email,space));
    CREATE TABLE IF NOT EXISTS people_sessions(hash TEXT PRIMARY KEY, email TEXT NOT NULL, expires INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS people_accounts(email TEXT NOT NULL, provider TEXT NOT NULL, account TEXT NOT NULL, PRIMARY KEY(email,provider));
    CREATE TABLE IF NOT EXISTS people_names(id TEXT PRIMARY KEY, email TEXT UNIQUE, name TEXT NOT NULL);";
/// Somebody who comes back to the list is a new person. The one who left keeps the name on the cards, without the address.
const NAME: usize = 60;
const PEOPLE: i64 = 200;

/// An owner opens everything. A guest opens only some spaces, and does not know that there are others.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// Stays on the cards when everything else here is gone.
    pub id: String,
    /// What the others read on the cards. From the provider, or the first word of the address. Never the address: see `shown`.
    pub name: String,
    pub email: String,
    pub owner: bool,
    /// Sees what comes from T3 Code. Always true for an owner.
    pub t3: bool,
    /// The spaces of a guest, in the order of the list. Empty for an owner, who needs no list.
    pub spaces: Vec<String>,
    pub created: String,
    /// They have come in, so only that account of theirs comes in with this address. See `Access::open_session`.
    pub linked: bool,
}
/// Who asks for a change in the list. It is checked again in the step that writes, so whoever was an owner a moment ago changes nothing.
#[derive(Clone, Copy)]
pub enum By<'a> {
    /// The command line. Whoever has it can always fix the list, so it may even leave no owner.
    Terminal,
    /// The page, with the address of whoever entered with an account. `None`: with the access key.
    Board(Option<&'a str>),
}
impl By<'_> {
    fn may(self, c: &Connection) -> Res<()> {
        let By::Board(Some(email)) = self else { return Ok(()) };
        // Removed, released or signed out of every device: any of them leaves no session.
        let owner = c.query_row("SELECT owner FROM people p WHERE email=?1 AND EXISTS(SELECT 1 FROM people_sessions s WHERE s.email=p.email)", [email], |r| r.get(0)).optional()?;
        match owner {
            Some(true) => Ok(()),
            Some(false) => Err(owner_only()),
            None => Err(sign_in_first()),
        }
    }
    /// Without an owner nobody could change the list on the board again.
    fn keep_an_owner(self, c: &Connection) -> Res<()> {
        if matches!(self, By::Board(_)) && c.query_row("SELECT count(*) FROM people WHERE owner=1", [], |r| r.get::<_, i64>(0))? == 0 {
            return fail(409, "last_owner", "This is the last owner. Make somebody else an owner first.");
        }
        Ok(())
    }
}
pub fn owner_only() -> Fail {
    Fail(403, "owner_only", "Only an owner of this board can do this.".into())
}
pub fn sign_in_first() -> Fail {
    Fail(401, "enter", "Sign in first.".into())
}
/// What came of asking for a session.
#[derive(Debug, PartialEq)]
pub enum Opened {
    In(String),
    NotListed,
    /// The address is on the list, and belongs to another account of the same provider.
    OtherAccount,
}
impl Person {
    pub fn role(&self) -> &'static str {
        if self.owner {
            "owner"
        } else {
            "guest"
        }
    }
    /// What the page of this person knows about them.
    pub fn me(&self) -> Value {
        json!({ "email": self.email, "role": self.role(), "t3": self.t3 })
    }
}
/// What a guest may ask for. Everything that is not here belongs to the owners, and that includes whatever is added later.
pub fn guest_may(m: &Method, path: &str) -> bool {
    match path {
        "/api/board" | "/api/live" | "/api/archive" | "/api/queue" | "/api/rules" => [Method::GET, Method::HEAD].contains(m),
        "/api/cards" | "/api/queue/take" | "/api/leave" => m == Method::POST,
        _ => path.strip_prefix("/api/cards/").is_some_and(|p| {
            // Of the comments, what they wrote themselves: the step that deletes one looks at whose it is.
            p.split_once('/').is_none_or(|(_, more)| ["work", "comments", "history", "archive"].contains(&more) || m == Method::DELETE && more.strip_prefix("comments/").is_some_and(|n| !n.contains('/')))
        }),
    }
}
/// An address as the list keeps it. Only the ASCII letters lose their case: other rules would make two different addresses equal.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_lowercase();
    let (name, host) = s.rsplit_once('@')?;
    let ok = s.len() <= 254 && !name.is_empty() && !name.contains('@') && host.contains('.') && host.split('.').all(|part| !part.is_empty());
    (ok && s.chars().all(|c| (c.is_ascii_graphic() && !"<>\"',;:\\/".contains(c)) || seen(c))).then_some(s)
}
/// Letters and digits of any alphabet. An address with something that nobody sees looks just like another one on the list, so what is left
/// out is everything else, and the few letters that are drawn as nothing.
fn seen(c: char) -> bool {
    !c.is_ascii() && c.is_alphanumeric() && !['\u{115f}', '\u{1160}', '\u{3164}', '\u{ffa0}'].contains(&c)
}

/// The beginning of an address, up to the first word: `ana` for `ana.souza@example.com`. The rest of it would tell the address.
fn first_word(address: &str) -> String {
    let own = address.split(at_sign).next().unwrap_or_default();
    let word = own.split(|c: char| !c.is_alphabetic()).find(|w| !w.is_empty()).unwrap_or_default();
    util::clip(word, NAME)
}
fn at_sign(c: char) -> bool {
    matches!(c, '@' | '\u{ff20}' | '\u{fe6b}')
}
/// The name that others read. Some providers send the address where the name goes, whole or inside it, and only the owners may see that.
/// `email`: of this person, when they are on the list. Without a name that can be shown, it is the first word of the address.
fn shown(name: &str, email: Option<&str>) -> String {
    let name = plain(name);
    let tells = |n: &str| {
        let (n, email) = (n.to_lowercase(), email.map(str::to_lowercase));
        // Also without the sign, as in `ana.souza at example.com`, or only all that comes before it.
        n.contains(at_sign) || email.as_deref().and_then(|e| e.split_once('@')).is_some_and(|(own, domain)| n.contains(domain) || n == own && first_word(own) != own)
    };
    match name {
        Some(n) if !tells(&n) => n,
        // Of somebody who left the list, the only address there is may be the one in the name.
        n => first_word(email.or(n.as_deref().and_then(|n| n.split_whitespace().find(|w| w.contains(at_sign)))).unwrap_or_default()),
    }
}
/// Before anybody reads them: names from when an address could still be one.
pub fn clean_names(c: &Connection) -> rusqlite::Result<()> {
    let all: Vec<(String, Option<String>, String)> = c.prepare("SELECT id,email,name FROM people_names")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    for (id, email, name) in all {
        let good = shown(&name, email.as_deref());
        if good != name {
            c.execute("UPDATE people_names SET name=?2 WHERE id=?1 AND name=?3", [&id, &good, &name])?;
        }
    }
    Ok(())
}
/// A name as a card shows it: one line, and nothing that nobody sees.
fn plain(name: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
    };
    let words: String = name.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !hidden(*c)).collect();
    let name = words.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then(|| util::clip(&name, NAME))
}

fn read(c: &Connection, email: &str) -> Res<Option<Person>> {
    let found = c
        .query_row("SELECT owner,t3,created,EXISTS(SELECT 1 FROM people_accounts a WHERE a.email=p.email),id,name FROM people p JOIN people_names USING(email) WHERE email=?1", [email], |r| {
            Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .optional()?;
    let Some((owner, t3, created, linked, id, name)) = found else { return Ok(None) };
    let mut q = c.prepare("SELECT s.id FROM spaces s JOIN people_spaces p ON p.space=s.id WHERE s.gone=0 AND p.email=?1 ORDER BY s.ord")?;
    let spaces = if owner { vec![] } else { q.query_map([email], |r| r.get(0))?.collect::<Result<_, _>>()? };
    Ok(Some(Person { id, name, email: email.into(), owner, t3: owner || t3, spaces, created, linked }))
}

impl Access {
    pub fn people(&self) -> Res<Vec<Person>> {
        let c = lock(&self.con);
        let emails: Vec<String> = c.prepare("SELECT email FROM people ORDER BY owner DESC, email")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut all = vec![];
        for e in emails {
            all.extend(read(&c, &e)?);
        }
        Ok(all)
    }
    pub fn person(&self, email: &str) -> Res<Option<Person>> {
        read(&lock(&self.con), email)
    }
    /// The address of whoever has this name, which is how a space says whom it belongs to. The name is the address, or what comes before the
    /// `@`, where `Ana Souza` is `ana.souza` too. Only an owner writes the list, so nobody becomes that person by calling themselves so.
    /// `None`: nobody has it, or more than one do, and then it is not known who is meant.
    pub fn called(&self, name: &str) -> Res<Option<String>> {
        let words = |s: &str| util::plain(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
        let (name, wanted) = (name.trim(), words(name));
        let c = lock(&self.con);
        let all: Vec<String> = c.prepare("SELECT email FROM people")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut found = all.into_iter().filter(|e| e.eq_ignore_ascii_case(name) || (!wanted.is_empty() && e.split('@').next().is_some_and(|e| words(e) == wanted)));
        let first = found.next();
        Ok(first.filter(|_| found.next().is_none()))
    }
    /// Puts somebody on the list, or changes what they open.
    pub fn set_person(&self, email: &str, owner: bool, t3: bool, spaces: &[String], by: By) -> Res<Person> {
        let Some(email) = address(email) else { return fail(422, "bad_email", "This is not an email address.") };
        if !owner && spaces.is_empty() {
            return fail(422, "no_spaces", "Choose at least one space for this person.");
        }
        let person = {
            let mut c = lock(&self.con);
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            by.may(&t)?;
            for s in spaces.iter().filter(|_| !owner) {
                if !has_space(&t, s)? {
                    return Err(no_space());
                }
            }
            t.execute("INSERT INTO people VALUES(?1,?2,?3,?4) ON CONFLICT(email) DO UPDATE SET owner=?2, t3=?3", params![email, owner, t3 && !owner, util::now()])?;
            if t.query_row("SELECT count(*) FROM people", [], |r| r.get::<_, i64>(0))? > PEOPLE {
                return fail(422, "too_many_people", "The list is full. Remove somebody first.");
            }
            t.execute("INSERT OR IGNORE INTO people_names VALUES(?1,?2,?3)", params![util::new_id(), email, first_word(&email)])?;
            t.execute("DELETE FROM people_spaces WHERE email=?1", [&email])?;
            for s in spaces.iter().filter(|_| !owner) {
                t.execute("INSERT OR IGNORE INTO people_spaces VALUES(?1,?2)", [&email, s])?;
            }
            by.keep_an_owner(&t)?;
            let person = read(&t, &email)?;
            t.commit()?;
            person
        };
        self.people_changed();
        person.ok_or(crate::store::Fail(503, "storage", "The board could not reach its database. Try again.".into()))
    }
    /// Takes somebody off the list, and ends their sessions in the same step. `false`: they were not there.
    pub fn remove_person(&self, email: &str, by: By) -> Res<bool> {
        let email = email.trim().to_ascii_lowercase();
        let there = {
            let mut c = lock(&self.con);
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            by.may(&t)?;
            let there = t.execute("DELETE FROM people WHERE email=?1", [&email])? > 0;
            for table in ["people_spaces", "people_sessions", "people_accounts"] {
                t.execute(&format!("DELETE FROM {table} WHERE email=?1"), [&email])?;
            }
            t.execute("UPDATE people_names SET email=NULL WHERE email=?1", [&email])?;
            if there {
                by.keep_an_owner(&t)?;
            }
            t.commit()?;
            there
        };
        self.people_changed();
        Ok(there)
    }
    /// Lets go of the account behind this address: the next one that comes in with it stays. For whoever changed accounts at the provider.
    /// The sessions of the one before end in the same step. `false`: they are not on the list.
    pub fn release_person(&self, email: &str, by: By) -> Res<bool> {
        let email = email.trim().to_ascii_lowercase();
        {
            let mut c = lock(&self.con);
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            by.may(&t)?;
            if read(&t, &email)?.is_none() {
                return Ok(false);
            }
            t.execute("DELETE FROM people_accounts WHERE email=?1", [&email])?;
            t.execute("DELETE FROM people_sessions WHERE email=?1", [&email])?;
            t.commit()?;
        }
        self.people_changed();
        Ok(true)
    }

    // ---- sessions ----
    /// A new session, always with a name made here. `account`: who the provider says this is, which never changes and is never given to
    /// somebody else, as an address may be. The first one to come in with an address on the list is the only one from then on. Each provider
    /// has names of its own, so another provider starts again. `name`: what the provider calls them, if it says.
    pub fn open_session(&self, email: &str, provider: &str, account: &str, name: Option<&str>) -> Res<Opened> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read(&t, email)?.is_none() {
            return Ok(Opened::NotListed);
        }
        // Only a digest: the board has to recognize the account, not to know it.
        let account = util::sha(&format!("{provider}\n{account}"));
        t.execute("INSERT OR IGNORE INTO people_accounts VALUES(?1,?2,?3)", [email, provider, &account])?;
        if t.query_row("SELECT account FROM people_accounts WHERE email=?1 AND provider=?2", [email, provider], |r| r.get::<_, String>(0))? != account {
            return Ok(Opened::OtherAccount);
        }
        if let Some(name) = name.filter(|n| plain(n).is_some()) {
            t.execute("UPDATE people_names SET name=?2 WHERE email=?1", [email, &shown(name, Some(email))])?;
        }
        let s = util::random(32);
        t.execute("DELETE FROM people_sessions WHERE expires<?1", [util::now_s()])?;
        t.execute("INSERT INTO people_sessions VALUES(?1,?2,?3)", params![util::sha(&s), email, util::now_s() + SESSION_DAYS * 86400])?;
        t.commit()?;
        Ok(Opened::In(s))
    }
    /// The name on a card, also of somebody who is not on the list any more. `None`: there is none that can be shown.
    pub fn name_of(&self, id: &str) -> Res<Option<String>> {
        Ok(lock(&self.con).query_row("SELECT name FROM people_names WHERE id=?1 AND name<>''", [id], |r| r.get(0)).optional()?)
    }
    /// Who holds this session, as the list is now: what an owner changes is true for the next request.
    pub fn session_person(&self, s: &str) -> Res<Option<Person>> {
        let c = lock(&self.con);
        let email: Option<String> = c.query_row("SELECT email FROM people_sessions WHERE hash=?1 AND expires>?2", params![util::sha(s), util::now_s()], |r| r.get(0)).optional()?;
        email.map_or(Ok(None), |e| read(&c, &e))
    }
    pub fn end_session(&self, s: &str) -> Res<()> {
        let ended = lock(&self.con).execute("DELETE FROM people_sessions WHERE hash=?1", [util::sha(s)])? > 0;
        if ended {
            self.people_changed();
        }
        Ok(())
    }
    /// Signs out of every device: those of this person, or those that entered with the access key.
    pub fn end_every_session(&self, person: Option<&Person>) -> Res<()> {
        match person {
            Some(p) => lock(&self.con).execute("DELETE FROM people_sessions WHERE email=?1", [&p.email])?,
            None => lock(&self.con).execute("DELETE FROM sessions", [])?,
        };
        self.people_changed();
        Ok(())
    }

    // ---- for the open lines ----
    /// Tells every open line to look again at who is on the other side.
    fn people_changed(&self) {
        self.people.send_modify(|n| *n += 1);
    }
    /// Notices what a `boardlings people` command did under a running board.
    pub fn follow_people(&self) -> Res<()> {
        let all: Vec<_> = self.people()?.into_iter().map(|p| json!([p.email, p.owner, p.t3, p.spaces])).collect();
        let mark = json!(all).to_string();
        let mut seen = lock(&self.people_seen);
        if *seen != mark {
            *seen = mark;
            self.people_changed();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_plain_and_lower_case() {
        for (s, want) in [(" Ana@Example.com ", "ana@example.com"), ("a+b.c@mail.example.org", "a+b.c@mail.example.org"), ("jos\u{e9}@example.com", "jos\u{e9}@example.com"), ("\u{674e}@example.com", "\u{674e}@example.com")] {
            assert_eq!(address(s).as_deref(), Some(want));
        }
        for bad in [
            "",
            "ana",
            "@example.com",
            "ana@",
            "ana@example",
            "a@b@example.com",
            "a b@example.com",
            "ana@.example",
            "ana@example.",
            "<ana@example.com>",
            "a,b@example.com",
            "ana@example.com\n.x",
            "ana@example..com",
            "ana@example.com\u{200b}",
            "a\u{ad}na@example.com",
            "ana\u{202e}@example.com",
            "\u{feff}ana@example.com",
            "a\u{3164}na@example.com",
            "ana@example.com\u{2060}",
        ] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
        // The Kelvin sign becomes a plain k under the full rules, and would open the door of somebody else.
        assert_ne!(address("\u{212a}im@example.com"), address("kim@example.com"));
    }
    #[test]
    fn a_guest_gets_only_what_is_on_the_short_list() {
        for (m, path) in [
            ("GET", "/api/board"),
            ("GET", "/api/live"),
            ("POST", "/api/cards"),
            ("PATCH", "/api/cards/a"),
            ("DELETE", "/api/cards/a"),
            ("DELETE", "/api/cards/a/work"),
            ("GET", "/api/cards/a/comments"),
            ("POST", "/api/cards/a/comments"),
            ("DELETE", "/api/cards/a/comments/1"),
            ("GET", "/api/cards/a/history"),
            ("POST", "/api/cards/a/archive"),
            ("DELETE", "/api/cards/a/archive"),
            ("GET", "/api/archive"),
            ("GET", "/api/rules"),
            ("GET", "/api/queue"),
            ("POST", "/api/queue/take"),
            ("POST", "/api/leave"),
        ] {
            assert!(guest_may(&m.parse().unwrap(), path), "{m} {path}");
        }
        for (m, path) in [
            ("POST", "/api/board"),
            ("GET", "/api/cards"),
            ("POST", "/api/demo"),
            ("GET", "/api/people"),
            ("POST", "/api/people"),
            ("DELETE", "/api/people/ana@example.com"),
            ("DELETE", "/api/people/ana@example.com/account"),
            ("GET", "/api/t3/projects"),
            ("POST", "/api/t3/find"),
            ("GET", "/api/cards/a/something-new"),
            ("POST", "/api/cards/a/work/more"),
            ("GET", "/api/cards/a/comments/1"),
            ("DELETE", "/api/cards/a/comments/1/more"),
            ("POST", "/api/archive"),
            ("PATCH", "/api/rules"),
            ("GET", "/api/something-new"),
            ("GET", "/api/"),
        ] {
            assert!(!guest_may(&m.parse().unwrap(), path), "{m} {path}");
        }
    }
    #[test]
    fn the_board_keeps_an_owner_and_the_command_line_may_not() {
        let a = Access::open(None).unwrap();
        a.set_person("ana@example.com", true, false, &[], By::Terminal).unwrap();
        let guest = ["main".to_string()];
        assert_eq!(a.set_person("ana@example.com", false, false, &guest, By::Board(None)).unwrap_err().1, "last_owner");
        assert_eq!(a.remove_person("ana@example.com", By::Board(None)).unwrap_err().1, "last_owner");
        assert!(a.person("ana@example.com").unwrap().unwrap().owner, "nothing was changed");
        a.set_person("bo@example.com", true, false, &[], By::Board(None)).unwrap();
        assert!(a.remove_person("Ana@Example.com", By::Board(None)).unwrap() && a.remove_person("bo@example.com", By::Terminal).unwrap());
        assert!(!a.remove_person("bo@example.com", By::Terminal).unwrap() && a.people().unwrap().is_empty());
    }
    #[test]
    fn an_address_is_never_a_name() {
        let own = Some("ana.souza@example.com");
        for (name, email, want) in [
            ("Ana Souza", own, "Ana Souza"),
            ("Ana de Souza", None, "Ana de Souza"),
            ("ana.souza@example.com", own, "ana"),
            ("Ana.Souza@Example.com", own, "ana"),
            ("Ana Souza (ana.souza@example.com)", own, "ana"),
            ("ana.souza\u{200b}@\u{200b}example.com", own, "ana"),
            ("ana.souza\u{ff20}example.com", own, "ana"),
            ("ana.souza at example.com", own, "ana"),
            ("ana.souza%40example.com", own, "ana"),
            ("Ana.Souza", own, "ana"),
            ("another@example.org", own, "ana"),
            ("", own, "ana"),
            ("Bo", Some("bo@example.com"), "Bo"),
            ("bo.lima@example.com", None, "bo"),
            ("Bo Lima <bo.lima@example.com>", None, "bo"),
            ("2024@example.com", Some("2024@example.com"), ""),
        ] {
            assert_eq!(shown(name, email), want, "{name:?} {email:?}");
        }
    }
    #[test]
    fn a_name_is_of_one_person_or_of_nobody() {
        let a = Access::open(None).unwrap();
        for who in ["ana.souza@example.com", "bo@example.com", "bo@example.org", "jos\u{e9}@example.com"] {
            a.set_person(who, false, false, &["main".into()], By::Terminal).unwrap();
        }
        for (name, want) in [
            ("Ana Souza", Some("ana.souza@example.com")),
            (" ana-souza ", Some("ana.souza@example.com")),
            ("Jose", Some("jos\u{e9}@example.com")),
            ("Bo@example.org", Some("bo@example.org")),
            ("Bo", None),
            ("Ana", None),
            ("Souza Ana", None),
            ("bo@example.net", None),
            ("", None),
            (" . ", None),
        ] {
            assert_eq!(a.called(name).unwrap().as_deref(), want, "{name:?}");
        }
    }
    #[test]
    fn the_step_that_writes_looks_at_who_asks() {
        // The request was let in, and something happened to its owner just before it writes.
        let changes = |a: &Access| {
            let by = By::Board(Some("cy@example.com"));
            [a.set_person("cy@example.com", true, false, &[], by).map(|_| ()), a.remove_person("bo@example.com", by).map(|_| ()), a.release_person("bo@example.com", by).map(|_| ())].map(|r| r.map_err(|e| e.0))
        };
        let new = || {
            let a = Access::open(None).unwrap();
            for who in ["ana@example.com", "bo@example.com", "cy@example.com"] {
                a.set_person(who, true, false, &[], By::Terminal).unwrap();
                assert!(matches!(a.open_session(who, "provider", who, None).unwrap(), Opened::In(_)));
            }
            a
        };
        assert_eq!(changes(&new()), [Ok(()), Ok(()), Ok(())]);
        type Before = fn(&Access);
        let cases: [(Before, u16); 4] = [
            (|a| assert!(a.remove_person("cy@example.com", By::Terminal).unwrap()), 401),
            (|a| assert!(a.release_person("cy@example.com", By::Terminal).unwrap()), 401),
            (|a| a.end_every_session(a.person("cy@example.com").unwrap().as_ref()).unwrap(), 401),
            (|a| assert!(!a.set_person("cy@example.com", false, false, &["main".into()], By::Terminal).unwrap().owner), 403),
        ];
        for (n, (before, status)) in cases.into_iter().enumerate() {
            let a = new();
            before(&a);
            let list = |a: &Access| a.people().unwrap().into_iter().map(|p| (p.email, p.owner, p.linked)).collect::<Vec<_>>();
            let was = list(&a);
            assert_eq!(changes(&a), [Err(status), Err(status), Err(status)], "{n}");
            assert_eq!(list(&a), was, "{n}");
        }
    }
    #[test]
    fn whoever_comes_back_to_the_list_has_to_sign_in_again() {
        let a = Access::open(None).unwrap();
        a.add_space("studio", "Studio").unwrap();
        let both = ["studio".to_string(), "main".into()];
        let open = |a: &Access| a.open_session("cy@example.com", "provider", "1", None).unwrap();
        assert_eq!(open(&a), Opened::NotListed);
        a.set_person("cy@example.com", false, true, &both, By::Board(None)).unwrap_err();
        a.set_person("ana@example.com", true, false, &[], By::Terminal).unwrap();
        a.set_person("cy@example.com", false, true, &both, By::Board(None)).unwrap();
        let Opened::In(s) = open(&a) else { panic!() };
        assert_eq!(a.session_person(&s).unwrap().unwrap().spaces, ["main", "studio"]);
        a.delete_space("studio").unwrap();
        assert_eq!(a.session_person(&s).unwrap().unwrap().spaces, ["main"]);
        a.remove_person("cy@example.com", By::Board(None)).unwrap();
        a.set_person("cy@example.com", false, true, &both[1..], By::Board(None)).unwrap();
        assert_eq!(a.session_person(&s).unwrap(), None);
    }
}
