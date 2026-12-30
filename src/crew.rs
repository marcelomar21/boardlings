//! Agents with a name: the person gives an agent a name, a role and a piece, and says whose work it is, that of a key or that of a
//! T3 Code conversation. It is on the board from then on, also with nothing to do, and stays the same when the conversation starts again.
//! Nothing of this is written on the cards nor next to the agents: `dress` puts it on whatever leaves the server. So a new name holds
//! at once, and an earlier version, which knows none of it, finds what it always wrote.
use crate::access::machine_in;
use crate::areas::only;
use crate::spaces::slug_or;
use crate::store::{cards, event, fail, squeeze, Agent, Card, Fail, Res, State, Store, Worker, KEY_AGENT};
use crate::t3::card_id;
use crate::util::{self, clip};
use rusqlite::{params, Connection, Transaction};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The pieces of `web/characters.js`.
pub const FIGURES: [&str; 11] = ["peg", "pawn", "spool", "bell", "skittle", "stack", "bead", "cone", "barrel", "goblet", "finial"];
const NAME: usize = 40;
const ROLE: usize = 60;
const LINK: usize = 200;
const MOST: usize = 30;
pub const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS crew(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, name TEXT NOT NULL, role TEXT, figure TEXT, key TEXT, conversation TEXT, own_name INTEGER NOT NULL DEFAULT 0, seen TEXT NOT NULL, at TEXT);";

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    pub figure: Option<String>,
    /// The name of an agent key.
    pub key: Option<String>,
    /// The title or the id of a T3 Code conversation, as the person wrote it.
    pub conversation: Option<String>,
    /// It may change its own name and role.
    pub own_name: bool,
    seen: String,
    /// The conversation it is in now, by the id of its card.
    at: Option<String>,
}
/// What the board says about an agent only when it has a name of its own.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Named {
    pub fixed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figure: Option<String>,
    /// Its key, which signs the comments and the history.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}
impl Member {
    /// Its id for everyone who reads the board. It does not change with the key or the conversation.
    fn agent_id(&self) -> String {
        format!("crew-{}", self.id)
    }
    /// The agent as it is stored, under the id of its key or of its conversation.
    fn stored_as(&self) -> Option<String> {
        self.key.as_ref().map(|k| format!("{KEY_AGENT}{k}")).or(self.at.clone())
    }
    fn is(&self, stored: &str) -> bool {
        self.stored_as().as_deref() == Some(stored)
    }
    fn named(&self) -> Option<Named> {
        Some(Named { fixed: true, role: self.role.clone(), figure: self.figure.clone(), key: self.key.clone() })
    }
    /// With nothing to do.
    fn idle(&self) -> Agent {
        let worker = Worker { id: self.agent_id(), name: self.name.clone(), kind: "agent".into(), model: None, state: State::Idle, step: String::new() };
        Agent { worker, card: None, seen_at: self.seen.clone(), said: None, named: self.named() }
    }
    fn wears(&self, mut a: Agent) -> Agent {
        self.dress(&mut a.worker);
        // Silence is news about somebody who was on a card. Without one, it is only resting.
        if a.card.is_none() && a.said.is_none() && a.worker.state == State::Away {
            a.worker.state = State::Idle;
        }
        a.named = self.named();
        a
    }
    fn dress(&self, w: &mut Worker) {
        (w.id, w.name) = (self.agent_id(), self.name.clone());
        if w.kind.is_empty() {
            w.kind = "agent".into();
        }
        // Of a conversation the step only repeats the state, in English.
        if self.conversation.is_some() {
            w.step.clear();
        }
    }
    /// For the person, who made it.
    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "role": self.role, "figure": self.figure, "key": self.key, "conversation": self.conversation, "ownName": self.own_name })
    }
}

