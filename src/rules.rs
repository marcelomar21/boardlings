//! What a space asks of its cards: what a card for an agent has to say, and which cards only the person can settle.
//! Where a card shows is worked out here each time it is read, never stored, so a new rule holds at once for every card.
use crate::store::{fail, squeeze, text, Actor, Audience, Card, Column, Fail, Res, Source, Why};
use crate::util::clip;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Where the rules are kept, in the settings of the space.
pub const SETTING: &str = "rules";
/// Where the tags that the board leaves out are kept. Apart from the others: version 0.4.0 writes those again, and only with what it knows.
pub const HIDDEN: &str = "hidden-tags";
/// The two of them, as they are in the file.
pub type Kept = [Option<String>; 2];
pub const NAME: usize = 80;
pub const TAG: usize = 30;
const ASKS: usize = 6;
const ASK_NAME: usize = 40;
const EXAMPLE: usize = 200;
const HIDES: usize = 30;
/// Questions every space can ask. The page has them in the language of the person, by the id.
pub const KNOWN: [(&str, &str, &str); 3] = [
    ("context", "Context", "Customers ask for the opening hours by phone. The page does not show them."),
    ("deliver", "What to deliver", "A page with the opening hours, linked from the menu."),
    ("check", "How to check", "Open the page on a phone: the hours of the seven days are there."),
];
/// What a space asks until somebody chooses.
const FACTORY: &str = "deliver";

