//! Areas: the parts a space splits its work into, each with a name, a color and a short word on how it is going.
//! They live in the file of the space, so the same id in two spaces is two areas that know nothing of each other.
//! An area is put away and never deleted: its cards stay where they are, and go on saying its name.
use crate::access::project_key;
use crate::rules::Rules;
use crate::spaces::slug_or;
use crate::store::{cards, event, fail, save, setting, squeeze, Actor, Card, Events, Fail, Res, Store, BULK};
use crate::util::{self, clip};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The page has each one for the light and the dark look, and its name in words. Red is not here: on the board it means "needs you".
pub const COLORS: [&str; 8] = ["blue", "teal", "green", "olive", "amber", "purple", "plum", "slate"];
const NAME: usize = 40;
const STATE: usize = 140;
/// Of those that are not put away.
const MOST: usize = 30;
/// In the settings of the space: the machine of the projects without a name in front, in `area_projects`.
const HOME: &str = "area_home";
pub const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS areas(id TEXT PRIMARY KEY, ord INTEGER NOT NULL, name TEXT NOT NULL, color TEXT NOT NULL, state TEXT, state_at TEXT, state_by TEXT, archived TEXT);
    CREATE TABLE IF NOT EXISTS area_projects(project TEXT PRIMARY KEY, area TEXT NOT NULL);";

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub id: String,
    pub name: String,
    pub color: String,
    pub state: Option<String>,
    pub state_at: Option<String>,
    /// Who wrote the state, as in the history of a card.
    pub state_by: Option<Value>,
    /// Since when it is put away.
    pub archived: Option<String>,
}

/// In the order the person gave them.
pub fn all(c: &Connection) -> Res<Vec<Area>> {
    let mut v = vec![];
    for r in c.prepare("SELECT id,name,color,state,state_at,state_by,archived FROM areas ORDER BY ord,id")?.query_map([], |r| {
        let by: Option<String> = r.get(5)?;
        Ok(Area { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, state: r.get(3)?, state_at: r.get(4)?, state_by: by.and_then(|b| serde_json::from_str(&b).ok()), archived: r.get(6)? })
    })? {
        v.push(r?);
    }
    Ok(v)
}
/// Is there one that a card can go to?
pub fn any(c: &Connection) -> Res<bool> {
    Ok(c.query_row("SELECT 1 FROM areas WHERE archived IS NULL", [], |_| Ok(())).optional()?.is_some())
}
/// The names by id, for whoever searches by what is on the screen.
pub fn names(c: &Connection) -> Res<HashMap<String, String>> {
    Ok(all(c)?.into_iter().map(|a| (a.id, a.name)).collect())
}
/// The ones a card can go to, in words.
pub fn list(areas: &[Area]) -> String {
    let l: Vec<String> = areas.iter().filter(|a| a.archived.is_none()).map(|a| format!("{} ({})", a.id, a.name)).collect();
    if l.is_empty() {
        "This space has no areas.".into()
    } else {
        format!("The areas of this space: {}.", l.join(", "))
    }
}
pub fn unknown(areas: &[Area], id: &str) -> Fail {
    Fail(422, "unknown_area", format!("There is no area with the id {}. {}", clip(id, 40), list(areas)))
}
/// The area somebody sent for a card. `old`: the one it already has, which may be put away.
pub fn pick(c: &Connection, v: &Value, old: Option<&str>) -> Res<Option<String>> {
    let id = squeeze(v, "The area", 200)?;
    if id.is_empty() || Some(id.as_str()) == old {
        return Ok(Some(id).filter(|i| !i.is_empty()));
    }
    let all = all(c)?;
    match all.iter().find(|a| a.id == id) {
        None => Err(unknown(&all, &id)),
        Some(a) if a.archived.is_some() => Err(put_away(a)),
        Some(_) => Ok(Some(id)),
    }
}
fn put_away(a: &Area) -> Fail {
    Fail(409, "area_archived", format!("The area {} is put away. The person can bring it back.", a.name))
}
fn missing() -> Fail {
    Fail(404, "no_area", "This area does not exist.".into())
}