pub fn all(c: &Connection) -> Res<Vec<Member>> {
    let mut q = c.prepare("SELECT id,name,role,figure,key,conversation,own_name,seen,at FROM crew ORDER BY ord,id")?;
    let r = q.query_map([], |r| Ok(Member { id: r.get(0)?, name: r.get(1)?, role: r.get(2)?, figure: r.get(3)?, key: r.get(4)?, conversation: r.get(5)?, own_name: r.get(6)?, seen: r.get(7)?, at: r.get(8)? }))?.collect::<Result<_, _>>()?;
    Ok(r)
}
/// Gives whoever is on a card the name the person chose.
pub fn dress(crew: &[Member], w: &mut Worker) {
    if let Some(m) = crew.iter().find(|m| m.is(&w.id)) {
        m.dress(w);
    }
}
/// The same for an agent.
pub fn dressed(c: &Connection, a: &Agent) -> Res<Agent> {
    Ok(all(c)?.iter().find(|m| m.is(&a.worker.id)).map_or(a.clone(), |m| m.wears(a.clone())))
}
/// Everyone on the board: those with a name first, always, and then the others. `t3`: whoever asks may know about T3 Code. The others do
/// not hear even that there is such an agent.
pub fn muster(crew: &[Member], mut stored: Vec<Agent>, t3: bool) -> Vec<Agent> {
    let mut v = vec![];
    for m in crew.iter().filter(|m| t3 || m.conversation.is_none()) {
        v.push(match stored.iter().position(|a| m.is(&a.worker.id)) {
            Some(i) => m.wears(stored.remove(i)),
            None => m.idle(),
        });
    }
    v.append(&mut stored);
    v
}
/// An agent is leaving the board. One with a name stays, with nothing to do.
pub fn stays(t: &Transaction, id: &str, seen: &str) -> Res<Option<Agent>> {
    let Some(mut m) = all(t)?.into_iter().find(|m| m.is(id)) else { return Ok(None) };
    t.execute("UPDATE crew SET seen=?2 WHERE id=?1", [&m.id, seen])?;
    m.seen = seen.into();
    Ok(Some(m.idle()))
}
/// Is this the conversation the person wrote down, by its id or by its title?
fn matches(link: &str, c: &Card) -> bool {
    let machine = c.t3_project.as_deref().map_or("", machine_in);
    let id = |s: &str| c.id == s || c.id == card_id(machine, &format!("t3-{s}"));
    id(link) || id(&util::sha(link)[..32]) || (!c.untitled && util::plain(&c.title) == util::plain(link))
}
/// Finds the conversation each one is in. Of many with the same title it is the newest that is going on, or else the newest: that is what
/// starting again looks like. With none, it stays where it was. `true`: somebody changed places.
pub fn follow(t: &Transaction, cards: &[Card]) -> Res<bool> {
    let (mut taken, mut moved) = (HashSet::new(), false);
    for m in all(t)? {
        let Some(link) = &m.conversation else { continue };
        let found = cards.iter().filter(|c| !taken.contains(&c.id) && matches(link, c)).max_by_key(|c| (c.agent.is_some() && c.lost_since.is_none(), util::seconds_of(&c.created_at), &c.id));
        let at = found.map(|c| c.id.clone()).or(m.at.clone()).filter(|a| !taken.contains(a));
        taken.extend(at.clone());
        if at != m.at {
            moved = true;
            t.execute("UPDATE crew SET at=?2 WHERE id=?1", params![m.id, at])?;
        }
    }
    Ok(moved)
}
/// The conversation is in another space now, or T3 Code is gone. `None`: all of them.
pub fn forget(t: &Transaction, conversation: Option<&str>) -> Res<()> {
    t.execute("UPDATE crew SET at=NULL WHERE ?1 IS NULL OR at=?1", [conversation])?;
    Ok(())
}

/// Puts what was sent on `m`, and says no to what does not fit.
fn apply(t: &Connection, m: &mut Member, body: &Value) -> Res<()> {
    let some = |v: &Value, name: &str, max: usize| squeeze(v, name, max).map(|s| Some(s).filter(|s| !s.is_empty()));
    let others: Vec<Member> = all(t)?.into_iter().filter(|o| o.id != m.id).collect();
    if let Some(v) = body.get("name") {
        m.name = squeeze(v, "The name", NAME)?;
    }
    if m.name.is_empty() {
        return fail(422, "no_agent_name", "Give the agent a name.");
    }
    if others.iter().any(|o| util::plain(&o.name) == util::plain(&m.name)) {
        return fail(409, "agent_name_taken", "Another agent of this space has this name.");
    }
    if let Some(v) = body.get("role") {
        m.role = some(v, "The role", ROLE)?;
    }
    if let Some(v) = body.get("figure") {
        m.figure = some(v, "The piece", 20)?;
        if m.figure.as_ref().is_some_and(|f| !FIGURES.contains(&f.as_str())) {
            return Err(Fail(422, "bad_figure", format!("The piece is one of these: {}.", FIGURES.join(", "))));
        }
    }
    let (key, conversation) = (some(&body["key"], "The key", NAME)?, some(&body["conversation"], "The conversation", LINK)?);
    if key.is_some() && conversation.is_some() {
        return fail(422, "one_link", "An agent has a key or a conversation, not both.");
    }
    let before = (m.key.clone(), m.conversation.clone());
    if body.get("key").is_some() || conversation.is_some() {
        m.key = key.clone();
    }
    if body.get("conversation").is_some() || key.is_some() {
        m.conversation = conversation;
    }
    if before != (m.key.clone(), m.conversation.clone()) {
        m.at = None;
    }
    let same = |a: &Option<String>, b: &Option<String>| a.as_deref().zip(b.as_deref()).is_some_and(|(a, b)| util::plain(a) == util::plain(b));
    if others.iter().any(|o| (o.key.is_some() && o.key == m.key) || same(&o.conversation, &m.conversation)) {
        return fail(409, "link_taken", "Another agent already has this key or this conversation.");
    }
    if let Some(v) = body.get("ownName") {
        m.own_name = v.as_bool().ok_or(Fail(422, "bad_field", "ownName is true or false.".into()))?;
    }
    Ok(())
}
fn put(t: &Transaction, m: &Member) -> Res<()> {
    t.execute(
        "INSERT INTO crew(id,ord,name,role,figure,key,conversation,own_name,seen,at) VALUES(?1,(SELECT coalesce(max(ord),0)+1 FROM crew),?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET name=?2,role=?3,figure=?4,key=?5,conversation=?6,own_name=?7,at=?9",
        params![m.id, m.name, m.role, m.figure, m.key, m.conversation, m.own_name, m.seen, m.at],
    )?;
    Ok(())
}
fn find(t: &Connection, id: &str) -> Res<Member> {
    all(t)?.into_iter().find(|m| m.id == id).ok_or(Fail(404, "no_agent", "This agent does not exist.".into()))
}
const FIELDS: [&str; 6] = ["name", "role", "figure", "key", "conversation", "ownName"];

