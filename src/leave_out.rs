//! What the owner keeps off the board, conversations of T3 Code that never become a card, and in which space each of the others is. The rule
//! is of the connection and holds in every space. It is in `board.db`, so it can be there before the first connection, stays after the last one, and goes along in a copy.
//!
//! A project is left out in the table that says where each one goes, with a `-` before the name of its space. So the rule follows its machine
//! as the others do, the space is still known when the project comes back, and an earlier version, which finds no space with that name, puts
//! it nowhere too.
use crate::access::{has_space, machine_in, project_in, Access, MAIN};
use crate::spaces::no_space;
use crate::store::{fail, squeeze, Card, Column, Fail, Res};
use crate::util::lock;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub const TABLE: &str = "CREATE TABLE IF NOT EXISTS t3_leave_out(one INTEGER PRIMARY KEY CHECK(one=1), rule TEXT NOT NULL);";
const OUT: char = '-';
const TITLES: usize = 50;
const TITLE: usize = 100;

/// The space in a row of `t3_projects`, also when its project is left out.
pub fn space_in(row: &str) -> &str {
    row.strip_prefix(OUT).unwrap_or(row)
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    titles: Vec<String>,
    only_live: bool,
    title_spaces: Vec<(String, String)>,
    group_spaces: Vec<(String, String)>,
}
#[derive(Clone, Default)]
pub struct LeaveOut {
    /// How the titles begin, as they were written.
    pub titles: Vec<String>,
    /// Only what works, waits or asks for something gets a card.
    pub only_live: bool,
    /// By `project_key`.
    pub projects: BTreeSet<String>,
    /// The projects that somebody sent to a space, and which one. That is a choice too.
    placed: HashMap<String, String>,
    /// Nobody knows yet which machine is the one at home. Then a project without a machine is that one on any of them.
    homeless: bool,
    /// How a title begins, as it was written, and the id of the space it goes to.
    pub title_spaces: Vec<(String, String)>,
    /// The name of a group in T3 Code, and the id of the space it goes to.
    pub group_spaces: Vec<(String, String)>,
}
/// A change to the rule. What it does not mention stays.
#[derive(Default)]
pub struct Change {
    pub forget_titles: bool,
    pub titles: Vec<String>,
    pub only_live: Option<bool>,
    pub forget_projects: bool,
    /// By `project_key`.
    pub projects: Vec<String>,
    pub forget_title_spaces: bool,
    pub title_spaces: Vec<(String, String)>,
    pub forget_group_spaces: bool,
    pub group_spaces: Vec<(String, String)>,
}
/// How a title is compared: without capitals, accents, characters that nobody sees, and spaces beyond one.
fn bare(s: &str) -> String {
    let unseen = |c: char| c.is_control() && !c.is_whitespace() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let plain: String = s.to_lowercase().nfkd().filter(|c| !is_combining_mark(*c) && !unseen(*c)).collect();
    plain.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}
