//! The people who enter with an account: who they are, what each one opens, and their sessions. Everything is in tables of its own, in
//! `board.db`: an earlier version does not read them, so it lets none of these people in.
use crate::access::{has_space, Access, SESSION_DAYS};
use crate::spaces::no_space;
use crate::store::{fail, Res};
use crate::util::{self, lock};
use axum::http::Method;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};

pub const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS people(email TEXT PRIMARY KEY, owner INTEGER NOT NULL, t3 INTEGER NOT NULL, created TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS people_spaces(email TEXT NOT NULL, space TEXT NOT NULL, PRIMARY KEY(email,space));
    CREATE TABLE IF NOT EXISTS people_sessions(hash TEXT PRIMARY KEY, email TEXT NOT NULL, expires INTEGER NOT NULL);";
const PEOPLE: i64 = 200;

/// An owner opens everything. A guest opens only some spaces, and does not know that there are others.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub email: String,
    pub owner: bool,
    /// Sees what comes from T3 Code. Always true for an owner.
    pub t3: bool,
    /// The spaces of a guest, in the order of the list. Empty for an owner, who needs no list.
    pub spaces: Vec<String>,
    pub created: String,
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
        "/api/board" | "/api/live" => [Method::GET, Method::HEAD].contains(m),
        "/api/cards" | "/api/leave" => m == Method::POST,
        _ => path.strip_prefix("/api/cards/").is_some_and(|p| p.split_once('/').is_none_or(|(_, more)| more == "work")),
    }
}
/// An address as the list keeps it. Only the ASCII letters lose their case: other rules would make two different addresses equal.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim().to_ascii_lowercase();
    let (name, host) = s.rsplit_once('@')?;
    let ok = s.len() <= 254 && !name.is_empty() && !name.contains('@') && host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    (ok && !s.chars().any(|c| c.is_whitespace() || c.is_control() || "<>\"',;:\\/".contains(c))).then_some(s)
}

fn read(c: &Connection, email: &str) -> Res<Option<Person>> {
    let found = c.query_row("SELECT owner,t3,created FROM people WHERE email=?1", [email], |r| Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?, r.get(2)?))).optional()?;
    let Some((owner, t3, created)) = found else { return Ok(None) };
    let mut q = c.prepare("SELECT s.id FROM spaces s JOIN people_spaces p ON p.space=s.id WHERE s.gone=0 AND p.email=?1 ORDER BY s.ord")?;
    let spaces = if owner { vec![] } else { q.query_map([email], |r| r.get(0))?.collect::<Result<_, _>>()? };
    Ok(Some(Person { email: email.into(), owner, t3: owner || t3, spaces, created }))
}
/// Without an owner nobody could change the list on the board again. The command line may still do it.
fn keep_an_owner(c: &Connection) -> Res<()> {
    if c.query_row("SELECT count(*) FROM people WHERE owner=1", [], |r| r.get::<_, i64>(0))? == 0 {
        return fail(409, "last_owner", "This is the last owner. Make somebody else an owner first.");
    }
    Ok(())
}

impl Access {
    pub fn people(&self) -> Res<Vec<Person>> {
        let c = lock(&self.con);
        let emails: Vec<String> = c.prepare("SELECT email FROM people ORDER BY owner DESC, created, email")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut all = vec![];
        for e in emails {
            all.extend(read(&c, &e)?);
        }
        Ok(all)
    }
    pub fn person(&self, email: &str) -> Res<Option<Person>> {
        read(&lock(&self.con), email)
    }
    /// Puts somebody on the list, or changes what they open. `from_board`: somebody asked on the page, so an owner has to stay.
    pub fn set_person(&self, email: &str, owner: bool, t3: bool, spaces: &[String], from_board: bool) -> Res<Person> {
        let Some(email) = address(email) else { return fail(422, "bad_email", "This is not an email address.") };
        if !owner && spaces.is_empty() {
            return fail(422, "no_spaces", "Choose at least one space for this person.");
        }
        let person = {
            let mut c = lock(&self.con);
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            for s in spaces.iter().filter(|_| !owner) {
                if !has_space(&t, s)? {
                    return Err(no_space());
                }
            }
            t.execute("INSERT INTO people VALUES(?1,?2,?3,?4) ON CONFLICT(email) DO UPDATE SET owner=?2, t3=?3", params![email, owner, t3 && !owner, util::now()])?;
            if t.query_row("SELECT count(*) FROM people", [], |r| r.get::<_, i64>(0))? > PEOPLE {
                return fail(422, "too_many_people", "The list is full. Remove somebody first.");
            }
            t.execute("DELETE FROM people_spaces WHERE email=?1", [&email])?;
            for s in spaces.iter().filter(|_| !owner) {
                t.execute("INSERT OR IGNORE INTO people_spaces VALUES(?1,?2)", [&email, s])?;
            }
            if from_board {
                keep_an_owner(&t)?;
            }
            let person = read(&t, &email)?;
            t.commit()?;
            person
        };
        self.people_changed();
        person.ok_or(crate::store::Fail(503, "storage", "The board could not reach its database. Try again.".into()))
    }
    /// Takes somebody off the list, and ends their sessions in the same step. `false`: they were not there.
    pub fn remove_person(&self, email: &str, from_board: bool) -> Res<bool> {
        let email = email.trim().to_ascii_lowercase();
        let there = {
            let mut c = lock(&self.con);
            let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let there = t.execute("DELETE FROM people WHERE email=?1", [&email])? > 0;
            t.execute("DELETE FROM people_spaces WHERE email=?1", [&email])?;
            t.execute("DELETE FROM people_sessions WHERE email=?1", [&email])?;
            if from_board && there {
                keep_an_owner(&t)?;
            }
            t.commit()?;
            there
        };
        self.people_changed();
        Ok(there)
    }

