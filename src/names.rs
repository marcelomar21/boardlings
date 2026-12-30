//! When two names look the same. A person chooses their own name at the account provider, so it proves nothing: this is where the board
//! notices one that reads as somebody else's, as a word of the board, or that cannot be compared. What it does about it is in `people.rs`.
use std::collections::HashSet;
use std::sync::OnceLock;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
use unicode_script::{Script, UnicodeScript};
use unicode_security::{skeleton, MixedScript};

/// What the page says where a name goes, and what somebody could pass for. In both languages of the page, and a test reads them there.
/// A name with any of these words is one of them, as `Ana, owner` is.
const WORDS: [&str; 37] = [
    "you",
    "você",
    "voce",
    "vocês",
    "owner",
    "owners",
    "dono",
    "dona",
    "donos",
    "guest",
    "guests",
    "convidado",
    "convidada",
    "someone",
    "somebody",
    "anyone",
    "alguém",
    "admin",
    "administrator",
    "administrador",
    "administradora",
    "moderator",
    "moderador",
    "agent",
    "agente",
    "bot",
    "door",
    "porta",
    "board",
    "painel",
    "boardlings",
    "system",
    "sistema",
    "official",
    "oficial",
    "support",
    "suporte",
];
/// And these only when they are the whole name.
const PHRASES: [&str; 14] = ["me", "myself", "i", "eu", "mim", "vc", "nobody", "ninguém", "anonymous", "anônimo", "unknown", "desconhecido", "no longer here", "não está mais aqui"];
/// The board writes these around a name and next to it, and nobody writes them inside one.
const OURS: &str = "()[]{}<>·";

