//! The T3 Code connection, through the door T3 Code documents for outside agents: OAuth with PKCE, then MCP, read only.
//! Three tools are called, and no other: `TOOLS`. Messages are never read.
//!
//! T3 Code answers for the other machines the person linked to it, so one connection shows them all. Each of those is read on its own
//! (`follow`), so that one that is slow or gone holds up nobody.
use crate::access::{machine_in, project_key, Access, MAIN};
use crate::client::{self, Answer, Bad, Line, Origin, Owner, Silence};
use crate::leave_out::{space_in, Change, LeaveOut};
use crate::paths;
use crate::said::Notice;
use crate::spaces::Spaces;
use crate::store::{fail, Card, Column, Fail, Pull, Reason, Res, Source, State as Doing, Worker};
use crate::util::{self, clip, lock};
use hyper::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub const SCOPE: &str = "orchestration:read";
const APPROVAL: Duration = Duration::from_secs(10 * 60);
const PENDING: usize = 8;
const ANSWER: Duration = Duration::from_secs(10);
/// For `Config::slowest`, except in tests.
pub const SLOWEST: Duration = Duration::from_secs(60);
/// The last one lists the linked machines, and asks each of them if it is there.
const TOOLS: [&str; 3] = ["t3_thread_list", "t3_project_list", "t3_environment_links"];
const PAGES: usize = 20;
/// What the other machines may take: how many there are, and for each one the pages, conversations, bytes and time of a reading.
const MACHINES: usize = 16;
const FAR_PAGES: usize = 5;
const FAR_ROWS: usize = 500;
const FAR_BYTES: usize = 8 * 1024 * 1024;
const FAR_TIME: Duration = Duration::from_secs(30);
const MACHINE_NAME: usize = 60;
/// How long a conversation that was settled stays on the board. One that nobody settled has no such limit.
const RECENT_S: i64 = 24 * 3600;
/// A command that moves cards to where a new rule wants them is over by then.
const SETTLED: Duration = Duration::from_secs(5);
/// What the person is told when the other side was not trusted.
fn distrust(s: Silence) -> Option<Notice> {
    match s {
        Silence::Down => None,
        Silence::Unproven => Some(Notice::Unproven),
        Silence::Stranger => Some(Notice::Stranger),
        Silence::Untrusted => Some(Notice::Untrusted),
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    NotFound,
    Found,
    Connecting,
    Connected,
    Lost,
    Expired,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Status {
    pub state: Link,
    pub origin: Option<String>,
    pub since: Option<String>,
    pub threads: usize,
    pub message: Option<&'static str>,
    /// Of the message: the page has the same sentence in the language of the person.
    pub code: Option<Notice>,
}
/// What the token file holds. It has no `Debug`, so it cannot be printed by accident.
#[derive(Serialize, Deserialize, Clone)]
struct Saved {
    origin: String,
    mcp: String,
    revoke: String,
    token: String,
    expires: i64,
}
/// Where T3 Code said its doors are; every one of them checked to be at the same origin.
#[derive(Clone)]
struct Doors {
    origin: Origin,
    /// As T3 Code wrote it: the return of a sign-in has to bring exactly the same.
    issuer: String,
    mcp: String,
    authorize: String,
    token: String,
    register: String,
    revoke: String,
}
/// A sign-in that waits for the person to approve it.
struct Pending {
    doors: Doors,
    client: String,
    verifier: String,
    until: Instant,
}
/// Another machine, that T3 Code answers for.
struct Machine {
    name: String,
    /// As it last said, and with whatever a space kept until it says something.
    cards: Vec<Card>,
    /// By `project_key`.
    projects: BTreeMap<String, String>,
    /// When it last answered. `None`: never, that we know of.
    seen: Option<String>,
    /// It answered since the program started.
    heard: bool,
    lost: bool,
    /// The link has to be approved again in T3 Code.
    expired: bool,
    hidden: Hidden,
}
/// What was read and gets no card, by the id its card would have.
#[derive(Default)]
struct Hidden {
    subagents: HashSet<String>,
    /// Left out by the person.
    out: HashSet<String>,
}
/// Takes what the person leaves out from the cards. Nothing but the id of it is kept.
fn sift(cards: &mut Vec<Card>, hidden: &mut Hidden, rule: &LeaveOut) {
    cards.retain(|c| {
        let out = rule.takes(c);
        if out {
            hidden.out.insert(c.id.clone());
        }
        !out
    });
}
impl Machine {
    fn new(name: String) -> Self {
        Self { name, cards: vec![], projects: BTreeMap::new(), seen: None, heard: false, lost: false, expired: false, hidden: Hidden::default() }
    }
    /// The cards as they go to the board. Those of a machine without contact stay where they were, with nobody moving.
    fn shown(&self, now: i64) -> impl Iterator<Item = Card> + '_ {
        // It cannot say any more that a day went by since something was settled. What is at rest has no such limit.
        let old = move |c: &&Card| self.lost && !c.resting && c.done_at.as_deref().and_then(util::seconds_of).is_some_and(|s| now - s >= RECENT_S);
        self.cards.iter().filter(move |c| !old(c)).map(|c| {
            // Only a machine that answered has cards, so the date of the card is for when the other one could not be kept.
            let since = || self.seen.clone().unwrap_or_else(|| c.updated_at.clone());
            let mut c = Card { machine: Some(self.name.clone()), lost_since: self.lost.then(since), ..c.clone() };
            if self.lost {
                away(&mut c);
            }
            c
        })
    }
}
fn away(c: &mut Card) {
    if let Some(a) = c.agent.as_mut() {
        a.state = Doing::Away;
    }
}
/// Who T3 Code says that is linked.
struct Links {
    me: String,
    all: Vec<Far>,
    /// `false`: something in the list made no sense, so whoever is missing may still be there.
    whole: bool,
}
struct Far {
    id: String,
    name: String,
    expired: bool,
}
struct Inner {
    /// `threads` counts every space here. Each space hears only its own number, in `status`.
    status: Status,
    /// Conversations in each space.
    counts: HashMap<String, usize>,
    /// The projects of the machine T3 Code is connected at, by `project_key`, for the person to choose where each one goes.
    projects: BTreeMap<String, String>,
    /// The machine T3 Code is connected at. An old T3 Code does not say: then it is `""`, home, or its address.
    me: Option<String>,
    /// It could not be asked which machine that is, so `me` is only its address: see `T3::sure`.
    unsure: bool,
    /// See `Access::home`.
    home: Option<String>,
    /// The cards of the machine T3 Code is connected at. `None` until its first answer: before that, nothing goes to the boards.
    cards: Option<Vec<Card>>,
    /// Of the same machine.
    hidden: Hidden,
    /// What the boards were last cleaned by.
    rule: LeaveOut,
    machines: BTreeMap<String, Machine>,
    /// The group each conversation was last known to have, by the id of its card. Only in memory. See `known_groups`.
    groups: HashMap<String, Group>,
    /// When to tell the pages again about a rule that changed. See `T3::heed`.
    tell_again: Option<Instant>,
    /// Linked, and more than `MACHINES`.
    left_out: usize,
    /// The list of machines arrived since the connection was made or the program started.
    listed: bool,
    origin: Option<Origin>,
    saved: Option<Saved>,
    /// Changes whenever the token does, so an answer that was on its way is thrown out.
    turn: u64,
    pending: HashMap<String, Pending>,
}
pub struct Config {
    /// `None` means nothing may be stored, so nothing can be connected (`boardlings demo`).
    pub token: Option<PathBuf>,
    pub candidates: Vec<Origin>,
    /// The `t3` program. What it says about the address comes before the candidates.
    pub cli: Option<PathBuf>,
    pub port: u16,
    pub every: Duration,
    /// Time between two looks for a T3 Code that is not connected.
    pub look_again: Duration,
    /// Time between two readings of each of the other machines, and of the list of them.
    pub machines: Duration,
    /// The longest rest between two readings, however slow they are or however many failed.
    pub slowest: Duration,
    /// What `--public-url` gave, without `https://`. The person comes back there from the approval.
    pub public: Option<String>,
    /// `client::owner`, except in tests.
    pub owner: Owner,
}
pub struct T3 {
    config: Config,
    spaces: Arc<Spaces>,
    access: Arc<Access>,
    inner: Mutex<Inner>,
    wake: Notify,
    /// A connection began or ended: `Inner::turn` is another.
    turned: Notify,
}
#[derive(Debug, PartialEq)]
enum Trouble {
    Down,
    /// It was not proven in time that our own user answers there.
    Unproven,
    /// Another user of this computer answers there.
    Stranger,
    /// The certificate is not good.
    Untrusted,
    /// Our own clock says it ended.
    Expired,
    /// Whoever answered says it ended.
    Refused,
    Strange,
}
impl From<Silence> for Trouble {
    fn from(s: Silence) -> Self {
        match s {
            Silence::Down => Trouble::Down,
            Silence::Unproven => Trouble::Unproven,
            Silence::Stranger => Trouble::Stranger,
            Silence::Untrusted => Trouble::Untrusted,
        }
    }
}

async fn page(line: &mut Line, path: &str) -> Result<Value, Silence> {
    let a = line.call(Method::GET, path, &[("accept", "application/json")], String::new(), Duration::from_secs(5)).await?;
    a.json().filter(|_| a.status == 200).ok_or(Silence::Down)
}
async fn discover(o: &Origin, owner: Owner) -> Result<Doors, Silence> {
    let mut line = Line::new(o, owner);
    let r = page(&mut line, "/.well-known/oauth-protected-resource").await?;
    if r["resource_name"] != "T3 Code" {
        return Err(Silence::Down);
    }
    let s = page(&mut line, "/.well-known/oauth-authorization-server").await?;
    doors(o, &r, &s).ok_or(Silence::Down)
}
fn doors(o: &Origin, r: &Value, s: &Value) -> Option<Doors> {
    let door = |v: &Value| v.as_str().and_then(|u| o.path_of(u)).map(String::from);
    let s256 = s["code_challenge_methods_supported"].as_array()?.iter().any(|m| m == "S256");
    let issuer = s["issuer"].as_str().filter(|i| o.is(i))?;
    if !s256 {
        return None;
    }
    Some(Doors {
        origin: o.clone(),
        issuer: issuer.into(),
        mcp: door(&r["resource"])?,
        authorize: door(&s["authorization_endpoint"]).filter(|p| !p.contains('?'))?,
        token: door(&s["token_endpoint"])?,
        register: door(&s["registration_endpoint"])?,
        revoke: door(&s["revocation_endpoint"])?,
    })
}
/// `t3 <folder>` starts a server, so the subcommand is only called once the help says it exists.
async fn ask_cli(program: &Path) -> Option<Origin> {
    let run = async |args: &[&str]| {
        let mut c = tokio::process::Command::new(program);
        c.args(args).env_remove(crate::signin::SECRET).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
        let o = tokio::time::timeout(Duration::from_secs(5), c.output()).await.ok()?.ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    run(&["--help"]).await?.lines().find(|l| l.split_whitespace().next() == Some("mcp"))?;
    let v: Value = serde_json::from_str(&run(&["mcp", "url", "--json"]).await?).ok()?;
    // What is found without the person is only ever on this computer.
    Origin::parse(v["url"].as_str()?).filter(Origin::local)
}
/// The name T3 Code has for a machine, fit to be shown. The person wrote it, on any computer.
fn machine_name(v: &Value) -> String {
    let odd = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    clip(&v.as_str().unwrap_or("").chars().map(|c| if odd(c) { ' ' } else { c }).collect::<String>(), MACHINE_NAME)
}
fn machine_id(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 200 && s.bytes().all(|b| b.is_ascii_graphic()) && !s.starts_with('@')).map(String::from)
}
fn links(v: &Value, now: i64) -> Option<Links> {
    let me = machine_id(&v["environmentId"])?;
    let rows = v["links"].as_array()?;
    // The answer has no field for a list that was cut. `notListed` is not one: it is a sentence for agents, and always there.
    let (mut all, mut whole) = (vec![], true);
    for r in rows {
        let Some(id) = machine_id(&r["environmentId"]) else {
            whole = false;
            continue;
        };
        if id != me && !all.iter().any(|f: &Far| f.id == id) {
            let ended = r["expiresAt"].as_str().and_then(util::seconds_of).is_some_and(|s| s <= now);
            all.push(Far { id, name: machine_name(&r["label"]), expired: ended || r["status"] == "expired" });
        }
    }
    Some(Links { me, all, whole })
}
/// Puts what a machine said under its name. `key`: what goes in front of its projects, empty for the one at home, whose cards keep the ids
/// they always had. The others get one that no conversation of home can have: ids repeat between machines.
fn of_machine(key: &str, mut cards: Vec<Card>) -> Vec<Card> {
    if key.is_empty() {
        return cards;
    }
    for c in &mut cards {
        c.id = id_at(key, std::mem::take(&mut c.id));
        if let Some(a) = c.agent.as_mut() {
            a.id = c.id.clone();
        }
        c.t3_project = Some(project_key(key, c.t3_project.as_deref().unwrap_or("")));
    }
    cards
}
/// The group a conversation had, and whether the last reading had groups but none for it.
type Group = (String, bool);
/// T3 Code leaves `group` out of a conversation that has none, and out of all of them while its thread groups are turned off. When no
/// conversation of a reading has it, nobody can tell which of the two it is. Then each one keeps the group it had: otherwise it would go to the
/// space of its project, or to the main one, where others look. The groups can also be turned off between two pages of one reading, so a
/// conversation loses its group only when two readings in a row say so.
fn known_groups(rows: &[Value], cards: &mut [Card], groups: &mut HashMap<String, Group>) {
    let says = rows.iter().any(|r| r.get("group").is_some());
    for c in cards {
        if let Some(g) = &c.t3_group {
            groups.insert(c.id.clone(), (g.clone(), false));
        } else if let Some((g, missed)) = groups.get_mut(&c.id) {
            if says && *missed {
                groups.remove(&c.id);
            } else {
                *missed = says;
                c.t3_group = Some(g.clone());
            }
        }
    }
}
fn id_at(key: &str, id: String) -> String {
    if key.is_empty() {
        id
    } else {
        format!("t3-m.{}", &util::sha(&project_key(key, &id))[..32])
    }
}
fn by_key(key: &str, projects: &HashMap<String, String>) -> BTreeMap<String, String> {
    projects.iter().map(|(id, name)| (project_key(key, id), clip(name, 80))).collect()
}
/// A task that ends with whoever started it.
struct Task(tokio::task::JoinHandle<()>);
impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}
impl Inner {
    /// Is this a project of a machine that is here?
    fn knows(&self, project: &str) -> Res<()> {
        if !self.projects.contains_key(project) && !self.machines.values().any(|m| m.projects.contains_key(project)) {
            return fail(404, "not_found", "T3 Code has no project with this id.");
        }
        Ok(())
    }
    /// What goes in front of the projects of a machine: see `project_key`.
    fn key<'a>(&self, machine: &'a str) -> &'a str {
        if Some(machine) == self.home.as_deref() {
            ""
        } else {
            machine
        }
    }
    fn forget_machines(&mut self) {
        self.projects.clear();
        self.machines.clear();
        self.groups.clear();
        self.hidden = Hidden::default();
        (self.me, self.unsure, self.cards, self.left_out, self.listed) = (None, false, None, 0, false);
    }
}
async fn revoke(o: &Origin, owner: Owner, path: &str, token: &str) -> bool {
    let f = util::form(&[("token", token), ("token_type_hint", "access_token")]);
    let a = Line::new(o, owner).call(Method::POST, path, &[("content-type", "application/x-www-form-urlencoded")], f, Duration::from_secs(5)).await;
    a.is_ok_and(|a| a.status == 200)
}

