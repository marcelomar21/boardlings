#![allow(dead_code)]
#[path = "../../src/scrub.rs"]
mod scrub;
mod one;
mod two;
mod util {
    pub fn clip(s: &str, _: usize) -> String {
        s.into()
    }
}
use std::io::{Read, Write};
// Texts apart by \u{1}. For each: the three answers, apart by \u{2}, and the milliseconds of the new one when slow.
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let texts: Vec<&str> = s.split('\u{1}').collect();
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let size = texts.len().div_ceil(n);
    let out: Vec<String> = std::thread::scope(|scope| {
        let all: Vec<_> = texts
            .chunks(size)
            .map(|c| {
                scope.spawn(move || {
                    c.iter()
                        .map(|t| {
                            let old = |r: Option<String>| r.unwrap_or("REFUSED".into());
                            let at = std::time::Instant::now();
                            let new = std::panic::catch_unwind(|| scrub::clean(t).map(|c| c.text)).unwrap_or(Some("PANIC".into()));
                            let took = at.elapsed().as_millis();
                            format!("{}\u{2}{}\u{2}{}\u{2}{took}", old(one::clean(t).map(|c| c.text)), old(two::clean(t).map(|c| c.text)), old(new))
                        })
                        .collect::<Vec<_>>()
                        .join("\u{1}")
                })
            })
            .collect();
        all.into_iter().map(|h| h.join().unwrap()).collect()
    });
    std::io::stdout().write_all(out.join("\u{1}").as_bytes()).unwrap();
}