fn bare(s: impl Iterator<Item = char>) -> String {
    s.nfkd().filter(|c| !is_combining_mark(*c)).collect()
}
/// The Latin letters that this one looks like, or itself. Some small letters, as the Cyrillic ones of `\u{43c}` and `\u{442}`, are the capital made small.
fn latin(c: char) -> String {
    let of = |c: String| bare(skeleton(&c));
    let (small, large) = (of(c.into()), of(c.to_uppercase().collect()));
    if !small.is_ascii() && large.is_ascii() {
        large
    } else {
        small
    }
}
/// What a name looks like: two that a person would read as the same have the same one. Without capitals, accents, spaces, signs and what
/// nobody sees, and with the letters of other alphabets, and the digits, as the Latin letter that they look like.
pub fn look(name: &str) -> String {
    // Twice: some letters look like a Latin one only as a capital, and others only as a small one.
    let mut s = bare(name.chars());
    for _ in 0..2 {
        s = s.chars().map(latin).collect::<String>().to_lowercase();
    }
    let s: String = s
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| {
            if matches!(c, 'i' | '1') {
                'l'
            } else if c == '0' {
                'o'
            } else {
                c
            }
        })
        .collect();
    s.replace("vv", "w").replace('ß', "ss")
}
fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_alphanumeric() && !is_combining_mark(c)).filter(|w| !w.is_empty())
}
/// Two alphabets in one word, or a rare Latin letter that looks like none of the common ones: there is no telling what it reads as.
pub fn unclear(name: &str) -> bool {
    words(name).any(|w| !w.is_single_script()) || bare(name.chars()).chars().any(|c| c.script() == Script::Latin && !(c.is_ascii() || matches!(look(&c.to_string()).as_str(), l if !l.is_empty() && l.is_ascii())))
}
/// A word that the board itself uses for somebody.
pub fn reserved(name: &str) -> bool {
    static ALL: OnceLock<(HashSet<String>, HashSet<String>)> = OnceLock::new();
    let (one, whole) = ALL.get_or_init(|| (WORDS.iter().map(|w| look(w)).collect(), PHRASES.iter().map(|w| look(w)).collect()));
    let all = look(name);
    one.contains(&all) || whole.contains(&all) || words(name).any(|w| one.contains(&look(w)))
}
/// Somebody else's whole name, first and last, with something before or after it: `Ana Souza from the studio` for `Ana Souza`.
pub fn within(name: &str, whole: &str) -> bool {
    let (name, whole): (Vec<_>, Vec<_>) = (words(name).map(look).collect(), words(whole).map(look).collect());
    whole.len() > 1 && name.windows(whole.len()).any(|w| w == whole)
}
/// A name with nothing that the board writes itself: letters, digits, spaces and the few signs that names have. So what comes in brackets
/// after a name, and what comes after a dot, is always from the board.
pub fn own(name: &str) -> String {
    let sign = |c: char| " .'’-".contains(c);
    let ours = |s: &str| skeleton(s).any(|c| OURS.contains(c));
    let fine = |c: char| sign(c) || std::iter::once(c).nfkd().all(|d| d.is_alphanumeric() || is_combining_mark(d) || sign(d)) && !ours(c.encode_utf8(&mut [0; 4]));
    let s: String = name.chars().map(|c| if fine(c) { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().any(char::is_alphanumeric) {
        s
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_that_look_the_same() {
        for name in [
            "ANA SOUZA",
            "ana.souza",
            "Aná  Souzã",
            "Ana\u{200b} Sou\u{2060}za",
            "AnaSouza",
            "Ana S0uza",
            // Letters of the Cyrillic, Greek and Cherokee alphabets, alone and mixed.
            "\u{410}n\u{430} S\u{43e}uz\u{430}",
            "\u{391}na Souza",
            "Ana \u{405}ouza",
            "Ana \u{13da}ouza",
            "\u{410}N\u{410} S\u{41e}UZ\u{410}",
            // Mathematical, wide and circled ones.
            "\u{1d400}\u{1d427}\u{1d41a} Souza",
            "\u{ff21}\u{ff4e}\u{ff41} Souza",
            "\u{24d0}\u{24dd}\u{24d0} Souza",
        ] {
            assert_eq!(look(name), look("Ana Souza"), "{name:?}");
        }
        for (a, b) in [
            ("Bia", "\u{412}\u{406}\u{410}"),
            ("Tom", "\u{422}\u{43e}\u{43c}"),
            ("Tomo", "\u{442}\u{43e}\u{43c}\u{43e}"),
            ("Juniper", "\u{408}uni\u{440}er"),
            ("Alice", "AIice"),
            ("Milo", "Mi1o"),
            ("Carmo", "Carrno"),
            ("Wanda", "VVanda"),
            ("Søren", "Soren"),
            ("Weiß", "Weiss"),
        ] {
            assert_eq!(look(a), look(b), "{a} {b:?}");
        }
        for (a, b) in [("Ana Souza", "Ana Sousa"), ("Bo", "Bob"), ("\u{674e}\u{5a1c}", "\u{674e}\u{654f}")] {
            assert_ne!(look(a), look(b));
        }
        assert_eq!(look(" . - "), "");
        assert!(within("Ana Souza 2", "Ana Souza") && within("The real \u{410}na S\u{43e}uza", "Ana Souza") && within("Ana Souza ana.souza", "Ana Souza"));
        assert!(!within("Mariana Souza", "Ana Souza") && !within("Ana Lima", "Ana") && !within("Ana", "Ana Souza"));
    }
    #[test]
    fn names_that_nobody_can_compare() {
        for name in ["\u{1d00}\u{274}\u{1d00} Souza", "An\u{430} Souza", "\u{41f}aul"] {
            assert!(unclear(name), "{name:?}");
        }
        for name in [
            "Ana Souza",
            "José da Conceição",
            "Łucja",
            "Søren O’Neil-Ågren",
            "\u{418}\u{432}\u{430}\u{43d} \u{41f}\u{435}\u{442}\u{440}\u{43e}\u{432}",
            "\u{674e}\u{5a1c} Li",
            "\u{5d3}\u{5e0}\u{5d4}",
            "\u{938}\u{941}\u{928}\u{940}\u{932}",
            "Bo 2",
        ] {
            assert!(!unclear(name), "{name:?}");
        }
    }
    #[test]
    fn the_words_of_the_board_are_nobodys_name() {
        for name in ["You", "Você", "VOCE", "Y o u", "\u{3a5}ou", "V\u{43e}c\u{ea}", "Eu", "Alguém", "Algu\u{435}m", "O painel", "The board", "Ana Souza owner", "Ana Souza - Dona", "0wner", "Door shop", "Porta shop", "an agent"] {
            assert!(reserved(name), "{name:?}");
        }
        for name in ["Ana Souza", "Youssef", "Eunice", "Donato", "Agenor", "Portela", "Ivo"] {
            assert!(!reserved(name), "{name:?}");
        }
        // Whatever the page says in the place of a name, in every language that it has.
        let page = include_str!("../web/strings.js");
        for key in ["byYou", "bySomeone", "byBoard", "byDoor", "roleOwner", "roleGuest", "roleLeft"] {
            let all: Vec<&str> = page.split(&format!(" {key}: \"")).skip(1).map(|s| s.split('"').next().unwrap()).collect();
            assert_eq!(all.len(), 2, "{key}");
            for said in all {
                assert!(reserved(&said.replace("{name}", "shop")), "{key}: {said}");
            }
        }
    }
    #[test]
    fn nobody_writes_what_the_board_writes() {
        for (name, want) in [
            ("Ana Souza (ana.souza)", "Ana Souza ana.souza"),
            ("Ana Souza \u{ff08}ana\u{ff09}", "Ana Souza ana"),
            ("Ana Souza \u{3014}ana\u{3015} [x] {y}", "Ana Souza ana x y"),
            ("Ana Souza · Owner", "Ana Souza Owner"),
            ("Ana Souza \u{a78f} Owner", "Ana Souza Owner"),
            ("Ana Souza \u{2022} Owner, \u{2474}", "Ana Souza Owner"),
            ("Ana\u{1427}Owner", "Ana Owner"),
            ("D’Ávila-Lima Jr.", "D’Ávila-Lima Jr."),
            ("\u{938}\u{941}\u{928}\u{940}\u{932}", "\u{938}\u{941}\u{928}\u{940}\u{932}"),
            ("(\u{1f33b})", ""),
            (" - . ", ""),
        ] {
            assert_eq!(own(name), want, "{name:?}");
        }
    }
}