// ---- the T3 Code projects that go to an area ----
pub fn by_project(c: &Connection) -> Res<HashMap<String, String>> {
    let mut q = c.prepare("SELECT project,area FROM area_projects")?;
    let r = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    Ok(r)
}
/// The area of a card that mirrors T3 Code comes from its project here, never from where the card was before.
pub fn place(rule: &HashMap<String, String>, c: &mut Card) {
    c.more.area = c.t3_project.as_ref().and_then(|p| rule.get(p)).cloned();
}
/// The project went to another space, and the areas of that one are others.
pub fn leave(t: &Transaction, project: &str) -> Res<()> {
    t.execute("DELETE FROM area_projects WHERE project=?1", [project])?;
    Ok(())
}

fn name(t: &Connection, v: &Value, id: &str) -> Res<String> {
    let name = squeeze(v, "The name", NAME)?;
    if name.is_empty() {
        return fail(422, "no_area_name", "Give the area a name.");
    }
    // Also not that of one that is put away: cards still say it.
    if all(t)?.iter().any(|a| a.id != id && util::plain(&a.name) == util::plain(&name)) {
        return fail(409, "area_name_taken", "There is already an area with this name. It may be put away.");
    }
    Ok(name)
}
fn color(v: &Value) -> Res<String> {
    match v.as_str().filter(|c| COLORS.contains(c)) {
        Some(c) => Ok(c.into()),
        None => Err(Fail(422, "bad_color", format!("The color is one of these: {}.", COLORS.join(", ")))),
    }
}
fn room(t: &Connection) -> Res<()> {
    if all(t)?.iter().filter(|a| a.archived.is_none()).count() >= MOST {
        return Err(Fail(422, "too_many_areas", format!("A space has up to {MOST} areas. Put one away first.")));
    }
    Ok(())
}
fn write_state(t: &Transaction, id: &str, who: &Actor, v: &Value) -> Res<()> {
    let state = Some(squeeze(v, "The state", STATE)?).filter(|s| !s.is_empty());
    let (at, by) = (state.as_ref().map(|_| util::now()), state.as_ref().map(|_| who.json().to_string()));
    t.execute("UPDATE areas SET state=?2, state_at=?3, state_by=?4 WHERE id=?1", params![id, state, at, by])?;
    Ok(())
}

