//! The errors that come through a door (`door.rs`): one card for each error, however many times it happens, and the count of what
//! was left out. Whoever sent it never learns which of these happened.
use super::*;
use crate::door::{no_password, Door, Report, WhenDone, Why};

/// What a card keeps of the door it came through.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Through {
    pub name: String,
    /// How many times it happened, as the door said.
    pub times: i64,
    pub first: String,
    pub last: String,
    /// How many private pieces were taken out of the text.
    #[serde(default, skip_serializing_if = "zero")]
    pub removed: i64,
}
const MOST_TIMES: i64 = 1_000_000_000_000;
/// Cards of one door on the board, and of all doors together. The rest of the board is always for the person and the agents.
const OF_A_DOOR: i64 = 200;
const OF_DOORS: i64 = 1000;

/// In a table of their own: an earlier version does not know them, and leaves them alone.
pub fn tables(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS door_cards(card TEXT PRIMARY KEY, door TEXT NOT NULL, print TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS door_prints ON door_cards(door, print);
         CREATE TABLE IF NOT EXISTS door_hours(door TEXT PRIMARY KEY, hour INTEGER NOT NULL, taken INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS door_left(door TEXT PRIMARY KEY, count INTEGER NOT NULL, since TEXT NOT NULL, last TEXT NOT NULL, why TEXT NOT NULL, most INTEGER NOT NULL, told INTEGER NOT NULL);
         CREATE TRIGGER IF NOT EXISTS door_card_gone AFTER DELETE ON cards BEGIN DELETE FROM door_cards WHERE card=old.id; END;
         -- Its events have the whole text. A page that was away finds them missing and loads the board again.
         CREATE TRIGGER IF NOT EXISTS door_card_quoted BEFORE DELETE ON cards WHEN EXISTS(SELECT 1 FROM door_cards WHERE card=old.id) BEGIN DELETE FROM events WHERE body->>'$.card.id'=old.id; END;
         -- Version 0.4.0 knows the other fields of `more` and writes them all again, without this one. Lost, nothing would say that the
         -- text came from outside.
         CREATE TRIGGER IF NOT EXISTS door_card_kept AFTER UPDATE OF more ON cards WHEN old.more->>'$.door' IS NOT NULL AND new.more->>'$.door' IS NULL BEGIN
           UPDATE cards SET more=json_set(coalesce(more,'{}'),'$.door',json(old.more->'$.door')) WHERE id=new.id; END;",
    )
}
/// What each door sent and did not become a card, until the person says that they saw it.
pub fn left_out(t: &Connection) -> Res<Vec<Value>> {
    let mut q = t.prepare("SELECT door,count,since,last,why,most FROM door_left ORDER BY since,door")?;
    let r = q.query_map([], |r| {
        let (door, count, since, last, why, most) = (r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?);
        Ok(json!({ "door": door, "count": count, "since": since, "last": last, "why": why, "perHour": most }))
    })?;
    Ok(r.collect::<Result<_, _>>()?)
}
/// Tells the pages the count of now. The first one at once, and the next ones with the sweep, so a noisy door does not push
/// everything else out of the events.
pub fn tell(t: &Transaction, evs: &mut Events) -> Res<()> {
    if t.execute("UPDATE door_left SET told=count WHERE told<>count", [])? > 0 {
        event(t, evs, None, "left_out", json!({ "leftOut": left_out(t)? }))?;
    }
    Ok(())
}
fn leave_out(t: &Transaction, evs: &mut Events, door: &Door, why: Why, n: i64) -> Res<()> {
    let first = t.query_row("SELECT 1 FROM door_left WHERE door=?1", [&door.name], |_| Ok(())).optional()?.is_none();
    t.execute("INSERT INTO door_left VALUES(?1,?5,?2,?2,?3,?4,0) ON CONFLICT(door) DO UPDATE SET count=count+?5, last=?2, why=?3, most=?4", params![door.name, util::now(), why.key(), door.per_hour, n])?;
    if first {
        tell(t, evs)?;
    }
    Ok(())
}
/// Why one more card of this door does not fit on the board, if it does not.
fn no_place(t: &Transaction, door: &Door) -> Res<Option<Why>> {
    let count = |sql: &str, p: &[&str]| Ok::<_, Fail>(t.query_row(&format!("SELECT count(*) FROM cards WHERE archived IS NULL AND {sql}"), rusqlite::params_from_iter(p), |r| r.get::<_, i64>(0))?);
    if count("source IN ('you','agent')", &[])? >= CARDS {
        return Ok(Some(Why::Full));
    }
    let many = count("id IN (SELECT card FROM door_cards WHERE door=?1)", &[&door.name])? >= OF_A_DOOR || count("id IN (SELECT card FROM door_cards)", &[])? >= OF_DOORS;
    Ok(many.then_some(Why::Many))
}
/// The door as it is at this moment, looked for in the same transaction that writes. `look`: this is the file of the doors.
fn at_the_door(t: &Transaction, door: &Door, look: bool) -> Res<Door> {
    if look {
        door.still(t)?.ok_or_else(no_password)
    } else {
        Ok(door.clone())
    }
}

impl Through {
    fn add(&mut self, r: &Report, now: i64) {
        self.times = self.times.saturating_add(r.times).min(MOST_TIMES);
        let (first, last) = r.when(now);
        let of = |s: &str| util::seconds_of(s).unwrap_or(now);
        self.first = util::iso(of(&self.first).min(first));
        self.last = util::iso(of(&self.last).max(last));
    }
}

impl Store {
    /// Counts one more report of this hour. `false`: the door is over its limit. That is about the door alone, and the only thing
    /// its sender hears; a board that is full is told to the person. The count is of this door, not of its name: one that the person
    /// revoked and made again starts from zero, and whoever only has the password of a door can do neither.
    pub fn knocked(&self, door: &Door, now: i64, look: bool) -> Res<bool> {
        self.change(|t, evs| {
            let door = at_the_door(t, door, look)?;
            t.execute("DELETE FROM door_hours WHERE hour<>?1", [now / 3600])?;
            let taken: i64 = t.query_row("INSERT INTO door_hours VALUES(?1,?2,1) ON CONFLICT(door) DO UPDATE SET taken=taken+1 RETURNING taken", params![door.id(), now / 3600], |r| r.get(0))?;
            if taken > door.per_hour {
                leave_out(t, evs, &door, Why::Limit, 1)?;
            }
            Ok(taken <= door.per_hour)
        })
    }
    /// Some reports did not get in for lack of a place.
    pub fn lost(&self, door: &Door, n: i64) -> Res<()> {
        self.change(|t, evs| leave_out(t, evs, door, Why::Busy, n))
    }
    /// Takes one report.
    pub fn report(&self, door: &Door, r: &Report, now: i64, look: bool) -> Res<()> {
        self.change(|t, evs| {
            let door = &at_the_door(t, door, look)?;
            let print = util::sha(&r.fingerprint);
            let same = cards(t, "WHERE id IN (SELECT card FROM door_cards WHERE door=?1 AND print=?2) ORDER BY ord DESC", [&door.name, &print])?;
            let old = same.iter().find(|c| c.column != Column::Done).or(same.first());
            // Of before it was done: it is late news, and not the error coming back.
            let late = |c: &Card| r.last.is_some_and(|l| c.done_at.as_deref().and_then(util::seconds_of).is_some_and(|d| l <= d));
            match old {
                Some(c) if c.column != Column::Done || late(c) => count(t, evs, c, r, now),
                Some(c) if door.when_done == WhenDone::Reopen && c.archived.is_none() => reopen(t, evs, door, c, r, now),
                _ => match (no_place(t, door)?, old) {
                    (Some(why), _) => leave_out(t, evs, door, why, 1),
                    (None, Some(c)) if door.when_done == WhenDone::Reopen => reopen(t, evs, door, c, r, now),
                    (None, _) => arrive(t, evs, door, &print, r, now),
                },
            }
        })
    }
    /// The person saw what a door left out.
    pub fn saw_left_out(&self, door: &str) -> Res<()> {
        self.change(|t, evs| {
            if t.execute("DELETE FROM door_left WHERE door=?1", [door])? > 0 {
                event(t, evs, None, "left_out", json!({ "leftOut": left_out(t)? }))?;
            }
            Ok(())
        })
    }
}
/// Once more. As with a comment, the version stays: whoever is editing the card has nothing to redo.
fn count(t: &Transaction, evs: &mut Events, old: &Card, r: &Report, now: i64) -> Res<()> {
    let mut c = old.clone();
    if let Some(d) = &mut c.more.door {
        d.add(r, now);
    }
    put(t, &c)?;
    if c.archived.is_some() {
        return Ok(());
    }
    event(t, evs, Some(c.source), "reported", json!({ "card": rules_of(t)?.shown(&c) }))
}
fn reopen(t: &Transaction, evs: &mut Events, door: &Door, old: &Card, r: &Report, now: i64) -> Res<()> {
    let who = Actor::Door(door.name.clone());
    if old.archived.is_some() {
        t.execute("UPDATE cards SET archived=NULL WHERE id=?1", [&old.id])?;
        note(t, &old.id, Some(&who), "unarchived", vec![])?;
        // A page counts what is in the archive, so it hears first that this one left.
        event(t, evs, Some(old.source), "unarchived", json!({ "card": rules_of(t)?.shown(&Card { archived: None, archived_by: None, ..old.clone() }) }))?;
    }
    let mut c = old.clone();
    if let Some(d) = &mut c.more.door {
        d.add(r, now);
    }
    (c.archived, c.archived_by, c.column, c.done_at, c.more.proof) = (None, None, Column::Next, None, None);
    c.updated_at = util::now();
    save(t, evs, Some(&who), old, &mut c)
}
/// A card for an agent. What the space asks and the door did not say keeps it as a draft, as with any other card.
fn arrive(t: &Transaction, evs: &mut Events, door: &Door, print: &str, r: &Report, now: i64) -> Res<()> {
    let mut c = Card::new(util::new_id(), Source::Agent, r.title.clone(), Column::Next);
    let (first, last) = r.when(now);
    c.made_by = Actor::Door(door.name.clone()).who();
    c.note = r.detail.clone();
    c.project = r.project.clone();
    c.link = r.link.clone();
    c.more.audience = Some(Audience::Agent);
    c.more.brief = r.brief.clone();
    c.more.door = Some(Through { name: door.name.clone(), times: r.times, first: util::iso(first), last: util::iso(last), removed: r.removed });
    put(t, &c)?;
    t.execute("INSERT INTO door_cards VALUES(?1,?2,?3)", [&c.id, &door.name, print])?;
    note(t, &c.id, Some(&Actor::Door(door.name.clone())), "created", vec![])?;
    event(t, evs, Some(c.source), "created", json!({ "card": rules_of(t)?.shown(&c) }))
}