    // ---- sessions ----
    /// A new session, always with a name made here. `None`: this address is not on the list.
    pub fn open_session(&self, email: &str) -> Res<Option<String>> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read(&t, email)?.is_none() {
            return Ok(None);
        }
        let s = util::random(32);
        t.execute("DELETE FROM people_sessions WHERE expires<?1", [util::now_s()])?;
        t.execute("INSERT INTO people_sessions VALUES(?1,?2,?3)", params![util::sha(&s), email, util::now_s() + SESSION_DAYS * 86400])?;
        t.commit()?;
        Ok(Some(s))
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
        for (s, want) in [(" Ana@Example.com ", "ana@example.com"), ("a+b.c@mail.example.org", "a+b.c@mail.example.org")] {
            assert_eq!(address(s).as_deref(), Some(want));
        }
        for bad in ["", "ana", "@example.com", "ana@", "ana@example", "a@b@example.com", "a b@example.com", "ana@.example", "ana@example.", "<ana@example.com>", "a,b@example.com", "ana@example.com\n.x"] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
        // The Kelvin sign becomes a plain k under the full rules, and would open the door of somebody else.
        assert_ne!(address("\u{212a}im@example.com"), address("kim@example.com"));
    }
    #[test]
    fn a_guest_gets_only_what_is_on_the_short_list() {
        for (m, path) in [("GET", "/api/board"), ("GET", "/api/live"), ("POST", "/api/cards"), ("PATCH", "/api/cards/a"), ("DELETE", "/api/cards/a"), ("DELETE", "/api/cards/a/work"), ("POST", "/api/leave")] {
            assert!(guest_may(&m.parse().unwrap(), path), "{m} {path}");
        }
        for (m, path) in [
            ("POST", "/api/board"),
            ("GET", "/api/cards"),
            ("POST", "/api/demo"),
            ("GET", "/api/people"),
            ("POST", "/api/people"),
            ("DELETE", "/api/people/ana@example.com"),
            ("GET", "/api/t3/projects"),
            ("POST", "/api/t3/find"),
            ("GET", "/api/cards/a/something-new"),
            ("POST", "/api/cards/a/work/more"),
            ("GET", "/api/something-new"),
            ("GET", "/api/"),
        ] {
            assert!(!guest_may(&m.parse().unwrap(), path), "{m} {path}");
        }
    }
    #[test]
    fn the_board_keeps_an_owner_and_the_command_line_may_not() {
        let a = Access::open(None).unwrap();
        a.set_person("ana@example.com", true, false, &[], false).unwrap();
        let guest = ["main".to_string()];
        assert_eq!(a.set_person("ana@example.com", false, false, &guest, true).unwrap_err().1, "last_owner");
        assert_eq!(a.remove_person("ana@example.com", true).unwrap_err().1, "last_owner");
        assert!(a.person("ana@example.com").unwrap().unwrap().owner, "nothing was changed");
        a.set_person("bo@example.com", true, false, &[], true).unwrap();
        assert!(a.remove_person("Ana@Example.com", true).unwrap() && a.remove_person("bo@example.com", false).unwrap());
        assert!(!a.remove_person("bo@example.com", false).unwrap() && a.people().unwrap().is_empty());
    }
    #[test]
    fn whoever_comes_back_to_the_list_has_to_sign_in_again() {
        let a = Access::open(None).unwrap();
        a.add_space("studio", "Studio").unwrap();
        let both = ["studio".to_string(), "main".into()];
        assert_eq!(a.open_session("cy@example.com").unwrap(), None);
        a.set_person("cy@example.com", false, true, &both, true).unwrap_err();
        a.set_person("ana@example.com", true, false, &[], false).unwrap();
        a.set_person("cy@example.com", false, true, &both, true).unwrap();
        let s = a.open_session("cy@example.com").unwrap().unwrap();
        assert_eq!(a.session_person(&s).unwrap().unwrap().spaces, ["main", "studio"]);
        a.delete_space("studio").unwrap();
        assert_eq!(a.session_person(&s).unwrap().unwrap().spaces, ["main"]);
        a.remove_person("cy@example.com", true).unwrap();
        a.set_person("cy@example.com", false, true, &both[1..], true).unwrap();
        assert_eq!(a.session_person(&s).unwrap(), None);
    }
}