impl Store {
    pub fn crew(&self) -> Res<Vec<Value>> {
        self.look(|c| Ok(all(c)?.iter().map(Member::json).collect()))
    }
    /// Changes who is who. Names are on the cards too, so every open page reads the board again.
    fn on_crew<T>(&self, f: impl FnOnce(&Transaction) -> Res<T>) -> Res<T> {
        self.change(|t, evs| {
            let before = all(t)?;
            let r = f(t)?;
            follow(t, &cards(t, "WHERE source='t3'", [])?)?;
            if all(t)? != before {
                self.keep_told(t)?;
                event(t, evs, None, "reset", Value::Null)?;
            }
            Ok(r)
        })
    }
    pub fn new_member(&self, body: &Value) -> Res<Value> {
        only(body, &FIELDS)?;
        self.on_crew(|t| {
            let there = all(t)?;
            if there.len() >= MOST {
                return Err(Fail(422, "too_many_agents", format!("A space has up to {MOST} agents with a name.")));
            }
            let mut m = Member { id: String::new(), name: String::new(), role: None, figure: None, key: None, conversation: None, own_name: false, seen: util::now(), at: None };
            apply(t, &mut m, body)?;
            let base = slug_or(&m.name, "agent");
            // `me` is how an agent calls itself in an address.
            m.id = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(|id| id != "me" && there.iter().all(|o| o.id != *id)).unwrap_or(base);
            put(t, &m)?;
            Ok(m.json())
        })
    }
    pub fn change_member(&self, id: &str, body: &Value) -> Res<Value> {
        only(body, &FIELDS)?;
        self.on_crew(|t| {
            let mut m = find(t, id)?;
            apply(t, &mut m, body)?;
            put(t, &m)?;
            Ok(m.json())
        })
    }
    /// Only the name goes: the key, the conversation and the cards stay as they are.
    pub fn drop_member(&self, id: &str) -> Res<()> {
        self.on_crew(|t| {
            let m = find(t, id)?;
            t.execute("DELETE FROM crew WHERE id=?1", [m.id])?;
            Ok(())
        })
    }
    /// An agent changes its own name and role, if the person lets it.
    pub fn rename_self(&self, key: &str, body: &Value) -> Res<Value> {
        self.on_crew(|t| {
            let Some(mut m) = all(t)?.into_iter().find(|m| m.key.as_deref() == Some(key)) else {
                return fail(403, "no_own_name", "The person did not give this agent a name on the board yet.");
            };
            if !m.own_name {
                return fail(403, "name_is_fixed", "The person chose the name and the role of this agent. Only the person changes them.");
            }
            if let Some(k) = body.as_object().into_iter().flatten().map(|(k, _)| k).find(|k| !["name", "role"].contains(&k.as_str())) {
                return Err(Fail(403, "person_only", format!("Only the person changes {}.", clip(k, 40))));
            }
            only(body, &["name", "role"])?;
            apply(t, &mut m, body)?;
            put(t, &m)?;
            Ok(json!({ "id": m.agent_id(), "name": m.name, "role": m.role }))
        })
    }
}
