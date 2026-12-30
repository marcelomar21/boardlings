//! What the owner keeps off the board: conversations of T3 Code that never become a card. The rule is of the connection and holds in every
//! space. It is in `board.db`, so it can be there before the first connection, stays after the last one, and goes along in a copy.
//!
//! A project is left out in the table that says where each one goes, with a `-` before the name of its space. So the rule follows its machine
//! as the others do, the space is still known when the project comes back, and an earlier version, which finds no space with that name, puts
//! it nowhere too.
use crate::access::{machine_in, project_in, Access, MAIN};
use crate::store::{fail, squeeze, Card, Column, Fail, Res};
use crate::util::lock;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeSet, HashSet};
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
}
#[derive(Clone, Default)]
pub struct LeaveOut {
    /// How the titles begin, as they were written.
    pub titles: Vec<String>,
    /// Only what works, waits or asks for something gets a card.
    pub only_live: bool,
    /// By `project_key`.
    pub projects: BTreeSet<String>,
    /// The projects that somebody sent to a space, which is a choice too.
    placed: HashSet<String>,
    /// Nobody knows yet which machine is the one at home. Then a project without a machine is that one on any of them.
    homeless: bool,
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
}
/// How a title is compared: without capitals, accents, characters that nobody sees, and spaces beyond one.
fn bare(s: &str) -> String {
    let unseen = |c: char| c.is_control() && !c.is_whitespace() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let plain: String = s.to_lowercase().nfkd().filter(|c| !is_combining_mark(*c) && !unseen(*c)).collect();
    plain.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}
impl LeaveOut {
    pub fn any(&self) -> bool {
        self.only_live || !self.titles.is_empty() || !self.projects.is_empty()
    }
    /// Asks for the same. Sending a project from one space to another is not news here.
    pub fn same(&self, o: &LeaveOut) -> bool {
        self.only_live == o.only_live && self.titles == o.titles && self.projects == o.projects
    }
    /// Is this project left out? By `project_key`.
    pub fn project(&self, key: &str) -> bool {
        if self.projects.contains(key) || self.placed.contains(key) {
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
}
fn kept(c: &Connection) -> Res<Kept> {
    let rule: Option<String> = c.query_row("SELECT rule FROM t3_leave_out", [], |r| r.get(0)).optional()?;
    Ok(rule.map(|r| serde_json::from_str(&r)).transpose()?.unwrap_or_default())
}
fn homeless(c: &Connection) -> Res<bool> {
    Ok(c.query_row("SELECT 1 FROM t3_machines WHERE k='home'", [], |_| Ok(())).optional()?.is_none())
}
fn leave(t: &Transaction, key: &str) -> Res<()> {
    // No id has a space in it, and most names do.
    let fits = |s: &str| !s.is_empty() && s.len() <= 200 && !s.contains(|c: char| c.is_control() || c.is_whitespace());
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
        let Kept { titles, only_live } = kept(&c)?;
        let mut rule = LeaveOut { titles, only_live, homeless: homeless(&c)?, ..Default::default() };
        let mut q = c.prepare("SELECT project,space FROM t3_projects")?;
        for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (project, space) = r?;
            if space.starts_with(OUT) {
                rule.projects.insert(project);
            } else {
                rule.placed.insert(project);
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
        t.execute("INSERT INTO t3_leave_out VALUES(1,?1) ON CONFLICT(one) DO UPDATE SET rule=?1", params![serde_json::to_string(&rule)?])?;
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
        for bad in ["", " ", "a\nb", "\u{1f}p", "The name of a project"] {
            assert_eq!(a.change_leave_out(&Change { only_live: Some(true), projects: vec![bad.into()], ..Default::default() }).unwrap_err().1, "bad_project", "{bad:?}");
        }
        let rule = a.leave_out().unwrap();
        assert!(rule.titles.len() == 2 && !rule.only_live && rule.projects.is_empty(), "nothing of what failed");
    }
}
