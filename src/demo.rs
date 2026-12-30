//! The living example: a made-up software team, shown until a real source of work arrives.
use crate::store::{Card, Column, Pull, Reason, Res, Source, State, Store, Worker};
use std::time::Duration;

/// Time between two steps of the story.
pub const BEAT: Duration = Duration::from_millis(3500);

const TEAM: [(&str, &str, &str); 5] = [("demo-maple", "Maple", "codex"), ("demo-comet", "Comet", "claude"), ("demo-biscuit", "Biscuit", "opencode"), ("demo-orbit", "Orbit", "cursor"), ("demo-juniper", "Juniper", "claude")];
const CARDS: [(&str, &str, &str, Column); 10] = [
    ("demo-1", "Pick the welcome message for new accounts", "Two versions are ready. One is short, one shows an example.", Column::You),
    ("demo-2", "Add a dark theme to the settings page", "Follow the system setting by default.", Column::Next),
    ("demo-3", "Fix the checkout test that fails on Mondays", "It compares dates in two time zones.", Column::Working),
    ("demo-4", "Make search ignore accents", "Typing \"cafe\" should also find \"café\".", Column::Working),
    ("demo-5", "Update the image library", "Waiting for the full test run.", Column::Waiting),
    ("demo-6", "Export invoices as CSV", "", Column::Next),
    ("demo-7", "Shrink the home page images", "", Column::Next),
    ("demo-8", "Write the release notes for version 2.4", "", Column::Next),
    ("demo-9", "Remove the old login screen", "", Column::Done),
    ("demo-10", "Show the delivery date on the order page", "", Column::Done),
];
fn project(id: &str) -> &'static str {
    match id {
        "demo-3" | "demo-6" | "demo-10" => "corner-shop",
        "demo-4" | "demo-8" => "field-guide",
        _ => "storefront",
    }
}

/// One step of the story: a card, where it goes, who is on it and what they are doing.
type Beat = (&'static str, Column, Option<(usize, State, &'static str)>, Option<Reason>);
const fn on(card: &'static str, who: usize, step: &'static str) -> Beat {
    (card, Column::Working, Some((who, State::Working, step)), None)
}
const fn done(card: &'static str) -> Beat {
    (card, Column::Done, None, None)
}
const STORY: &[Beat] = &[
    // The first thing to see: someone stopped, and it is up to you.
    ("demo-1", Column::You, Some((4, State::Waiting, "The short one, or the one with an example?")), Some(Reason::Input)),
    on("demo-3", 0, "Reproducing the failure"),
    on("demo-4", 1, "Reading the search index"),
    on("demo-3", 0, "Comparing the two time zones"),
    ("demo-5", Column::Waiting, Some((2, State::Waiting, "Waiting on the test run")), Some(Reason::Background)),
    on("demo-2", 3, "Listing the colors in use"),
    on("demo-3", 0, "Running the test 200 times"),
    done("demo-3"),
    on("demo-2", 3, "Drawing the dark palette"),
    on("demo-6", 0, "Reading the invoice format"),
    on("demo-5", 2, "Tests passed, updating the lock file"),
    ("demo-4", Column::You, Some((1, State::Waiting, "Should \"ß\" match \"ss\"?")), Some(Reason::Input)),
    done("demo-5"),
    on("demo-1", 4, "Using the short one"),
    on("demo-7", 2, "Measuring the page"),
    done("demo-1"),
    on("demo-4", 1, "Adding the last rule"),
    on("demo-7", 2, "Converting 14 images"),
    done("demo-4"),
    ("demo-6", Column::You, Some((0, State::Waiting, "The export stopped: disk full")), Some(Reason::Failed)),
    on("demo-8", 1, "Reading what was merged"),
    done("demo-7"),
    on("demo-6", 0, "Trying again with a smaller batch"),
    done("demo-2"),
    on("demo-8", 1, "Writing the summary"),
    done("demo-6"),
    done("demo-8"),
];

fn set(c: &mut Card, b: &Beat) {
    c.column = b.1;
    c.reason = b.3;
    c.agent = b.2.map(|(who, state, step)| {
        let (id, name, kind) = TEAM[who];
        Worker { id: id.into(), name: name.into(), kind: kind.into(), model: None, state, step: step.into() }
    });
    if b.1 == Column::Done {
        c.pulls.iter_mut().for_each(|p| p.state = Some("merged".into()));
    }
}
pub fn start(store: &Store) -> Res<()> {
    let cards = CARDS.iter().enumerate().map(|(n, (id, title, note, column))| {
        let mut c = Card::new(id.to_string(), Source::Demo, title.to_string(), *column);
        c.note = note.to_string();
        c.example = vec!["title".into(), "note".into()];
        c.project = Some(project(id).into());
        if n >= 2 {
            let state = if *column == Column::Done { "merged" } else { "open" };
            c.pulls = vec![Pull { url: format!("https://example.com/{}/pull/{}", project(id), 120 + n), state: Some(state.into()) }];
        }
        // Whoever starts on a card is already there when the example opens.
        if let Some(b) = STORY.iter().find(|b| b.0 == *id).filter(|b| b.1 == *column && b.2.is_some()) {
            set(&mut c, b);
        }
        c
    });
    store.purge(Source::Demo)?;
    store.mirror(Source::Demo, cards.collect())
}
/// Plays step `n` of the story; it starts over at the end.
pub fn play(store: &Store, n: usize) -> Res<()> {
    let n = n % (STORY.len() + 2);
    match STORY.get(n) {
        Some(b) => store.play(b.0, |c| set(c, b)),
        // The board rests for a beat before the story starts again.
        None if n == STORY.len() => Ok(()),
        None => start(store),
    }
}

/// Whether the example is on, and the clock that moves it.
pub struct Demo {
    store: std::sync::Arc<Store>,
    on: std::sync::atomic::AtomicBool,
    turn: std::sync::Mutex<()>,
}
impl Demo {
    /// The example opens by itself on a board that was never used.
    pub fn new(store: std::sync::Arc<Store>, force: bool, connected: bool) -> Res<Self> {
        let on = match store.setting("demo")?.as_deref() {
            _ if force => true,
            _ if connected => false,
            Some(v) => v == "on",
            None => store.count(None)? == 0,
        };
        let d = Self { store, on: false.into(), turn: Default::default() };
        if on {
            d.set(true)?;
        } else {
            d.store.purge(Source::Demo)?;
        }
        Ok(d)
    }
    pub fn on(&self) -> bool {
        self.on.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set(&self, on: bool) -> Res<()> {
        let _turn = crate::util::lock(&self.turn);
        if on != self.on() {
            self.store.set("demo", if on { "on" } else { "off" })?;
            // Before the news goes out: a page reads the board as soon as it hears, and would keep what it read.
            self.on.store(on, std::sync::atomic::Ordering::Relaxed);
            let done = if on { start(&self.store) } else { self.store.purge(Source::Demo) };
            if done.is_err() {
                self.on.store(!on, std::sync::atomic::Ordering::Relaxed);
            }
            done?;
        }
        Ok(())
    }
    pub fn beat(&self, n: usize) -> Res<()> {
        let _turn = crate::util::lock(&self.turn);
        if self.on() {
            play(&self.store, n)
        } else {
            Ok(())
        }
    }
}