impl Store {
    pub fn areas(&self) -> Res<Vec<Area>> {
        self.look(all)
    }
    /// Does something to the areas and tells the open pages. Where cards have to say their area, having none or some moves cards too.
    fn on_areas<T>(&self, f: impl FnOnce(&Transaction) -> Res<T>) -> Res<T> {
        self.change(|t, evs| {
            let (before, had, behind) = (all(t)?, any(t)?, self.behind(t)?);
            let r = f(t)?;
            let now = all(t)?;
            if now != before {
                self.keep_told(t)?;
                let asked = Rules::parse(setting(t, crate::rules::SETTING)?.as_deref())?.asks_area();
                if behind || (asked && had != any(t)?) {
                    event(t, evs, None, "reset", Value::Null)?;
                } else {
                    event(t, evs, None, "areas", json!({ "areas": now }))?;
                }
            }
            Ok(r)
        })
    }
    pub fn new_area(&self, who: &Actor, body: &Value) -> Res<Area> {
        only(body, &["name", "color", "state"])?;
        self.on_areas(|t| {
            let name = name(t, &body["name"], "")?;
            room(t)?;
            let there = all(t)?;
            let base = slug_or(&name, "area");
            let id = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(|id| there.iter().all(|a| a.id != *id)).unwrap_or(base);
            // The one that is used least, so that two areas look alike only when there are more areas than colors.
            let color = match &body["color"] {
                Value::Null => COLORS.iter().min_by_key(|c| there.iter().filter(|a| a.archived.is_none() && a.color == **c).count()).unwrap_or(&COLORS[0]).to_string(),
                v => color(v)?,
            };
            t.execute("INSERT INTO areas(id,ord,name,color) VALUES(?1,(SELECT coalesce(max(ord),0)+1 FROM areas),?2,?3)", [&id, &name, &color])?;
            write_state(t, &id, who, &body["state"])?;
            find(t, &id)
        })
    }
    /// The person changes everything about an area; an agent, only the word on how it is going.
    pub fn change_area(&self, who: &Actor, id: &str, body: &Value) -> Res<Area> {
        only(body, &["name", "color", "state", "archived"])?;
        if *who != Actor::You && body.as_object().is_some_and(|o| o.keys().any(|k| k != "state")) {
            return fail(403, "person_only", "An agent can only change the state of an area.");
        }
        self.on_areas(|t| {
            let old = find(t, id)?;
            if old.archived.is_some() && body.get("state").is_some() && body["archived"] != false {
                return Err(put_away(&old));
            }
            if let Some(v) = body.get("name") {
                t.execute("UPDATE areas SET name=?2 WHERE id=?1", [id, &name(t, v, id)?])?;
            }
            if let Some(v) = body.get("color") {
                t.execute("UPDATE areas SET color=?2 WHERE id=?1", [id, &color(v)?])?;
            }
            if let Some(v) = body.get("state") {
                write_state(t, id, who, v)?;
            }
            match body.get("archived").map(|v| v.as_bool().ok_or(Fail(422, "bad_field", "archived is true or false.".into()))).transpose()? {
                Some(true) if old.archived.is_none() => {
                    t.execute("UPDATE areas SET archived=?2 WHERE id=?1", [id, &util::now()])?;
                }
                Some(false) if old.archived.is_some() => {
                    room(t)?;
                    t.execute("UPDATE areas SET archived=NULL WHERE id=?1", [id])?;
                }
                _ => {}
            }
            find(t, id)
        })
    }
    /// Puts them in this order. Those that are not named keep theirs, after the others.
    pub fn order_areas(&self, ids: &Value) -> Res<Vec<Area>> {
        let Some(ids) = ids.as_array().and_then(|l| l.iter().map(Value::as_str).collect::<Option<Vec<_>>>()) else { return fail(422, "bad_field", "Send { \"order\": [ids] }.") };
        self.on_areas(|t| {
            let mut left = all(t)?;
            let mut order = vec![];
            for id in ids {
                let at = left.iter().position(|a| a.id == id).ok_or_else(missing)?; // twice is as wrong as unknown
                order.push(left.remove(at));
            }
            for (n, a) in order.iter().chain(&left).enumerate() {
                t.execute("UPDATE areas SET ord=?2 WHERE id=?1", params![a.id, n as i64 + 1])?;
            }
            all(t)
        })
    }
    /// The conversations of a T3 Code project go to this area, the ones that are already here too. `null` ends that.
    pub fn send_to_area(&self, project: &str, area: &Value) -> Res<()> {
        self.change(|t, evs| {
            let old = by_project(t)?.remove(project);
            let area = pick(t, area, old.as_deref())?;
            leave(t, project)?;
            if let Some(a) = &area {
                t.execute("INSERT INTO area_projects VALUES(?1,?2)", [project, a])?;
            }
            for old in cards(t, "WHERE source='t3' AND data->>'$.t3Project'=?1 ORDER BY ord", [project])? {
                let mut c = old.clone();
                c.more.area = area.clone();
                save(t, evs, None, &old, &mut c)?;
            }
            reset_if_many(t, evs)
        })
    }
    /// The machine at home is `home` now. Its projects have no name in front, and those of the others do: see `access::project_key`. The
    /// file knows whose the ones without a name are, so doing this twice, or late, is the same as once.
    pub fn areas_follow_home(&self, home: &str) -> Res<()> {
        self.change(|t, _| {
            let old = setting(t, HOME)?;
            if old.as_deref() == Some(home) {
                return Ok(());
            }
            if let Some(old) = old {
                t.execute("UPDATE OR REPLACE area_projects SET project=?1||project WHERE instr(project,char(31))=0", [project_key(&old, "")])?;
            }
            rename_machine(t, home, "")?;
            t.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2", [HOME, home])?;
            Ok(())
        })
    }
    /// The same machine under another name.
    pub fn areas_of_machine(&self, from: &str, to: &str) -> Res<()> {
        self.change(|t, _| rename_machine(t, from, to))
    }
    /// By `access::project_key`.
    pub fn area_projects(&self) -> Res<HashMap<String, String>> {
        self.look(by_project)
    }
}
fn rename_machine(t: &Transaction, from: &str, to: &str) -> Res<()> {
    let (from, to) = (project_key(from, ""), project_key(to, ""));
    t.execute("UPDATE OR REPLACE area_projects SET project=?2||substr(project,length(?1)+1) WHERE substr(project,1,length(?1))=?1", [from, to])?;
    Ok(())
}
fn reset_if_many(t: &Transaction, evs: &mut Events) -> Res<()> {
    if evs.len() > BULK {
        evs.clear();
        event(t, evs, None, "reset", Value::Null)?;
    }
    Ok(())
}
fn find(t: &Connection, id: &str) -> Res<Area> {
    all(t)?.into_iter().find(|a| a.id == id).ok_or_else(missing)
}
/// Refuses a field that nobody can write, by its name.
pub fn only(body: &Value, fields: &[&str]) -> Res<()> {
    let Some(o) = body.as_object() else { return fail(400, "bad_json", "Send a JSON object.") };
    match o.keys().find(|k| !fields.contains(&k.as_str())) {
        Some(k) => Err(Fail(422, "unknown_field", format!("{} cannot be written.", clip(k, 40)))),
        None => Ok(()),
    }
}