impl T3 {
    pub fn new(config: Config, spaces: Arc<Spaces>, access: Arc<Access>) -> Res<Self> {
        let saved = config.token.as_ref().and_then(|p| read_saved(p));
        let origin = saved.as_ref().and_then(|s| Origin::parse(&s.origin));
        let mut rule = access.leave_out()?;
        // An earlier version, which does not know what to leave out, may have used this folder in between.
        if rule.any() {
            let all = spaces.place(&rule, false).or_else(|e| only_log(e).map(|()| false))?;
            if !all {
                // Then the first reading does it.
                rule = LeaveOut::default();
            }
        }
        let ready = match saved {
            // Nothing is known until the first answer, so nobody moves yet.
            Some(_) => spaces.each(|s| s.store.mirror_away(Source::T3)),
            None => spaces.each(|s| s.store.purge(Source::T3)).and_then(|()| access.keep_seen(&BTreeMap::new())),
        };
        ready.or_else(only_log)?;
        // An earlier version, which puts everything in the main space, may have used this folder in between. What it left waits for
        // the first answer from T3 Code, which says where it goes.
        if spaces.list()?.len() > 1 {
            spaces.main().store.forget_strays()?;
            spaces.each(|s| s.store.forget_strays()).or_else(only_log)?;
        }
        let (home, me) = (access.home()?, saved.as_ref().map_or(Ok(None), |s| access.connected(&s.token))?);
        // What the other machines said the last time. Whoever does not answer now stays as it was, and one that was unlinked goes with the list.
        let (machines, groups, seen) = (Mutex::new(BTreeMap::new()), Mutex::new(HashMap::new()), access.seen()?);
        spaces
            .each(|s| {
                for c in s.store.mirrored()? {
                    if let Some(g) = &c.t3_group {
                        lock(&groups).insert(c.id.clone(), (g.clone(), false));
                    }
                    let key = c.t3_project.as_deref().map_or("", machine_in);
                    let id = if key.is_empty() { home.as_deref() } else { Some(key) };
                    // Without knowing who is connected, what is at home is taken for it.
                    // A name that is an address is of the connected one: see `who`.
                    if let Some(id) = id.filter(|id| !id.starts_with('@') && me.as_deref().map_or(!key.is_empty(), |me| me != *id)) {
                        let mut all = lock(&machines);
                        let m = all.entry(id.to_string()).or_insert_with(|| Machine { seen: seen.get(id).cloned(), ..Machine::new(c.machine.clone().unwrap_or_default()) });
                        if let Some(since) = &c.lost_since {
                            (m.seen, m.lost) = (Some(since.clone()), true);
                        }
                        m.cards.push(c);
                    }
                }
                Ok(())
            })
            .or_else(only_log)?;
        let (machines, groups) = (machines.into_inner().unwrap_or_default(), groups.into_inner().unwrap_or_default());
        let status = Status { state: if saved.is_some() { Link::Connecting } else { Link::NotFound }, origin: origin.as_ref().map(Origin::to_string), since: Some(util::now()), threads: 0, message: None, code: None };
        let inner = Inner {
            status,
            counts: HashMap::new(),
            projects: BTreeMap::new(),
            me,
            unsure: false,
            home,
            cards: None,
            hidden: Hidden::default(),
            rule,
            machines,
            groups,
            tell_again: None,
            left_out: 0,
            listed: false,
            origin,
            saved,
            turn: 0,
            pending: HashMap::new(),
        };
        Ok(Self { config, spaces, access, inner: Mutex::new(inner), wake: Notify::new(), turned: Notify::new() })
    }
    /// What a space may know: the number of conversations is its own. `None` counts them all.
    pub fn status(&self, space: Option<&str>) -> Status {
        let i = lock(&self.inner);
        Status { threads: space.map_or(i.status.threads, |s| i.counts.get(s).copied().unwrap_or(0)), ..i.status.clone() }
    }
    fn state(&self) -> Link {
        lock(&self.inner).status.state
    }
    /// Changes the state and announces it, in each space where it is news.
    fn set(&self, i: &mut Inner, state: Link, counts: HashMap<String, usize>, notice: Option<Notice>) {
        let since = if i.status.state == state { i.status.since.clone() } else { Some(util::now()) };
        let new = Status { state, origin: i.origin.as_ref().map(Origin::to_string), since, threads: counts.values().sum(), message: notice.map(Notice::sentence), code: notice };
        let same = Status { threads: new.threads, ..i.status.clone() } == new;
        let _ = self.spaces.each(|s| {
            let (old, now) = (i.counts.get(&s.id).copied().unwrap_or(0), counts.get(&s.id).copied().unwrap_or(0));
            if same && old == now {
                return Ok(());
            }
            s.store.announce("t3", json!({ "t3": Status { threads: now, ..new.clone() } }))
        });
        (i.status, i.counts) = (new, counts);
    }
    /// The projects of each machine and the space of each project, and the machines, the connected one first. `id` is only a handle: ids of
    /// T3 Code repeat between machines.
    pub fn projects(&self) -> Res<Value> {
        let (to, rule) = (self.access.projects()?, self.access.leave_out()?);
        let i = lock(&self.inner);
        let short = |id: &str| util::sha(id)[..12].to_string();
        let list = |machine: &str, l: &BTreeMap<String, String>| {
            let mut all: Vec<_> = l.iter().collect();
            all.sort_by_key(|(id, name)| (name.to_lowercase(), (*id).clone()));
            let place = |id: &str| to.get(id).map_or(MAIN, |s| space_in(s));
            all.into_iter().map(|(id, name)| json!({ "id": id, "name": name, "space": place(id), "machine": machine, "left": rule.project(id) })).collect::<Vec<_>>()
        };
        let mut projects = list("", &i.projects);
        // Without T3 Code there is no news of any of them.
        let gone = i.status.state == Link::Lost;
        let mut machines = vec![json!({ "id": "", "name": null, "state": if gone { "lost" } else { "connected" }, "since": gone.then_some(&i.status.since) })];
        let mut far: Vec<_> = i.machines.iter().collect();
        far.sort_by_key(|(id, m)| (m.name.to_lowercase(), (*id).clone()));
        for (id, m) in far {
            projects.append(&mut list(&short(id), &m.projects));
            let state = if m.expired {
                "expired"
            } else if m.lost || gone {
                "lost"
            } else if m.heard {
                "connected"
            } else {
                "connecting"
            };
            machines.push(json!({ "id": short(id), "name": m.name, "state": state, "since": (m.lost || gone).then_some(&m.seen) }));
        }
        let hidden = i.hidden.out.len() + i.machines.values().map(|m| m.hidden.out.len()).sum::<usize>();
        let leave = json!({ "titles": rule.titles, "onlyLive": rule.only_live, "conversations": hidden });
        Ok(json!({ "projects": projects, "machines": machines, "leftOut": i.left_out, "leaveOut": leave }))
    }
    /// Changes what stays off the board. It holds at once for what is there, and what comes back in comes with the next reading.
    pub fn leave_out(&self, change: &Change) -> Res<()> {
        if self.config.token.is_none() {
            // Nothing of the example is kept, so it would not hold when the person connects.
            return fail(409, "example_only", "This is the example board. Run `boardlings` to choose what stays off yours.");
        }
        let mut i = lock(&self.inner);
        self.access.change_leave_out(change)?;
        self.catch_up(&mut i)
    }
    /// Keeps a project off the board.
    pub fn leave_project(&self, project: &str) -> Res<()> {
        let mut i = lock(&self.inner);
        i.knows(project)?;
        self.access.change_leave_out(&Change { projects: vec![project.into()], ..Default::default() })?;
        self.catch_up(&mut i)
    }
    /// Catches up with `boardlings t3 leave-out`, also while T3 Code does not answer.
    pub fn follow_rule(&self) -> Res<()> {
        let rule = self.access.leave_out()?;
        let mut i = lock(&self.inner);
        if rule.same(&i.rule) && i.tell_again.is_none_or(|t| t > Instant::now()) {
            return Ok(());
        }
        self.catch_up(&mut i)
    }
    fn catch_up(&self, i: &mut Inner) -> Res<()> {
        self.heed(i)?;
        self.wake.notify_one();
        self.recount(i)
    }
    /// Takes what the person leaves out from what was read. When the rule changed, the boards follow it too. Nothing goes to a board before this.
    fn heed(&self, i: &mut Inner) -> Res<()> {
        let rule = self.access.leave_out()?;
        sift(i.cards.as_mut().unwrap_or(&mut vec![]), &mut i.hidden, &rule);
        i.machines.values_mut().for_each(|m| sift(&mut m.cards, &mut m.hidden, &rule));
        if i.unsure {
            i.cards.iter_mut().for_each(|l| l.retain(|c| rule.sure(c)));
        }
        // The command that changed the rule moves the cards too. A page that reads the board between its two steps misses the ones that were
        // nowhere at that moment, so the pages are told once more when it should be over.
        let changed = !rule.same(&i.rule);
        if changed || i.tell_again.is_some_and(|t| t <= Instant::now()) {
            self.spaces.place(&rule, true)?;
            i.tell_again = changed.then(|| Instant::now() + SETTLED);
        }
        i.rule = rule;
        Ok(())
    }
    fn stored(&self) -> Res<HashMap<String, usize>> {
        self.spaces.all()?.0.iter().map(|s| Ok((s.id.clone(), s.store.count(Some(Source::T3))? as usize))).collect()
    }
    /// Tells the pages how many conversations each space has now.
    fn recount(&self, i: &mut Inner) -> Res<()> {
        if i.counts.is_empty() {
            return Ok(());
        }
        let counts = self.stored()?;
        let (state, notice) = (i.status.state, i.status.code);
        self.set(i, state, counts, notice);
        Ok(())
    }
    /// Sends a project to a space, with the conversations it already has.
    pub fn send_project(&self, project: &str, space: &str) -> Res<()> {
        // The reader puts cards on the boards with this lock held, so it never works with half of the change.
        let mut i = lock(&self.inner);
        i.knows(project)?;
        let to = self.spaces.get(space)?;
        let left = self.access.leave_out()?.project(project);
        if !left && self.access.projects()?.get(project).map_or(MAIN, String::as_str) == space {
            return Ok(());
        }
        let (open, bad) = self.spaces.all()?;
        if !bad.is_empty() {
            return fail(503, "storage", "A space did not open, so nothing was changed.");
        }
        self.access.send_project(project, space)?;
        // Those that a title or a group sends somewhere else stay there.
        let (rule, mut cards) = (self.access.leave_out()?, vec![]);
        for s in open.iter().filter(|s| s.id != space) {
            cards.append(&mut s.store.take_out(|c| c.t3_project.as_deref() == Some(project) && rule.space_of(c) == Some(space), false)?);
        }
        to.store.adopt(&cards)?;
        if left {
            // Back on the board, with the next reading.
            return self.catch_up(&mut i);
        }
        self.recount(&mut i)
    }
    /// Puts what every machine said on the boards. Nothing while the first answer of the connected one is on its way: the cards there are would go.
    fn show(&self, i: &mut Inner) {
        if i.cards.is_none() {
            return;
        }
        let done = self.heed(i).and_then(|()| {
            let mut cards = i.cards.clone().unwrap_or_default();
            let now = util::now_s();
            cards.extend(i.machines.values().flat_map(|m| m.shown(now)));
            let hidden = i.machines.values().map(|m| &m.hidden).chain([&i.hidden]).flat_map(|h| h.subagents.iter().chain(&h.out)).cloned().collect();
            let counts = self.deal(&i.rule, cards, hidden)?;
            // `boardlings t3 leave-out` does not wait for this lock, so the rule may have changed meanwhile.
            if self.access.leave_out()?.same(&i.rule) {
                return Ok(counts);
            }
            self.heed(i)?;
            self.stored()
        });
        let counts = done.unwrap_or_else(|e| {
            crate::err!("could not store the T3 Code conversations: {}", e.1);
            i.counts.clone()
        });
        self.set(i, Link::Connected, counts, None);
    }
    /// Puts each conversation in the space that the rule says, and only there. Those in `hidden` leave every space, if they ever were in one.
    /// Returns how many each space has.
    fn deal(&self, rule: &LeaveOut, cards: Vec<Card>, mut hidden: HashSet<String>) -> Res<HashMap<String, usize>> {
        let (open, bad) = self.spaces.all()?;
        let mut hands: HashMap<&str, Vec<Card>> = HashMap::new();
        for c in cards {
            let Some(space) = rule.space_of(&c) else {
                hidden.insert(c.id);
                continue;
            };
            // The conversations of a space that did not open wait for it: no other space gets them.
            if !bad.iter().any(|b| b == space) {
                hands.entry(space).or_default().push(c);
            }
        }
        let (mut counts, mut done) = (HashMap::new(), Ok(()));
        // Out of the old space first: for a moment a conversation may be nowhere, but never in two places.
        if open.len() > 1 || !hidden.is_empty() {
            for s in &open {
                let mut away: HashSet<String> = hands.iter().filter(|(id, _)| **id != s.id).flat_map(|(_, l)| l.iter().map(|c| c.id.clone())).collect();
                away.extend(hidden.iter().cloned());
                if !away.is_empty() {
                    s.store.let_go(&away)?;
                }
            }
        }
        for s in &open {
            let l = hands.remove(s.id.as_str()).unwrap_or_default();
            counts.insert(s.id.clone(), l.len());
            done = done.and(s.store.mirror(Source::T3, l));
        }
        done.map(|()| counts)
    }
    fn drop_token(&self, i: &mut Inner) -> Option<Saved> {
        i.turn += 1;
        self.turned.notify_waiters();
        i.forget_machines();
        self.keep_seen(i);
        if let Some(Err(_)) = self.config.token.as_ref().map(|p| paths::remove(p)) {
            crate::err!("could not delete the T3 Code token file in the data folder; delete it by hand");
        }
        i.saved.take()
    }