/// Something a card for an agent has to say. The known ones have no words of their own here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: String,
    pub name: Option<String>,
    pub example: Option<String>,
}
impl Ask {
    fn known(id: &str) -> Option<Self> {
        KNOWN.iter().any(|k| k.0 == id).then(|| Self { id: id.into(), name: None, example: None })
    }
    pub fn name(&self) -> &str {
        self.name.as_deref().or(KNOWN.iter().find(|k| k.0 == self.id).map(|k| k.1)).unwrap_or(&self.id)
    }
    pub fn example(&self) -> Option<&str> {
        self.example.as_deref().or(KNOWN.iter().find(|k| k.0 == self.id).map(|k| k.2))
    }
    fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name(), "example": self.example(), "own": self.name.is_some() })
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rules {
    /// The person the board belongs to, as written on the cards.
    pub owner: Option<String>,
    /// The tag that says that a card needs a person.
    person_tag: Option<String>,
    /// `None`: nobody chose yet.
    asks: Option<Vec<Ask>>,
    /// Finishing a card takes a link or a sentence that shows it.
    pub proof: bool,
    /// Tags that do not show on a closed card: a whole one, or how it begins, with `*` at the end.
    #[serde(skip)]
    hidden: Vec<String>,
}
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Rules {
    pub fn parse([rules, hidden]: &Kept) -> Res<Self> {
        let mut r: Self = rules.as_deref().map(serde_json::from_str).transpose()?.unwrap_or_default();
        r.hidden = hidden.as_deref().map(serde_json::from_str).transpose()?.unwrap_or_default();
        Ok(r)
    }
    pub fn kept(&self) -> Res<Kept> {
        let hidden = (!self.hidden.is_empty()).then(|| serde_json::to_string(&self.hidden)).transpose()?;
        Ok([Some(serde_json::to_string(self)?), hidden])
    }
    pub fn asks(&self) -> Vec<Ask> {
        self.asks.clone().unwrap_or_else(|| Ask::known(FACTORY).into_iter().collect())
    }
    /// Somebody chose what to ask, so a card an agent makes without saying who it is for has to say it too.
    pub fn chosen(&self) -> bool {
        self.asks.is_some()
    }
    pub fn json(&self) -> Value {
        json!({ "owner": self.owner, "personTag": self.person_tag, "asks": self.asks().iter().map(Ask::json).collect::<Vec<_>>(), "proof": self.proof, "hiddenTags": self.hidden })
    }
    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }
    /// Changes the fields that were sent.
    pub fn change(&mut self, body: &Value) -> Res<()> {
        let Some(o) = body.as_object() else { return fail(400, "bad_json", "Send a JSON object.") };
        for (k, v) in o {
            match k.as_str() {
                "owner" => self.owner = Some(squeeze(v, "The name", NAME)?).filter(|s| !s.is_empty()),
                "personTag" => self.person_tag = tag(v)?,
                "asks" => self.asks = Some(asks(v, &self.asks())?),
                "proof" => self.proof = v.as_bool().ok_or(Fail(422, "bad_field", "proof is true or false.".into()))?,
                "hiddenTags" => self.hidden = hidden(v)?,
                _ => return Err(Fail(422, "unknown_field", format!("{} cannot be written.", clip(k, 40)))),
            }
        }
        Ok(())
    }

    /// It waits for the person: the tag says so, and the person is the one in charge.
    pub fn only_you(&self, c: &Card) -> bool {
        let (Some(owner), Some(tag), Some(who)) = (&self.owner, &self.person_tag, &c.more.assignee) else { return false };
        same(owner, who) && c.more.tags.iter().any(|t| same(t, tag))
    }
    /// The person and the tag are still the same ones. A card was passed on to the agents about these two.
    pub fn same_person(&self, old: &Rules) -> bool {
        let equal = |a: &Option<String>, b: &Option<String>| a.as_deref().map(str::to_lowercase) == b.as_deref().map(str::to_lowercase);
        equal(&self.owner, &old.owner) && equal(&self.person_tag, &old.person_tag)
    }
    /// The same, unless the person passed it on to the agents.
    fn held(&self, c: &Card) -> bool {
        self.only_you(c) && !c.more.said
    }
    fn missing(&self, c: &Card) -> Vec<Ask> {
        if c.more.audience != Some(Audience::Agent) {
            return vec![];
        }
        self.asks().into_iter().filter(|a| !c.more.brief.contains_key(&a.id)).collect()
    }
    /// The card as everyone sees it.
    pub fn shown(&self, stored: &Card) -> Card {
        let mut c = stored.clone();
        c.more.said = false;
        if !c.read_only && matches!(c.column, Column::You | Column::Next) {
            c.missing = self.missing(stored).into_iter().map(|a| a.id).collect();
            c.why = self.held(stored).then_some(Why::OnlyYou);
            if c.why.is_some() || !c.missing.is_empty() {
                c.column = Column::You;
            }
        }
        c
    }

    // ---- what an agent and a guest may do ----
    // These take the card as it is stored, and hold in every column: also for one that waits, one that an earlier version
    // moved, and one that became the person's while an agent was on it.
    /// Refuses a card that somebody else has to settle, or that an agent cannot take yet.
    pub fn open_to(&self, who: &Actor, c: &Card) -> Res<()> {
        match who {
            Actor::You(_) => Ok(()),
            Actor::Guest(_) => self.open_to_guests(c),
            Actor::Agent(_) | Actor::Door(_) => self.open_to_agents(c),
        }
    }
    fn open_to_guests(&self, c: &Card) -> Res<()> {
        if self.held(c) {
            return fail(409, "only_you", "Only the person can settle this card. You can comment on it, but not start it, finish it or change what makes it theirs.");
        }
        Ok(())
    }
    /// Refuses a card that an agent can neither start nor finish.
    pub fn open_to_agents(&self, c: &Card) -> Res<()> {
        self.open_to_guests(c)?;
        let missing: Vec<String> = self.missing(c).iter().map(|a| format!("brief.{} ({})", a.id, a.name())).collect();
        if !missing.is_empty() {
            return Err(Fail(409, "draft", format!("This card is a draft. Before an agent starts or finishes it, it has to say: {}.", missing.join(", "))));
        }
        Ok(())
    }
    /// After this change, what the person has to settle is still there for them to settle. What shows that it is done is theirs to say too.
    fn stays_theirs(&self, old: &Card, new: &Card, sent: Option<Column>) -> bool {
        let from = self.shown(old).column;
        new.more.proof == old.more.proof && self.held(new) && back(from, self.shown(new).column) && sent.is_none_or(|c| back(from, c))
    }
    /// Refuses a change by a guest that would settle a card for the person, or take it away from them.
    pub fn guest_may(&self, old: &Card, new: &Card, sent: Option<Column>) -> Res<()> {
        if self.stays_theirs(old, new, sent) {
            return Ok(());
        }
        self.open_to_guests(old)
    }
    /// Refuses a change by an agent that would take a card away from the person, or out of being a draft by any way but
    /// answering. `sent`: the column it asked for.
    pub fn agent_may(&self, old: &Card, new: &Card, sent: Option<Column>) -> Res<()> {
        let (was, is) = (old.more.audience, new.more.audience);
        if was.is_some() && is.is_none() {
            return fail(409, "for_stays", "An agent cannot take away who the card is for.");
        }
        if was != is && is == Some(Audience::Agent) && (was.is_some() || old.source != Source::Agent) {
            return fail(409, "for_person", "Only the person can say that this card is for an agent.");
        }
        if self.held(old) && !self.stays_theirs(old, new, sent) {
            return self.open_to_agents(old);
        }
        // Once it says everything it goes to `next` by itself.
        let (from, to) = (self.shown(old).column, self.shown(new).column);
        let only_answered = new.more.proof == old.more.proof && is == was && (back(from, to) || to == Column::Next && from != Column::Done);
        if !self.missing(old).is_empty() && !only_answered {
            return self.open_to_agents(old);
        }
        Ok(())
    }
}
/// To the person it can always go, except from `done`: that would undo what the person finished, with its proof.
fn back(from: Column, to: Column) -> bool {
    to == from || to == Column::You && from != Column::Done
}
/// Can an agent take this card, as `shown` left it? What a person wrote down for themselves never can.
pub fn ready(c: &Card) -> bool {
    let agents = c.more.audience.map_or(c.source == Source::Agent, |a| a == Audience::Agent);
    c.column == Column::Next && agents && c.agent.is_none() && matches!(c.source, Source::You | Source::Agent)
}
pub fn tag(v: &Value) -> Res<Option<String>> {
    let s = squeeze(v, "A tag", TAG)?;
    if s.contains(',') {
        return fail(422, "bad_tag", "A tag has no comma.");
    }
    Ok(Some(s).filter(|s| !s.is_empty()))
}
fn hidden(v: &Value) -> Res<Vec<String>> {
    let empty = vec![];
    let list = match v {
        Value::Null => &empty,
        Value::Array(l) => l,
        _ => return fail(422, "bad_field", "hiddenTags has to be a list."),
    };
    let mut all: Vec<String> = vec![];
    for v in list {
        // One sentence for both limits: whoever typed them all in one field reads it.
        let one = tag(v).map_err(|e| if e.1 == "too_long" { too_much() } else { e })?;
        if let Some(t) = one.filter(|t| !all.iter().any(|a| same(a, t))) {
            all.push(t);
        }
    }
    if all.len() > HIDES {
        return Err(too_much());
    }
    Ok(all)
}
fn too_much() -> Fail {
    Fail(422, "bad_hidden", format!("A space hides up to {HIDES} tags, each of up to {TAG} characters."))
}
fn asks(v: &Value, old: &[Ask]) -> Res<Vec<Ask>> {
    let Some(list) = v.as_array() else { return fail(422, "bad_field", "asks has to be a list.") };
    if list.len() > ASKS {
        return Err(Fail(422, "too_many_asks", format!("A space asks for up to {ASKS} things.")));
    }
    let mut all: Vec<Ask> = vec![];
    for v in list {
        let id = v.as_str().or(v["id"].as_str()).unwrap_or("");
        let ask = match Ask::known(id) {
            Some(a) => a,
            None => {
                let name = squeeze(&v["name"], "The name of a question", ASK_NAME)?;
                if name.is_empty() {
                    return fail(422, "no_ask_name", "Give each question a name.");
                }
                // The id stays when the name changes, so what the cards already say is not lost.
                let id = match old.iter().find(|a| a.name() == name) {
                    _ if !id.is_empty() => id.into(),
                    Some(a) => a.id.clone(),
                    None => free_id(&name, |id| all.iter().chain(old).any(|a| a.id == id)),
                };
                let well = id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
                if !well {
                    return fail(422, "bad_field", "The id of a question has lowercase letters, numbers and dashes.");
                }
                Ask { id, name: Some(name), example: Some(text(&v["example"], "The example", EXAMPLE)?).filter(|s| !s.is_empty()) }
            }
        };
        if all.iter().any(|a| a.id == ask.id || same(a.name(), ask.name())) {
            return fail(422, "same_ask", "Two questions have the same name.");
        }
        all.push(ask);
    }
    Ok(all)
}
/// An id for a new question, from its name. Never one of the known ones, which have words of their own.
fn free_id(name: &str, used: impl Fn(&str) -> bool) -> String {
    let base = crate::spaces::slug(name);
    let all = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}")));
    all.into_iter().find(|id| Ask::known(id).is_none() && !used(id)).unwrap_or(base)
}