// ---- the command line ----
fn row(a: &Area) -> String {
    let (state, away) = (a.state.as_ref().map(|s| format!("  {s}")).unwrap_or_default(), if a.archived.is_some() { "  (put away)" } else { "" });
    format!("{}  {}  {}{state}{away}", a.id, a.name, a.color)
}
/// What `boardlings area …` does, and what it answers. `None`: there is no such command.
pub fn command(store: &Store, words: &[&str], color: Option<&str>, state: Option<&str>) -> Res<Option<String>> {
    let mut set = serde_json::Map::new();
    if let Some(c) = color {
        set.insert("color".into(), json!(c));
    }
    if let Some(s) = state {
        set.insert("state".into(), if s == "none" { Value::Null } else { json!(s) });
    }
    let mut change = |id: &str, k: &str, v: Value| {
        set.insert(k.into(), v);
        store.change_area(&Actor::You, id, &json!(set)).map(|a| Some(row(&a)))
    };
    let lines = |l: Vec<Area>| Ok(Some(if l.is_empty() { "This space has no areas.".into() } else { l.iter().map(row).collect::<Vec<_>>().join("\n") }));
    match words {
        ["new", name] => {
            set.insert("name".into(), json!(name));
            Ok(Some(row(&store.new_area(&Actor::You, &json!(set))?)))
        }
        ["list"] => lines(store.areas()?),
        ["rename", id, name] => change(id, "name", json!(name)),
        ["archive", id] => change(id, "archived", json!(true)),
        ["restore", id] => change(id, "archived", json!(false)),
        ["set", _] if set.is_empty() => fail(422, "nothing", "Say what to change: --color or --state. See boardlings --help."),
        ["set", id] => store.change_area(&Actor::You, id, &json!(set)).map(|a| Some(row(&a))),
        ["order", ids @ ..] if !ids.is_empty() => lines(store.order_areas(&json!(ids))?),
        _ => Ok(None),
    }
}