    /// Writes down when each machine last answered, for the next start.
    fn keep_seen(&self, i: &Inner) {
        let seen: BTreeMap<&str, &str> = i.machines.iter().filter_map(|(id, m)| Some((id.as_str(), m.seen.as_deref()?))).collect();
        if let Err(e) = self.access.keep_seen(&seen) {
            crate::err!("could not store when each machine last answered: {}", e.2);
        }
    }
    fn purge(&self) -> Res<()> {
        self.spaces.each(|s| s.store.purge(Source::T3))
    }

    /// Looks for T3 Code, at the address `asked` or where it usually is. `replace`: the person knows that this ends the connection there is.
    pub async fn find(&self, asked: Option<&str>, replace: bool) -> Res<Status> {
        if self.config.token.is_none() {
            return fail(409, "example_only", "This is the example board. Run `boardlings` to connect T3 Code.");
        }
        let asked = match asked.map(str::trim).filter(|s| !s.is_empty()).map(Origin::read) {
            Some(Ok(o)) => Some(o),
            Some(Err(Bad::Plain)) => return fail(422, "plain_http", "Use the https address of T3 Code. http is only for this computer: from another one, what Boardlings sends would travel unprotected."),
            Some(Err(Bad::Other)) => return fail(422, "bad_origin", "Use the address T3 Code shows under Settings, Sharing & access. It starts with https://, or with http://localhost on this computer."),
            None => None,
        };
        let now = lock(&self.inner).saved.as_ref().map(|s| Origin::parse(&s.origin));
        let Some(now) = now else {
            self.look(asked, true).await;
            return Ok(self.status(None));
        };
        if let Some(new) = asked.filter(|o| now.as_ref() != Some(o)) {
            if !replace {
                return fail(409, "connected", "Disconnect the current T3 Code first.");
            }
            // Asked without the token, which belongs to the old address. A wrong address costs nothing: the connection there is stays.
            if let Err(why) = discover(&new, self.config.owner).await {
                let said = distrust(why).map_or("No T3 Code answered at this address.", Notice::sentence);
                return if why == Silence::Untrusted { fail(503, "untrusted", said) } else { fail(503, "no_answer", said) };
            }
            // The old access ends before anything begins at the new address. If it could not be revoked, the notice says so.
            self.disconnect().await?;
            self.look(Some(new), false).await;
        } else if self.state() == Link::Lost {
            // The person says T3 Code is back: do not sit out the rest of the wait.
            self.wake.notify_one();
        }
        Ok(self.status(None))
    }
    async fn look(&self, asked: Option<Origin>, thorough: bool) -> Option<Doors> {
        loop {
            if let Some(found) = self.look_once(asked.as_ref(), thorough).await {
                return found;
            }
        }
    }
    /// `None`: the address changed on the way, so what was found is about the old one.
    async fn look_once(&self, asked: Option<&Origin>, thorough: bool) -> Option<Option<Doors>> {
        let known = lock(&self.inner).origin.clone();
        let mut found = match asked.or(known.as_ref()) {
            Some(o) => discover(o, self.config.owner).await,
            None => Err(Silence::Down),
        };
        // Whoever chose an address elsewhere is not sent to another T3 Code without a word. The next look starts over.
        let chosen = known.as_ref().is_some_and(|o| !o.local());
        if found.is_err() && asked.is_none() && !chosen {
            found = match self.search(thorough).await {
                // What was known is not trusted now: that is the news, even when nobody else answers.
                Err(s) => Err(found.err().map_or(s, |known| known.max(s))),
                f => f,
            };
        }
        let why = found.as_ref().err().and_then(|s| distrust(*s));
        let doors = found.ok();
        let mut i = lock(&self.inner);
        if i.saved.is_none() {
            // The person gave another address meanwhile, and that is the one that counts.
            if asked.is_none() && i.origin != known {
                return None;
            }
            let waiting = i.status.state == Link::Connecting && !i.pending.is_empty();
            // What the person still has to revoke stays on the screen until they look again or connect.
            let left = i.status.code.filter(|n| !thorough && n.left_access());
            match &doors {
                Some(d) => {
                    i.origin = Some(d.origin.clone());
                    // A sign-in that waits at another address is of no use any more.
                    i.pending.retain(|_, p| p.doors.origin == d.origin);
                    let waiting = waiting && !i.pending.is_empty();
                    // The reason a sign-in failed stays on the screen until something else happens.
                    let (state, notice) = if waiting { (Link::Connecting, None) } else { (Link::Found, left.or_else(|| i.status.code.filter(|_| i.status.state == Link::Found && !thorough))) };
                    self.set(&mut i, state, HashMap::new(), notice);
                }
                None => {
                    i.origin = None;
                    i.pending.clear();
                    // The state says the rest.
                    self.set(&mut i, Link::NotFound, HashMap::new(), left.or(why));
                }
            }
        }
        Some(doors)
    }
    /// Looks for a T3 Code nobody pointed at. Any program can take the usual port, so the word of the `t3` program comes first.
    /// Starting that program is slow: the regular looks only do it once somebody answers at the usual port.
    async fn search(&self, thorough: bool) -> Result<Doors, Silence> {
        let mut usual = Err(Silence::Down);
        for o in &self.config.candidates {
            match discover(o, self.config.owner).await {
                Ok(d) => {
                    usual = Ok(d);
                    break;
                }
                Err(s) => usual = Err(usual.err().map_or(s, |worst| worst.max(s))),
            }
        }
        if let Some(cli) = self.config.cli.as_ref().filter(|_| thorough || usual.is_ok()) {
            match ask_cli(cli).await {
                Some(o) if usual.as_ref().is_ok_and(|d| d.origin == o) => {}
                Some(o) => usual = discover(&o, self.config.owner).await.or(usual),
                None => {}
            }
        }
        usual
    }
    /// Prepares a sign-in and returns the T3 Code page where the person approves it.
    pub async fn connect(&self) -> Res<String> {
        if self.config.token.is_none() {
            return fail(409, "example_only", "This is the example board. Run `boardlings` to connect T3 Code.");
        }
        if lock(&self.inner).saved.is_some() {
            return fail(409, "connected", "T3 Code is already connected.");
        }
        let Some(doors) = self.look(None, true).await else { return fail(503, "not_found", "T3 Code was not found on this computer. Open it and look again.") };
        let back = self.redirect();
        let body = json!({ "client_name": "Boardlings", "redirect_uris": [back], "token_endpoint_auth_method": "none", "grant_types": ["authorization_code"], "response_types": ["code"], "scope": SCOPE });
        let a = Line::new(&doors.origin, self.config.owner).call(Method::POST, &doors.register, &[("content-type", "application/json")], body.to_string(), ANSWER).await;
        let client = a.ok().filter(|a| a.status == 201 || a.status == 200).and_then(|a| a.json()).and_then(|v| v["client_id"].as_str().map(String::from));
        let Some(client) = client else { return fail(503, "t3_refused", "T3 Code did not accept the connection request. Try again.") };
        let (state, verifier) = (util::random(32), util::random(48));
        let url = format!(
            "{}{}?{}",
            doors.origin,
            doors.authorize,
            util::form(&[
                ("response_type", "code"),
                ("client_id", &client),
                ("redirect_uri", &back),
                ("code_challenge", &util::sha_b64(&verifier)),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("scope", SCOPE),
                ("resource", &format!("{}{}", doors.origin, doors.mcp)),
            ])
        );
        let mut i = lock(&self.inner);
        if i.saved.is_some() {
            return fail(409, "connected", "T3 Code is already connected.");
        }
        i.pending.retain(|_, p| p.until > Instant::now());
        if i.pending.len() >= PENDING {
            return fail(429, "too_many", "Too many sign-ins are waiting. Finish one or wait ten minutes.");
        }
        i.pending.insert(state, Pending { doors, client, verifier, until: Instant::now() + APPROVAL });
        self.set(&mut i, Link::Connecting, HashMap::new(), None);
        Ok(url)
    }
    /// Where the approval sends the browser. It comes from how the board was started, never from a header of a request.
    fn redirect(&self) -> String {
        match &self.config.public {
            Some(host) => format!("https://{host}/t3/callback"),
            None => format!("http://127.0.0.1:{}/t3/callback", self.config.port),
        }
    }
    /// Is this the return of a sign-in that started here? Does not use it up.
    pub fn expects(&self, state: &str) -> bool {
        lock(&self.inner).pending.get(state).is_some_and(|p| p.until > Instant::now())
    }
    /// Finishes a sign-in. What it answers is ours, never text that came in the address.
    pub async fn callback(&self, q: &HashMap<String, String>) -> Result<(), Notice> {
        let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
        // Taken out first: a state works once, whatever happens next.
        let p = lock(&self.inner).pending.remove(get("state")).filter(|p| p.until > Instant::now());
        let Some(p) = p else { return Err(Notice::OldLink) };
        let refuse = |n: Notice| {
            let mut i = lock(&self.inner);
            if i.saved.is_none() {
                self.set(&mut i, Link::Found, HashMap::new(), Some(n));
            }
            Err(n)
        };
        if q.contains_key("iss") && get("iss") != p.doors.issuer {
            return refuse(Notice::OtherIssuer);
        }
        if get("error") == "access_denied" {
            return refuse(Notice::Denied);
        }
        if get("code").is_empty() {
            return refuse(Notice::Unfinished);
        }
        let f = util::form(&[
            ("grant_type", "authorization_code"),
            ("code", get("code")),
            ("redirect_uri", &self.redirect()),
            ("client_id", &p.client),
            ("code_verifier", &p.verifier),
            ("resource", &format!("{}{}", p.doors.origin, p.doors.mcp)),
        ]);
        // The code and the verifier are as good as the token, so whoever gets them is checked too.
        let a = Line::new(&p.doors.origin, self.config.owner).call(Method::POST, &p.doors.token, &[("content-type", "application/x-www-form-urlencoded")], f, ANSWER).await;
        if let Some(n) = a.as_ref().err().and_then(|s| distrust(*s)) {
            return refuse(n);
        }
        let Some(v) = a.ok().filter(|a| a.status == 200).and_then(|a| a.json()) else { return refuse(Notice::Unfinished) };
        let token = v["access_token"].as_str().unwrap_or("");
        if token.is_empty() || token.len() > 8192 || !token.bytes().all(|b| b.is_ascii_graphic()) || !v["token_type"].as_str().unwrap_or("").eq_ignore_ascii_case("bearer") {
            return refuse(Notice::Unfinished);
        }
        let give_back = |given: Notice, left: Notice| {
            let (doors, token, owner) = (p.doors.clone(), token.to_string(), self.config.owner);
            async move {
                if revoke(&doors.origin, owner, &doors.revoke, &token).await {
                    given
                } else {
                    left
                }
            }
        };
        let scopes: HashSet<&str> = v["scope"].as_str().unwrap_or("").split_whitespace().collect();
        if scopes != HashSet::from([SCOPE]) {
            let n = give_back(Notice::NotReadOnly, Notice::NotReadOnlyLeft).await;
            return refuse(n);
        }
        let expires = util::now_s() + v["expires_in"].as_f64().filter(|s| *s > 0.0).map_or(30 * 86400, |s| s.min(366.0 * 86400.0) as i64);
        let saved = Saved { origin: p.doors.origin.to_string(), mcp: p.doors.mcp.clone(), revoke: p.doors.revoke.clone(), token: token.into(), expires };
        let kept = {
            let mut i = lock(&self.inner);
            let free = i.saved.is_none();
            let wrote = free && self.config.token.as_ref().is_some_and(|f| serde_json::to_string(&saved).is_ok_and(|s| paths::write_private(f, &s).is_ok()));
            if wrote {
                i.turn += 1;
                self.turned.notify_waiters();
                i.origin = Some(p.doors.origin.clone());
                i.saved = Some(saved);
                i.pending.clear();
                self.set(&mut i, Link::Connecting, HashMap::new(), None);
            }
            wrote
        };
        if !kept {
            let n = give_back(Notice::NotKept, Notice::NotKeptLeft).await;
            return refuse(n);
        }
        // Real work replaces the example.
        if self.spaces.each(|s| s.demo.set(false)).is_err() {
            crate::err!("could not turn the example off");
        }
        self.wake.notify_one();
        Ok(())
    }
    /// Forgets everything here first, then asks T3 Code to forget too. `false`: it has to be revoked there.
    pub async fn disconnect(&self) -> Res<bool> {
        let (saved, purged) = {
            let mut i = lock(&self.inner);
            i.pending.clear();
            let s = self.drop_token(&mut i);
            // A database in trouble must not stop the token from being revoked: this is the last copy of it.
            (s, self.purge())
        };
        // The token only ever goes back to where it came from.
        let origin = saved.as_ref().and_then(|s| Origin::parse(&s.origin));
        let revoked = match (&saved, &origin) {
            (Some(s), Some(o)) => revoke(o, self.config.owner, &s.revoke, &s.token).await,
            // There was nothing to revoke.
            _ => saved.is_none(),
        };
        let mut i = lock(&self.inner);
        if i.saved.is_none() {
            let state = if i.origin.is_some() { Link::Found } else { Link::NotFound };
            self.set(&mut i, state, HashMap::new(), (!revoked).then_some(Notice::RevokeThere));
        }
        drop(i);
        purged.map(|()| revoked)
    }