impl LeaveOut {
    pub fn any(&self) -> bool {
        self.only_live || !self.titles.is_empty() || !self.projects.is_empty() || !self.title_spaces.is_empty() || !self.group_spaces.is_empty()
    }
    /// Asks for the same. Sending a project from one space to another is not news here.
    pub fn same(&self, o: &LeaveOut) -> bool {
        self.only_live == o.only_live && self.titles == o.titles && self.projects == o.projects && self.title_spaces == o.title_spaces && self.group_spaces == o.group_spaces
    }
    /// Is this project left out? By `project_key`.
    pub fn project(&self, key: &str) -> bool {
        if self.projects.contains(key) || self.placed.contains_key(key) {
            return self.projects.contains(key);
        }
        // Without a rule of its own, while it is not known which machine is which: better one project too many out than one too many in.
        let (machine, project) = (machine_in(key), project_in(key));
        let nameless = machine.starts_with('@') || (machine.is_empty() && self.homeless);
        self.projects.iter().any(|k| project_in(k) == project && (nameless || (self.homeless && machine_in(k).is_empty())))
    }
    pub fn takes(&self, c: &Card) -> bool {
        // What stopped and what is closed are both in this column.
        if self.only_live && c.column == Column::Done || c.t3_project.as_deref().is_some_and(|p| self.project(p)) {
            return true;
        }
        // Without a title there is nothing to compare: the word on the card is ours.
        !c.untitled && !self.titles.is_empty() && {
            let title = bare(&c.title);
            self.titles.iter().any(|t| title.starts_with(&bare(t)))
        }
    }
    /// The space that the rules of titles and groups choose, before anybody asks about the project.
    fn routed(&self, c: &Card) -> Option<&str> {
        // The longest beginning is the one that says the most about the title.
        let title = if c.untitled { String::new() } else { bare(&c.title) };
        let by_title = self.title_spaces.iter().map(|(start, space)| (bare(start), space)).filter(|(start, _)| title.starts_with(start)).max_by_key(|(start, _)| start.len());
        if let Some((_, space)) = by_title {
            return Some(space);
        }
        let group = bare(c.t3_group.as_deref()?);
        self.group_spaces.iter().find(|(name, _)| bare(name) == group).map(|(_, space)| space.as_str())
    }
    /// The only one who says in which space a conversation is: by its title, then its group, then its project, and otherwise the main one.
    /// `None`: in none of them, because it is left out.
    pub fn space_of(&self, c: &Card) -> Option<&str> {
        if self.takes(c) {
            return None;
        }
        let by_project = || c.t3_project.as_ref().and_then(|p| self.placed.get(p)).map_or(MAIN, String::as_str);
        Some(self.routed(c).unwrap_or_else(by_project))
    }
    /// May this one be shown before it is known whose it is? Not if its project could be one that some machine has a rule for: it could end up
    /// in a space that is not its own. A title and a group mean the same on any machine.
    pub fn sure(&self, c: &Card) -> bool {
        let known = |p: &str| self.placed.contains_key(p) || self.projects.contains(p);
        let ruled = |p: &str| self.placed.keys().chain(&self.projects).any(|k| project_in(k) == project_in(p));
        self.routed(c).is_some() || c.t3_project.as_deref().is_none_or(|p| known(p) || !ruled(p))
    }
    /// Does a card that is already in the space `at` stay there? One whose machine has no name yet does while only its project could say
    /// otherwise, because the rules may know that machine by another name. The next reading puts it right.
    pub fn stays(&self, c: &Card, at: &str) -> bool {
        let nameless = |p: &str| machine_in(p).starts_with('@') && !self.placed.contains_key(p);
        match self.space_of(c) {
            Some(to) => to == at || (self.routed(c).is_none() && c.t3_project.as_deref().is_some_and(nameless)),
            None => false,
        }
    }
}
/// Without the rules that point to a space that is gone. An earlier version deletes one and does not know of them.
fn kept(c: &Connection) -> Res<Kept> {
    let rule: Option<String> = c.query_row("SELECT rule FROM t3_leave_out", [], |r| r.get(0)).optional()?;
    let mut rule: Kept = rule.map(|r| serde_json::from_str(&r)).transpose()?.unwrap_or_default();
    let mut gone = None;
    for l in [&mut rule.title_spaces, &mut rule.group_spaces] {
        l.retain(|(_, space)| {
            has_space(c, space).unwrap_or_else(|e| {
                gone = Some(e);
                false
            })
        });
    }
    gone.map_or(Ok(rule), Err)
}
fn keep(t: &Transaction, rule: &Kept) -> Res<()> {
    t.execute("INSERT INTO t3_leave_out VALUES(1,?1) ON CONFLICT(one) DO UPDATE SET rule=?1", params![serde_json::to_string(rule)?])?;
    Ok(())
}
/// A space was deleted in this transaction, and the rules that point to it go too.
pub fn forget_space(t: &Transaction) -> Res<()> {
    keep(t, &kept(t)?)
}
/// Adds rules to a list. The one that has the same beginning or the same name gets the new space.
fn route(t: &Transaction, list: &mut Vec<(String, String)>, new: &[(String, String)], what: &str) -> Res<()> {
    for (name, space) in new {
        let name = squeeze(&json!(name), what, TITLE)?;
        if bare(&name).is_empty() {
            return Err(Fail(422, "bad_name", format!("{what} is missing.")));
        }
        if !has_space(t, space)? {
            return Err(no_space());
        }
        match list.iter_mut().find(|(n, _)| bare(n) == bare(&name)) {
            Some(old) => *old = (name, space.clone()),
            None => list.push((name, space.clone())),
        }
    }
    if list.len() > TITLES {
        return Err(Fail(422, "too_many_rules", format!("There can be up to {TITLES} of these rules.")));
    }
    Ok(())
}
fn homeless(c: &Connection) -> Res<bool> {
    Ok(c.query_row("SELECT 1 FROM t3_machines WHERE k='home'", [], |_| Ok(())).optional()?.is_none())
}
fn leave(t: &Transaction, key: &str) -> Res<()> {
    let fits = |s: &str| !s.trim().is_empty() && s.len() <= 200 && !s.contains(char::is_control);
    // A key that begins with the separator is of no machine and of no project.
    if key.starts_with(char::is_control) || !fits(project_in(key)) || !(machine_in(key).is_empty() || fits(machine_in(key))) {
        return fail(422, "bad_project", "Use the id of the project, and not its name.");
    }
    t.execute("INSERT INTO t3_projects VALUES(?1,?2) ON CONFLICT(project) DO UPDATE SET space='-'||space WHERE substr(space,1,1)<>'-'", [key, &format!("{OUT}{MAIN}")])?;
    if machine_in(key).is_empty() && homeless(t)? {
        t.execute("UPDATE t3_projects SET space='-'||space WHERE substr(space,1,1)<>'-' AND instr(project,char(31))>0 AND substr(project,instr(project,char(31))+1)=?1", [key])?;
    }
    Ok(())
}
impl Access {
    /// An error here means that nobody knows what to leave out. Then nothing may be shown.
    pub fn leave_out(&self) -> Res<LeaveOut> {
        let c = lock(&self.con);
        let Kept { titles, only_live, title_spaces, group_spaces } = kept(&c)?;
        let mut rule = LeaveOut { titles, only_live, homeless: homeless(&c)?, title_spaces, group_spaces, ..Default::default() };
        let mut q = c.prepare("SELECT project,space FROM t3_projects")?;
        for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (project, space) = r?;
            if space.starts_with(OUT) {
                rule.projects.insert(project);
            } else {
                rule.placed.insert(project, space);
            }
        }
        Ok(rule)
    }
    /// All of it or nothing.
    pub fn change_leave_out(&self, change: &Change) -> Res<()> {
        let mut c = lock(&self.con);
        let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut rule = kept(&t)?;
        if change.forget_titles {
            rule.titles.clear();
        }
        for title in &change.titles {
            let title = squeeze(&json!(title), "The beginning of a title", TITLE)?;
            if bare(&title).is_empty() {
                return fail(422, "bad_title", "Say how the titles begin.");
            }
            if !rule.titles.iter().any(|t| bare(t) == bare(&title)) {
                rule.titles.push(title);
            }
        }
        if rule.titles.len() > TITLES {
            return Err(Fail(422, "too_many_titles", format!("There can be up to {TITLES} beginnings of titles.")));
        }
        rule.only_live = change.only_live.unwrap_or(rule.only_live);
        if change.forget_projects {
            // Back to the space each one had, if there still is one. Without a machine, no row means the main one.
            t.execute("UPDATE t3_projects SET space=iif(EXISTS(SELECT 1 FROM spaces WHERE id=substr(t3_projects.space,2) AND gone=0),substr(space,2),'main') WHERE substr(space,1,1)='-'", [])?;
            t.execute("DELETE FROM t3_projects WHERE space='main' AND instr(project,char(31))=0", [])?;
        }
        for key in &change.projects {
            leave(&t, key)?;
        }
        if change.forget_title_spaces {
            rule.title_spaces.clear();
        }
        route(&t, &mut rule.title_spaces, &change.title_spaces, "The beginning of a title")?;
        if change.forget_group_spaces {
            rule.group_spaces.clear();
        }
        route(&t, &mut rule.group_spaces, &change.group_spaces, "The name of a group")?;
        keep(&t, &rule)?;
        Ok(t.commit()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::project_key;
    use crate::store::Source;
    fn out(a: &Access, key: &str) -> bool {
        a.leave_out().unwrap().project(key)
    }
    fn leave_out(a: &Access, key: &str) {
        a.change_leave_out(&Change { projects: vec![key.into()], ..Default::default() }).unwrap();
    }
    #[test]
    fn a_title_is_compared_by_how_it_begins() {
        let rule = LeaveOut { titles: vec!["[Privé] ".into(), "sao joao".into()], ..Default::default() };
        let takes = |title: &str| rule.takes(&Card::new("t3-a".into(), Source::T3, title.into(), Column::Working));
        for yes in ["[privé] a", "[PRIVE]  a", "[Prive\u{301}]", "  [privé]a", "São  João da Barra", "SÃO JOÃO", "\u{200b}[privé] a", "ｓao joao"] {
            assert!(takes(yes), "{yes}");
        }
        for no in ["", "a [privé]", "privé", "são jo", "são josé"] {
            assert!(!takes(no), "{no}");
        }
        let mut c = Card::new("t3-a".into(), Source::T3, "Untitled".into(), Column::Working);
        let rule = LeaveOut { titles: vec!["untitled".into()], ..Default::default() };
        assert!(rule.takes(&c));
        c.untitled = true;
        assert!(!rule.takes(&c), "that word is ours");
    }
    #[test]
    fn a_project_stays_out_on_its_machine() {
        let a = Access::open(None).unwrap();
        a.add_space("studio", "Studio").unwrap();
        let (near, far) = (project_key("near", "p1"), project_key("far", "p1"));
        // Before anybody connects: it holds for whoever comes, also for a machine that had a place for it.
        a.send_project(&far, "studio").unwrap();
        leave_out(&a, "p1");
        assert!(out(&a, "p1") && out(&a, &near) && out(&a, &far) && out(&a, "@somewhere\u{1f}p1") && !out(&a, "p2"));
        // The person takes one of them in again.
        a.send_project(&far, "studio").unwrap();
        assert!(out(&a, &near) && !out(&a, &far));
        a.move_home("near").unwrap();
        assert!(out(&a, "p1") && !out(&a, &far) && !out(&a, &project_key("third", "p1")), "now it is known whose it is");
        a.move_home("far").unwrap();
        assert!(out(&a, &near) && !out(&a, "p1"));
        assert_eq!(a.projects().unwrap()["p1"], "studio");
        // Chosen with its machine, before that machine said who it is.
        leave_out(&a, &project_key("attic", "p9"));
        assert!(out(&a, &project_key("attic", "p9")) && out(&a, "@somewhere\u{1f}p9") && !out(&a, "p9"));
    }
    #[test]
    fn a_project_that_comes_back_goes_to_the_space_it_had() {
        let a = Access::open(None).unwrap();
        for id in ["studio", "garden"] {
            a.add_space(id, id).unwrap();
            a.send_project(&format!("of-{id}"), id).unwrap();
            leave_out(&a, &format!("of-{id}"));
            leave_out(&a, &format!("of-{id}"));
        }
        leave_out(&a, "new");
        a.delete_space("garden").unwrap();
        assert!(["of-studio", "of-garden", "new"].iter().all(|p| out(&a, p)), "also without its space");
        a.change_leave_out(&Change { forget_projects: true, ..Default::default() }).unwrap();
        assert!(!a.leave_out().unwrap().any());
        assert_eq!(a.projects().unwrap().into_iter().collect::<Vec<_>>(), [("of-studio".to_string(), "studio".to_string())]);
    }
    #[test]
    fn a_change_is_whole_and_says_what_is_wrong() {
        let a = Access::open(None).unwrap();
        let add = |titles: &[&str]| a.change_leave_out(&Change { titles: titles.iter().map(|t| t.to_string()).collect(), ..Default::default() });
        add(&["Private", " PRIVATE ", "Other"]).unwrap();
        assert_eq!(a.leave_out().unwrap().titles, ["Private", "Other"]);
        assert_eq!(add(&["Third", " \u{200b} "]).unwrap_err().1, "bad_title");
        assert_eq!(add(&["x".repeat(101).as_str()]).unwrap_err().1, "too_long");
        let many: Vec<String> = (0..60).map(|n| n.to_string()).collect();
        assert_eq!(add(&many.iter().map(String::as_str).collect::<Vec<_>>()).unwrap_err().1, "too_many_titles");
        for bad in ["", " ", "a\nb", "\u{1f}p"] {
            assert_eq!(a.change_leave_out(&Change { only_live: Some(true), projects: vec![bad.into()], ..Default::default() }).unwrap_err().1, "bad_project", "{bad:?}");
        }
        let rule = a.leave_out().unwrap();
        assert!(rule.titles.len() == 2 && !rule.only_live && rule.projects.is_empty(), "nothing of what failed");
    }
    fn to(l: &[(&str, &str)]) -> Vec<(String, String)> {
        l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }
    fn three_spaces() -> Access {
        let a = Access::open(None).unwrap();
        for id in ["studio", "garden", "attic"] {
            a.add_space(id, id).unwrap();
        }
        a
    }
    #[test]
    fn a_space_is_chosen_by_title_then_group_then_project() {
        let a = three_spaces();
        a.send_project("p1", "attic").unwrap();
        let talk = |title: &str, group: Option<&str>, project: &str| Card { t3_group: group.map(String::from), t3_project: Some(project.into()), ..Card::new("t3-a".into(), Source::T3, title.into(), Column::Working) };
        let all = [("[Plants] Water", Some("Paint"), "p1"), ("[plants] ROSES bloom", None, "p2"), ("Frames", Some("  PAÍNT "), "p1"), ("Frames", Some("Paints"), "p1"), ("Frames", None, "p2"), ("[private] [plants]", Some("Paint"), "p1")];
        let where_to = || {
            let rule = a.leave_out().unwrap();
            all.map(|(t, g, p)| rule.space_of(&talk(t, g, p)).map(String::from))
        };
        let is = |l: [&str; 6]| assert_eq!(where_to(), l.map(|s| Some(s.to_string()).filter(|s| s != "-")));
        is(["attic", "main", "attic", "attic", "main", "attic"]);
        a.change_leave_out(&Change { titles: vec!["[private]".into()], group_spaces: to(&[("paint", "studio")]), ..Default::default() }).unwrap();
        is(["studio", "main", "studio", "attic", "main", "-"]);
        // The longest one wins, whichever came first.
        a.change_leave_out(&Change { title_spaces: to(&[("[Plants] roses", "studio"), ("[plants]", "garden"), ("[", "attic")]), ..Default::default() }).unwrap();
        is(["garden", "studio", "studio", "attic", "main", "-"]);
        // The same beginning again gets another space.
        a.change_leave_out(&Change { title_spaces: to(&[("[PLANTS]", "main")]), ..Default::default() }).unwrap();
        is(["main", "studio", "studio", "attic", "main", "-"]);
        assert_eq!(a.leave_out().unwrap().title_spaces.len(), 3);
        let mut c = talk("Untitled", None, "p2");
        a.change_leave_out(&Change { forget_title_spaces: true, title_spaces: to(&[("untitled", "studio")]), ..Default::default() }).unwrap();
        assert_eq!(a.leave_out().unwrap().space_of(&c), Some("studio"));
        c.untitled = true;
        assert_eq!(a.leave_out().unwrap().space_of(&c), Some(MAIN), "that word is ours");
    }
    #[test]
    fn a_route_is_checked_and_goes_with_its_space() {
        let a = three_spaces();
        let add = |titles: &[(&str, &str)], groups: &[(&str, &str)]| a.change_leave_out(&Change { title_spaces: to(titles), group_spaces: to(groups), ..Default::default() });
        add(&[("one", "studio"), ("two", "garden")], &[("Three", "studio")]).unwrap();
        assert_eq!(add(&[("four", "studio")], &[("five", "nowhere")]).unwrap_err().1, "no_space");
        assert_eq!(add(&[], &[("\u{200b}", "studio")]).unwrap_err().1, "bad_name");
        let many: Vec<String> = (0..60).map(|n| n.to_string()).collect();
        assert_eq!(add(&many.iter().map(|n| (n.as_str(), "studio")).collect::<Vec<_>>(), &[]).unwrap_err().1, "too_many_rules");
        assert_eq!(a.leave_out().unwrap().title_spaces, to(&[("one", "studio"), ("two", "garden")]), "nothing of what failed");
        let written = || lock(&a.con).query_row("SELECT rule FROM t3_leave_out", [], |r| r.get::<_, String>(0)).unwrap();
        a.delete_space("studio").unwrap();
        assert!(!written().contains("studio") && written().contains("garden"), "{}", written());
        // An earlier version deletes the space and leaves the rule.
        lock(&a.con).execute("UPDATE spaces SET gone=1 WHERE id='garden'", []).unwrap();
        assert!(!a.leave_out().unwrap().any());
        // And what an earlier version wrote is read.
        lock(&a.con).execute("UPDATE t3_leave_out SET rule='{\"titles\":[\"old\"],\"onlyLive\":true}'", []).unwrap();
        let rule = a.leave_out().unwrap();
        assert!(rule.titles == ["old"] && rule.only_live && rule.title_spaces.is_empty() && rule.group_spaces.is_empty());
    }
    #[test]
    fn what_has_no_name_yet_waits_unless_a_title_or_a_group_decides() {
        let a = three_spaces();
        a.send_project(&project_key("far", "p1"), "studio").unwrap();
        a.change_leave_out(&Change { group_spaces: to(&[("Paint", "garden")]), ..Default::default() }).unwrap();
        let rule = a.leave_out().unwrap();
        let mut c = Card { t3_project: Some(project_key("@somewhere", "p1")), ..Card::new("t3-a".into(), Source::T3, "A".into(), Column::Working) };
        assert!(!rule.sure(&c) && rule.stays(&c, "studio"));
        c.t3_group = Some("paint".into());
        assert!(rule.sure(&c) && !rule.stays(&c, "studio") && rule.stays(&c, "garden"));
        (c.t3_group, c.t3_project) = (None, Some(project_key("far", "p2")));
        assert!(rule.sure(&c) && !rule.stays(&c, "studio") && rule.stays(&c, MAIN));
    }
}