    /// Keeps the board in step with T3 Code for as long as the program runs.
    pub async fn run(self: Arc<Self>) {
        let _others = Task(tokio::spawn(self.clone().run_machines()));
        let (mut reader, mut fails, mut first, mut last) = (None::<Reader>, 0u32, true, 0u64);
        loop {
            let (saved, origin, turn) = {
                let mut i = lock(&self.inner);
                // `boardlings disconnect` in a terminal deletes the file under a running board.
                if i.saved.is_some() && !self.config.token.as_ref().is_some_and(|p| p.exists()) {
                    self.drop_token(&mut i);
                    // It may have emptied the spaces already, and then nothing here would tell the open pages.
                    let _ = self.purge();
                    let _ = self.spaces.each(|s| s.store.take_out(|_| true, true).map(drop));
                    self.set(&mut i, Link::Found, HashMap::new(), None);
                }
                let origin = i.saved.as_ref().and_then(|s| Origin::parse(&s.origin));
                (i.saved.clone(), origin, i.turn)
            };
            if turn != last {
                (reader, fails, last) = (None, 0, turn);
            }
            let (Some(s), Some(o)) = (saved, origin) else {
                let look = self.config.token.is_some() && {
                    let mut i = lock(&self.inner);
                    let had = !i.pending.is_empty();
                    i.pending.retain(|_, p| p.until > Instant::now());
                    if had && i.pending.is_empty() {
                        self.set(&mut i, Link::Found, HashMap::new(), Some(Notice::TooSlow));
                    }
                    // On another computer, one look is enough: it is asked again when the person connects.
                    let far = i.status.state == Link::Found && i.origin.as_ref().is_some_and(|o| !o.local());
                    !matches!(i.status.state, Link::Connecting | Link::Expired) && !far
                };
                if look {
                    self.look(None, first).await;
                }
                first = false;
                self.nap(self.config.look_again).await;
                continue;
            };
            // Whatever is looked for after this connection is not the first look any more.
            first = false;
            let mut began = Instant::now();
            let reader = reader.get_or_insert_with(|| Reader::new(&o, self.config.owner, None));
            let got = if util::now_s() >= s.expires {
                Err(Trouble::Expired)
            } else {
                let read = async {
                    self.who(reader, &s, &o, turn).await?;
                    // The list of machines is asked for once, and may be slow. It says nothing of how long a reading takes.
                    (began, reader.line.opening) = (Instant::now(), Duration::ZERO);
                    reader.read(&s).await
                };
                match self.during(turn, read).await {
                    Some(got) => got,
                    None => continue,
                }
            };
            let took = began.elapsed().saturating_sub(std::mem::take(&mut reader.line.opening));
            // This is about to delete the only copy of a token that may still be good: a 401 proves nothing. Give it back first.
            let left = got == Err(Trouble::Refused) && !revoke(&o, self.config.owner, &s.revoke, &s.token).await;
            if let Some(rest) = self.take(got, turn, took, &reader.projects, &mut fails, left) {
                self.nap(rest).await;
            }
        }
    }
    /// Finds out at which machine T3 Code is connected. Without that, the rules and the cards of two machines could be mistaken for each other.
    async fn who(&self, reader: &mut Reader, s: &Saved, o: &Origin, turn: u64) -> Result<(), Trouble> {
        if lock(&self.inner).me.is_some() {
            return Ok(());
        }
        let got = reader.links(s).await;
        let mut i = lock(&self.inner);
        if i.turn != turn {
            return Ok(());
        }
        let me = match got {
            Ok(Some(l)) => return self.learn(&mut i, l),
            // It does not know other machines, so it does not say its own name either.
            Ok(None) if o.local() => String::new(),
            Ok(None) => format!("@{o}"),
            Err(t @ (Trouble::Refused | Trouble::Untrusted | Trouble::Stranger | Trouble::Unproven)) => return Err(t),
            // Nobody else has rules yet, so there is nothing to mistake. It says who it is when it can.
            Err(_) if o.local() && i.home.is_none() => String::new(),
            // The other machines do not hold up this one. What could go to a space of somebody else waits: see `LeaveOut::sure`.
            Err(_) => {
                (i.me, i.unsure) = (Some(format!("@{o}")), true);
                return Ok(());
            }
        };
        if !me.is_empty() {
            self.access.inherit(&me).map_err(|_| Trouble::Strange)?;
        }
        i.me = Some(me);
        Ok(())
    }
    /// Takes in the list of machines. The caller looks at `turn`.
    fn learn(&self, i: &mut Inner, l: Links) -> Result<(), Trouble> {
        // A connection does not change machines. Whatever answered this is not what we connected to.
        if i.me.as_ref().is_some_and(|me| !me.is_empty() && !me.starts_with('@') && *me != l.me) {
            return Err(Trouble::Strange);
        }
        if i.me.as_ref() != Some(&l.me) {
            self.name(i, &l.me).map_err(|e| {
                crate::err!("could not store the machine of T3 Code: {}", e.1);
                Trouble::Strange
            })?;
        }
        let mut news = false;
        let listed = |id: &String| l.all.iter().any(|f| f.id == *id);
        let had = i.machines.len();
        i.machines.retain(|id, _| *id != l.me && (!l.whole || listed(id)));
        news |= i.machines.len() != had;
        i.left_out = 0;
        for f in l.all {
            let full = i.machines.len() >= MACHINES;
            match i.machines.get_mut(&f.id) {
                Some(m) => {
                    news |= m.name != f.name;
                    (m.name, m.expired) = (f.name, f.expired);
                }
                None if full => i.left_out += 1,
                None => {
                    if i.home.is_none() {
                        self.access.inherit(&f.id).map_err(|_| Trouble::Strange)?;
                    }
                    i.machines.insert(f.id, Machine { expired: f.expired, ..Machine::new(f.name) });
                }
            }
        }
        i.listed = true;
        if news && i.status.state == Link::Connected {
            self.show(i);
        }
        Ok(())
    }
    /// The machine T3 Code is connected at said its name.
    fn name(&self, i: &mut Inner, me: &str) -> Res<()> {
        let Some(s) = i.saved.clone() else { return Ok(()) };
        if let Some(address) = i.me.as_deref().filter(|m| m.starts_with('@')) {
            // The rules of the machine at home have no name in front.
            self.access.rename_machine(address, if i.home.as_deref() == Some(me) { "" } else { me })?;
        }
        if Origin::parse(&s.origin).is_some_and(|o| o.local()) {
            self.access.move_home(me)?;
        } else if i.home.is_none() {
            self.access.inherit(me)?;
        }
        i.home = self.access.home()?;
        self.access.set_connected(&s.token, me)?;
        if i.me.is_some() {
            // What was read under the other name waits for the next answer.
            i.cards = None;
        }
        (i.me, i.unsure) = (Some(me.into()), false);
        Ok(())
    }
    /// Keeps the list of the other machines, and a task for each one.
    async fn run_machines(self: Arc<Self>) {
        let (mut tasks, mut reader, mut last) = (HashMap::<String, Task>::new(), None::<Reader>, 0u64);
        let moment = self.config.machines.min(Duration::from_secs(1));
        loop {
            let (saved, turn, ready, listed) = {
                let i = lock(&self.inner);
                (i.saved.clone(), i.turn, i.me.is_some() && i.status.state == Link::Connected, i.listed)
            };
            if turn != last {
                tasks.clear();
                (reader, last) = (None, turn);
            }
            let Some((s, o)) = saved.and_then(|s| Origin::parse(&s.origin).map(|o| (s, o))).filter(|_| ready) else {
                tokio::time::sleep(moment).await;
                continue;
            };
            self.follow_all(&mut tasks, turn);
            if listed {
                self.during(turn, tokio::time::sleep(self.config.machines)).await;
            }
            let reader = reader.get_or_insert_with(|| Reader::new(&o, self.config.owner, None));
            let Some(got) = self.during(turn, reader.links(&s)).await else { continue };
            let old = matches!(got, Ok(None));
            {
                let mut i = lock(&self.inner);
                if i.turn != turn || i.saved.is_none() {
                    continue;
                }
                match got {
                    Ok(Some(l)) => drop(self.learn(&mut i, l)),
                    // This T3 Code does not have other machines, or not any more.
                    Ok(None) => {
                        i.listed = true;
                        if i.unsure {
                            // That is an answer too. The next reading asks again who this is.
                            (i.me, i.unsure) = (None, false);
                        }
                        if !i.machines.is_empty() {
                            i.machines.clear();
                            self.show(&mut i);
                        }
                    }
                    // Not knowing is not the same as nobody being there. The main reading says what is wrong, if it is the connection.
                    Err(_) => i.listed = true,
                }
            }
            self.follow_all(&mut tasks, turn);
            if old {
                // It takes an update of T3 Code for this to change.
                self.during(turn, tokio::time::sleep(self.config.machines * 4)).await;
            }
        }
    }
    fn follow_all(self: &Arc<Self>, tasks: &mut HashMap<String, Task>, turn: u64) {
        let i = lock(&self.inner);
        tasks.retain(|id, _| i.machines.contains_key(id));
        for id in i.machines.keys() {
            tasks.entry(id.clone()).or_insert_with(|| Task(tokio::spawn(self.clone().follow(id.clone(), turn))));
        }
    }
    /// Reads one machine for as long as it is linked.
    async fn follow(self: Arc<Self>, id: String, turn: u64) {
        let (mut reader, mut fails) = (None::<Reader>, 0u32);
        loop {
            let (saved, ready, expired) = {
                let i = lock(&self.inner);
                let Some(m) = i.machines.get(&id).filter(|_| i.turn == turn) else { return };
                (i.saved.clone(), i.status.state == Link::Connected, m.expired)
            };
            let Some((s, o)) = saved.and_then(|s| Origin::parse(&s.origin).map(|o| (s, o))) else { return };
            let mut rest = self.config.machines;
            if ready {
                let began = Instant::now();
                let r = reader.get_or_insert_with(|| Reader::new(&o, self.config.owner, Some(id.clone())));
                let got = if expired { Err(Trouble::Expired) } else { self.during(turn, tokio::time::timeout(FAR_TIME, r.read(&s))).await.and_then(Result::ok).unwrap_or(Err(Trouble::Down)) };
                let (good, took) = (got.is_ok(), began.elapsed().saturating_sub(std::mem::take(&mut r.line.opening)));
                self.take_machine(&id, turn, got, &r.projects, &mut fails);
                if !good {
                    // A new line for the next try: the answer this one waited for may still come.
                    reader = None;
                }
                // As with the connected one, reading never takes more than a tenth of the time.
                rest = (rest * 2u32.pow(fails.saturating_sub(1).min(4))).max(if good { took * 10 } else { Duration::ZERO }).min(self.config.slowest.max(rest));
            }
            tokio::time::sleep(rest).await;
        }
    }
    fn take_machine(&self, id: &str, turn: u64, got: Result<Vec<Value>, Trouble>, projects: &HashMap<String, String>, fails: &mut u32) {
        let mut i = lock(&self.inner);
        // When T3 Code itself is gone, nothing is known about the machine.
        if i.turn != turn || i.status.state != Link::Connected {
            return;
        }
        let key = i.key(id).to_string();
        let Inner { machines, groups, .. } = &mut *i;
        let Some(m) = machines.get_mut(id) else { return };
        match got {
            Ok(rows) => {
                *fails = 0;
                let (cards, subagents) = read_rows(&rows, projects, util::now_s());
                m.cards = of_machine(&key, cards);
                known_groups(&rows, &mut m.cards, groups);
                m.hidden = Hidden { subagents: subagents.into_iter().map(|id| id_at(&key, id)).collect(), out: HashSet::new() };
                m.projects = by_key(&key, projects);
                let now = Some(util::now());
                // The page shows hours and minutes, so once a minute is enough to be exact there.
                let minute = |t: &Option<String>| t.as_deref().and_then(|t| t.get(..16)).map(String::from);
                let kept = minute(&m.seen) == minute(&now);
                (m.lost, m.heard, m.seen) = (false, true, now);
                if !kept {
                    self.keep_seen(&i);
                }
            }
            Err(t) => {
                *fails += 1;
                // One silence may be a hiccup.
                if m.lost || (*fails < 2 && t != Trouble::Expired) {
                    return;
                }
                m.lost = true;
            }
        }
        self.show(&mut i);
    }
    /// Puts an answer on the board and says how long to rest. `None`: look at the connection again right away.
    /// `left`: T3 Code may still hold an access we are about to forget.
    fn take(&self, got: Result<Vec<Value>, Trouble>, turn: u64, took: Duration, projects: &HashMap<String, String>, fails: &mut u32, left: bool) -> Option<Duration> {
        let mut i = lock(&self.inner);
        if i.turn != turn || !self.config.token.as_ref().is_some_and(|p| p.exists()) {
            return None;
        }
        let rest = match got {
            Ok(rows) => {
                *fails = 0;
                let key = i.me.as_deref().map(|me| i.key(me).to_string()).unwrap_or_default();
                let (cards, subagents) = read_rows(&rows, projects, util::now_s());
                let mut cards = of_machine(&key, cards);
                known_groups(&rows, &mut cards, &mut i.groups);
                i.hidden = Hidden { subagents: subagents.into_iter().map(|id| id_at(&key, id)).collect(), out: HashSet::new() };
                i.cards = Some(cards);
                i.projects = by_key(&key, projects);
                self.show(&mut i);
                // A large T3 Code is read less often, so reading never takes more than a tenth of the time.
                self.config.every.max(took * 10).min(self.config.slowest)
            }
            Err(Trouble::Expired | Trouble::Refused) => {
                self.drop_token(&mut i);
                let _ = self.purge();
                self.set(&mut i, Link::Expired, HashMap::new(), Some(if left { Notice::EndedLeft } else { Notice::Ended }));
                return None;
            }
            Err(t) => {
                // One silence may be a hiccup. A stranger or a bad certificate is not.
                *fails = if matches!(t, Trouble::Stranger | Trouble::Untrusted) { (*fails).max(1) } else { *fails } + 1;
                if *fails >= 2 {
                    let _ = self.spaces.each(|s| s.store.mirror_away(Source::T3));
                    // What the other machines said gets old too. It shows again when each one answers.
                    i.machines.values_mut().flat_map(|m| m.cards.iter_mut()).for_each(away);
                    let counts = i.counts.clone();
                    let notice = match t {
                        Trouble::Down => Notice::Silent,
                        Trouble::Unproven => Notice::Unproven,
                        Trouble::Stranger => Notice::Stranger,
                        Trouble::Untrusted => Notice::Untrusted,
                        _ => Notice::Strange,
                    };
                    self.set(&mut i, Link::Lost, counts, Some(notice));
                }
                // Knocking at a door of this computer where nobody is costs nothing, and the person who just opened T3 Code is watching.
                let nobody = t == Trouble::Down && took < Duration::from_secs(1) && i.origin.as_ref().is_some_and(Origin::local);
                (self.config.every * 2u32.pow((*fails).min(if nobody { 2 } else { 6 }))).min(self.config.slowest)
            }
        };
        Some(rest)
    }
    /// Leaves `work` as soon as the connection it belongs to is over: nothing more is asked with that token, and the next connection does not wait for it.
    async fn during<T>(&self, turn: u64, work: impl std::future::Future<Output = T>) -> Option<T> {
        let mut over = std::pin::pin!(self.turned.notified());
        over.as_mut().enable();
        if lock(&self.inner).turn != turn {
            return None;
        }
        tokio::select! {
            biased;
            _ = over => None,
            r = work => Some(r),
        }
    }
    /// Sleeps, but wakes up for a new connection.
    async fn nap(&self, d: Duration) {
        let _ = tokio::time::timeout(d, self.wake.notified()).await;
    }
}
/// A space in trouble does not keep the board from opening.
fn only_log(e: Fail) -> Res<()> {
    crate::err!("T3 Code cards in a space: {}", e.2);
    Ok(())
}
fn read_saved(p: &Path) -> Option<Saved> {
    let s: Saved = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    let door = |d: &str| d.starts_with('/') && d.bytes().all(|b| b.is_ascii_graphic());
    let ok = Origin::parse(&s.origin).is_some() && door(&s.mcp) && door(&s.revoke) && !s.token.is_empty() && s.token.bytes().all(|b| b.is_ascii_graphic());
    ok.then_some(s)
}
/// `boardlings status` and `boardlings disconnect`, with or without a board running.
pub fn stored(p: &Path) -> Option<(String, i64)> {
    read_saved(p).map(|s| (s.origin, s.expires))
}
/// Deletes the token and revokes it. `None`: there was no connection.
pub async fn disconnect_file(p: &Path) -> std::io::Result<Option<bool>> {
    let saved = read_saved(p);
    paths::remove(p)?;
    let Some(s) = saved else { return Ok(None) };
    let Some(o) = Origin::parse(&s.origin) else { return Ok(Some(false)) };
    Ok(Some(revoke(&o, client::owner, &s.revoke, &s.token).await))
}

/// The MCP conversation with T3 Code.
struct Reader {
    line: Line,
    /// The linked machine to ask about. `None`: the one T3 Code is connected at.
    machine: Option<String>,
    /// Bytes that came in this reading.
    bytes: usize,
    session: Option<String>,
    ready: bool,
    /// An older T3 Code refused our filters: ask for the bare list.
    plain: bool,
    projects: HashMap<String, String>,
    asked_projects: Option<Instant>,
}
impl Reader {
    fn new(o: &Origin, owner: Owner, machine: Option<String>) -> Self {
        Self { line: Line::new(o, owner), machine, bytes: 0, session: None, ready: false, plain: false, projects: HashMap::new(), asked_projects: None }
    }
    async fn post(&mut self, s: &Saved, body: Value) -> Result<Answer, Trouble> {
        let auth = format!("Bearer {}", s.token);
        let mut h = vec![("authorization", auth.as_str()), ("content-type", "application/json"), ("accept", "application/json, text/event-stream")];
        if self.ready {
            h.push(("mcp-protocol-version", "2025-06-18"));
        }
        if let Some(id) = &self.session {
            h.push(("mcp-session-id", id));
        }
        // The list of machines waits for each of them to answer, and one of them may be far.
        let limit = if self.machine.is_some() || body["params"]["name"] == TOOLS[2] { ANSWER * 2 } else { ANSWER };
        let a = self.line.call(Method::POST, &s.mcp, &h, body.to_string(), limit).await?;
        self.bytes += a.body.len();
        if self.machine.is_some() && self.bytes > FAR_BYTES {
            return Err(Trouble::Strange);
        }
        match a.status {
            // Nothing follows it: the token goes to one place only.
            300..=399 => Err(Trouble::Strange),
            401 => Err(Trouble::Refused),
            500.. => Err(Trouble::Down),
            _ => Ok(a),
        }
    }
    async fn begin(&mut self, s: &Saved) -> Result<(), Trouble> {
        (self.session, self.ready) = (None, false);
        let me = json!({ "name": "boardlings", "version": env!("CARGO_PKG_VERSION") });
        let a = self.post(s, json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": me } })).await?;
        if !message(&a, 0).is_some_and(|m| m["result"].is_object()) {
            return Err(Trouble::Strange);
        }
        (self.session, self.ready) = (a.session.filter(|s| s.len() <= 256), true);
        self.post(s, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.map(|_| ())
    }
    /// Calls a tool, opening the session again once when T3 Code forgot it. `Ok(None)`: the arguments were refused.
    async fn tool(&mut self, s: &Saved, name: &str, args: &Value) -> Result<Option<Value>, Trouble> {
        for fresh in [false, true] {
            if fresh || !self.ready {
                self.begin(s).await?;
            }
            let a = self.post(s, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } })).await?;
            if [400, 404].contains(&a.status) && !fresh {
                continue;
            }
            let m = message(&a, 1).ok_or(Trouble::Strange)?;
            if m["error"]["code"] == -32602 {
                return Ok(None);
            }
            let r = &m["result"];
            if !r.is_object() || r["isError"] == true {
                return Err(Trouble::Strange);
            }
            if r["structuredContent"].is_object() {
                return Ok(Some(r["structuredContent"].clone()));
            }
            let text = r["content"].as_array().into_iter().flatten().find_map(|c| c["text"].as_str());
            return text.and_then(|t| serde_json::from_str(t).ok()).map(Some).ok_or(Trouble::Strange);
        }
        Err(Trouble::Strange)
    }
    /// Every page of a list, by cursor.
    async fn list(&mut self, s: &Saved, tool: &str, field: &str, args: Value) -> Result<Option<Vec<Value>>, Trouble> {
        let (mut all, mut cursor, mut pages) = (vec![], Value::Null, 0);
        let most = if self.machine.is_some() { FAR_PAGES } else { PAGES };
        while pages < most {
            pages += 1;
            let mut a = args.clone();
            if !cursor.is_null() {
                a["cursor"] = cursor.clone();
            }
            let Some(mut page) = self.tool(s, tool, &a).await? else { return Ok(None) };
            let Some(rows) = page.get_mut(field).and_then(Value::as_array_mut) else { return Err(Trouble::Strange) };
            let empty = rows.is_empty();
            all.append(rows);
            let next = page["nextCursor"].take();
            if empty || next.is_null() || next == cursor {
                break;
            }
            cursor = next;
        }
        // The list is newest first. What changed while the later pages were read jumped to the top, out of our sight.
        if pages > 1 {
            if let Some(Value::Array(mut top)) = self.tool(s, tool, &args).await?.map(|mut p| p[field].take()) {
                top.append(&mut all);
                all = top;
            }
        }
        Ok(Some(all))
    }
    /// The machines the person linked to T3 Code. `None`: this T3 Code does not know about that.
    async fn links(&mut self, s: &Saved) -> Result<Option<Links>, Trouble> {
        let why = match self.tool(s, TOOLS[2], &json!({})).await {
            Ok(Some(v)) => return links(&v, util::now_s()).map(Some).ok_or(Trouble::Strange),
            Ok(None) | Err(Trouble::Strange) => Trouble::Strange,
            Err(t) => return Err(t),
        };
        // An error may be of the moment. What T3 Code says it can do tells the two apart.
        let mut cursor = Value::Null;
        for _ in 0..PAGES {
            let ask = if cursor.is_null() { json!({}) } else { json!({ "cursor": cursor }) };
            let a = self.post(s, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": ask })).await?;
            let r = message(&a, 1).map(|mut m| m["result"].take()).ok_or(Trouble::Strange)?;
            let Some(tools) = r["tools"].as_array().filter(|t| !t.is_empty()) else { return Err(why) };
            if tools.iter().any(|t| t["name"] == TOOLS[2]) {
                return Err(why);
            }
            cursor = r["nextCursor"].clone();
            if cursor.is_null() {
                return Ok(None);
            }
        }
        Err(why)
    }
    /// The machine always goes along: without it, T3 Code would answer about its own.
    fn about(&self, mut args: Value) -> Value {
        if let Some(m) = &self.machine {
            args["environmentId"] = json!(m);
        }
        args
    }
    async fn read(&mut self, s: &Saved) -> Result<Vec<Value>, Trouble> {
        self.bytes = 0;
        let mut rows = None;
        if !self.plain {
            rows = self.list(s, TOOLS[0], "threads", self.about(json!({ "allProjects": true, "includeSubagents": true, "limit": 100 }))).await?;
            self.plain = rows.is_none();
        }
        let mut rows = match rows {
            Some(r) => r,
            None => self.list(s, TOOLS[0], "threads", self.about(json!({ "allProjects": true }))).await?.ok_or(Trouble::Strange)?,
        };
        if let Some(m) = &self.machine {
            // Conversations of another machine would end up under the wrong rules.
            if rows.iter().any(|r| r["environmentId"].as_str().is_some_and(|e| e != m)) {
                return Err(Trouble::Strange);
            }
            // The top of a long list was read twice.
            let mut seen = HashSet::new();
            rows.retain(|r| seen.insert(r["threadId"].as_str().map(String::from)));
            rows.truncate(FAR_ROWS);
        }
        // Such an id could be read as a project of another machine: see `project_key`.
        let odd = |id: &str| id.contains(char::is_control);
        rows.iter_mut().filter(|r| r["projectId"].as_str().is_some_and(odd)).for_each(|r| r["projectId"] = Value::Null);
        let new = rows.iter().filter_map(|r| r["projectId"].as_str()).any(|p| !self.projects.contains_key(p));
        if new && self.asked_projects.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.asked_projects = Some(Instant::now());
            // Names are a nicety: the board works without them.
            if let Ok(Some(l)) = self.list(s, TOOLS[1], "projects", self.about(json!({}))).await {
                let name = |p: &Value| Some((first(p, &["id", "projectId"])?, first(p, &["title", "name"])?));
                self.projects = l.iter().filter_map(name).filter(|p| !odd(&p.0)).collect();
            }
        }
        Ok(rows)
    }
}
fn first(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v[*k].as_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}
/// The JSON-RPC message with this id, from a plain answer or from an event stream.
fn message(a: &Answer, id: i64) -> Option<Value> {
    if !a.event_stream {
        return a.json().filter(|m| m["id"] == id);
    }
    String::from_utf8_lossy(&a.body).replace("\r\n", "\n").split("\n\n").filter_map(|e| serde_json::from_str::<Value>(&e.lines().filter_map(|l| l.strip_prefix("data:")).collect::<Vec<_>>().join("\n")).ok()).find(|m| m["id"] == id)
}

fn is_live(status: &str) -> bool {
    ["queued", "preparing", "starting", "running", "waiting"].contains(&status)
}
/// The last run is over, or there was none, and nobody has to do anything about it.
fn is_over(status: &str) -> bool {
    ["idle", "completed", "interrupted", "cancelled", "rolled_back"].contains(&status)
}
fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
/// T3 Code says `<type>_<nickname of the account>`, or only the type. The nickname is private, so it never gets into the name:
/// that is only what comes before the first character that is not a letter or a number.
pub(crate) fn known_name(instance: &str) -> String {
    let kind = instance.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
    match kind.to_ascii_lowercase().as_str() {
        "codex" => "Codex".into(),
        "claude" | "claudeagent" => "Claude".into(),
        "cursor" => "Cursor".into(),
        "opencode" => "OpenCode".into(),
        "" => "Agent".into(),
        // `someNewAgent` becomes `Some New`.
        _ => {
            let word: Vec<char> = kind.strip_suffix("Agent").filter(|k| !k.is_empty()).unwrap_or(kind).chars().collect();
            let mut name: String = word[0].to_uppercase().collect();
            for (i, c) in word.iter().enumerate().skip(1) {
                // A capital starts a word after a small letter, or before one: `GPTHelper` is `GPT Helper`.
                if c.is_uppercase() && (word[i - 1].is_lowercase() || word.get(i + 1).is_some_and(|n| n.is_lowercase())) {
                    name.push(' ');
                }
                name.push(*c);
            }
            clip(&name, 24)
        }
    }
}
/// Turns conversations into cards. Reads field by field: a missing or unknown one never breaks the rest.
pub fn to_cards(rows: &[Value], projects: &HashMap<String, String>, now: i64) -> Vec<Card> {
    read_rows(rows, projects, now).0
}
/// The conversation that started this one as its subagent, whether it is in the list or not. A `fork` has a parent too, but a person opened
/// it and goes on with it, so it is a conversation like any other. When T3 Code does not say what the two are, it counts as a subagent:
/// its title stays off the board.
fn started_by(r: &Value) -> Option<&str> {
    let helps = r["relationshipToParent"].as_str().filter(|s| !s.is_empty()).unwrap_or("subagent") == "subagent";
    r["parentThreadId"].as_str().filter(|p| helps && !p.is_empty())
}
/// Ids go in addresses: anything unusual is replaced by its digest.
fn card_id(id: &str) -> String {
    let plain = id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    format!("t3-{}", if plain { id.to_string() } else { util::sha(id)[..32].to_string() })
}
/// The cards, and the ids that the subagents would have if they got one.
fn read_rows(rows: &[Value], projects: &HashMap<String, String>, now: i64) -> (Vec<Card>, Vec<String>) {
    let mut by_id: HashMap<&str, &Value> = HashMap::new();
    let mut order = vec![];
    // Pages can shift while they are read, so the same conversation may come twice: the first is the newest.
    for r in rows {
        if let Some(id) = r["threadId"].as_str().filter(|s| !s.is_empty()) {
            by_id.entry(id).or_insert_with(|| {
                order.push(id);
                r
            });
        }
    }
    let status = |r: &Value| r["status"].as_str().unwrap_or("").to_string();
    let mut helpers: HashMap<&str, usize> = HashMap::new();
    let (mut cards, mut subagents) = (vec![], vec![]);
    for id in &order {
        let mut top = *id;
        for _ in 0..20 {
            match started_by(by_id[top]).and_then(|p| by_id.get_key_value(p)) {
                Some((p, _)) => top = *p,
                None => break,
            }
        }
        if top != *id && is_live(&status(by_id[id])) {
            *helpers.entry(top).or_default() += 1;
        }
    }
    for id in order {
        let r = by_id[id];
        if started_by(r).is_some() {
            subagents.push(card_id(id));
            continue;
        }
        if r["archived"] == true || r["archivedAt"].is_string() {
            continue;
        }
        let (st, settled) = (status(r), r["settled"] == true || r["settledAt"].is_string());
        let help = helpers.get(id).copied().unwrap_or(0);
        let tasks = r["pendingBackgroundTasks"].as_array().map_or(0, Vec::len);
        let date = |k: &str| r[k].as_str().filter(|d| util::seconds_of(d).is_some()).map(String::from);
        let ended = if settled { date("settledAt").or_else(|| date("updatedAt")) } else { date("updatedAt") };
        let recent = ended.as_deref().and_then(util::seconds_of).is_some_and(|s| now - s < RECENT_S);
        // T3 Code wakes it up by itself when there is a new question or a new failure, so one that is still snoozed was put off with
        // that in sight.
        let snoozed = r["snoozed"] == true || date("snoozedUntil").as_deref().and_then(util::seconds_of).is_some_and(|s| s > now);
        let at_work = is_live(&st) && st != "waiting" && r["waitingForInput"] != true;
        let on_wait = || {
            if tasks > 0 {
                format!("Waiting on {}", plural(tasks, "background task"))
            } else if help > 0 {
                format!("Waiting on {}", plural(help, "subagent"))
            } else {
                "Waiting".into()
            }
        };
        let mut resting = false;
        let (column, reason, doing) = match st.as_str() {
            _ if snoozed && !settled && !at_work => {
                resting = true;
                (Column::Done, None, None)
            }
            _ if r["waitingForInput"] == true => (Column::You, Some(Reason::Input), Some((Doing::Waiting, "Needs your answer".into()))),
            "failed" if !settled => (Column::You, Some(Reason::Failed), Some((Doing::Waiting, "The last run failed".into()))),
            "running" if help > 0 => (Column::Working, None, Some((Doing::Working, format!("Working with {}", plural(help, "subagent"))))),
            "running" => (Column::Working, None, Some((Doing::Working, "Working".into()))),
            "queued" | "preparing" | "starting" => (Column::Working, None, Some((Doing::Working, "Starting".into()))),
            "waiting" => (Column::Waiting, Some(Reason::Background), Some((Doing::Waiting, on_wait()))),
            _ if (help > 0 || tasks > 0) && !settled => (Column::Waiting, Some(Reason::Background), Some((Doing::Waiting, on_wait()))),
            _ if settled && recent => (Column::Done, None, None),
            // It stays for as long as nobody settles it.
            s if is_over(s) && !settled => {
                resting = true;
                (Column::Done, None, None)
            }
            _ => continue,
        };
        let card_id = card_id(id);
        let title = first(r, &["title"]).map(|t| clip(&t, crate::store::TITLE));
        let untitled = title.is_none();
        let mut c = Card::new(card_id.clone(), Source::T3, title.unwrap_or("Untitled".into()), column);
        (c.untitled, c.resting) = (untitled, resting);
        c.t3_project = r["projectId"].as_str().filter(|p| !p.is_empty()).map(String::from);
        c.t3_group = first(&r["group"], &["name"]).map(|g| clip(&g, 200));
        c.project = r["projectId"].as_str().and_then(|p| projects.get(p)).map(|n| clip(n, 80));
        c.link = r["link"].as_str().and_then(util::web_link);
        c.reason = reason;
        c.updated_at = date("updatedAt").unwrap_or_else(util::now);
        c.created_at = date("createdAt").unwrap_or_else(|| c.updated_at.clone());
        c.done_at = ended.filter(|_| column == Column::Done);
        for p in r["pullRequests"].as_array().into_iter().flatten().chain([&r["linkedPullRequest"]]) {
            let Some(url) = p["url"].as_str().and_then(util::web_link) else { continue };
            if c.pulls.len() < 10 && !c.pulls.iter().any(|x| x.url == url) {
                c.pulls.push(Pull { url, state: p["state"].as_str().filter(|s| ["open", "merged", "closed"].contains(s)).map(String::from) });
            }
        }
        c.agent = doing.map(|(state, step)| {
            let kind = first(r, &["providerInstanceId"]).map_or(String::new(), |k| clip(&k, 60));
            Worker { id: card_id, name: known_name(&kind), kind, model: first(r, &["model"]).map(|m| clip(&m, 80)), state, step }
        });
        cards.push(c);
    }
    (cards, subagents)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Each reading is of two conversations, and says which group each one has. `None`: T3 Code leaves the field out.
    fn read(groups: &mut HashMap<String, Group>, now: [Option<&str>; 2]) -> [Option<String>; 2] {
        let rows = now.map(|g| g.map_or(json!({}), |g| json!({ "group": { "id": "g", "name": g } })));
        let mut n = 0;
        let mut cards = now.map(|g| {
            n += 1;
            Card { t3_group: g.map(String::from), ..Card::new(format!("t3-{n}"), Source::T3, "A title".into(), Column::Working) }
        });
        known_groups(&rows, &mut cards, groups);
        cards.map(|c| c.t3_group)
    }
    #[test]
    fn a_group_is_lost_only_when_two_readings_in_a_row_say_so() {
        let (paint, both) = (Some("Paint".to_string()), [Some("Paint"); 2]);
        let mut g = HashMap::new();
        assert_eq!(read(&mut g, both), [paint.clone(), paint.clone()]);
        // The groups are turned off between two pages, and stay off.
        for now in [[Some("Paint"), None], [None, None], [None, None], [Some("Paint"), None]] {
            assert_eq!(read(&mut g, now), [paint.clone(), paint.clone()], "{now:?}");
        }
        assert_eq!(read(&mut g, [Some("Paint"), None]), [paint.clone(), None], "now it left the group");
        // It never had one, so there is nothing to keep.
        assert_eq!(read(&mut g, [None, None]), [paint.clone(), None]);
        // One reading in between starts the count again.
        for now in [both, [Some("Paint"), None], both, [Some("Paint"), None]] {
            assert_eq!(read(&mut g, now), [paint.clone(), paint.clone()], "{now:?}");
        }
    }
}
