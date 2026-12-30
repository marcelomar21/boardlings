//! When two names look the same. A person chooses their own name at the account provider, so it proves nothing: this is where the board
//! notices one that reads as somebody else's, as a word of the board, or that it cannot compare. What it does about it is in `people.rs`.
//!
//! The tables of what looks like what are never complete. So they only decide between names of the Latin alphabet, and everything else is
//! `foreign`: a name that is not made of plain letters does not have to be found in any table to be noticed.
use crate::util::lock;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use unicode_normalization::{
    char::{canonical_combining_class, is_combining_mark},
    UnicodeNormalization,
};
use unicode_script::{Script, UnicodeScript};
use unicode_security::{skeleton, GeneralSecurityProfile};

/// What the page says where a name goes, and what somebody could pass for, as the whole name. In both languages of the page, and a test
/// reads them there. A longer name with one of these words is a name like any other, as `Dona Maria` is.
const WORDS: [&str; 54] = [
    "you",
    "você",
    "vocês",
    "vc",
    "me",
    "myself",
    "i",
    "eu",
    "mim",
    "owner",
    "owners",
    "dono",
    "dona",
    "donos",
    "guest",
    "guests",
    "convidado",
    "convidada",
    "convidados",
    "someone",
    "somebody",
    "anyone",
    "nobody",
    "alguém",
    "ninguém",
    "anonymous",
    "anônimo",
    "unknown",
    "desconhecido",
    "admin",
    "administrator",
    "administrador",
    "administradora",
    "moderator",
    "moderador",
    "moderadora",
    "agent",
    "agents",
    "agente",
    "agentes",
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
    "no longer here",
    "não está mais aqui",
];
/// And with one of these before it, as in `The board`.
const ARTICLES: [&str; 9] = ["the", "a", "an", "o", "os", "as", "um", "uma", "your"];
/// How the page calls a door, before its name.
pub const DOOR: [&str; 2] = ["Door ", "Porta "];
/// The board writes these around a name and next to it, and nobody writes them inside one.
const OURS: &str = "()[]{}<>·";
/// The signs that names have, and the one that a long name is cut with.
const SIGNS: &str = " .-'’\u{2bb}\u{2bc}…";

/// The class of the marks that go over the letter itself, as `\u{336}` does.
const OVERLAY: u8 = 1;
/// The sign for an l under a Lao letter, which goes with a vowel and a tone.
const LAO_L: char = '\u{ebc}';

fn bare(s: impl Iterator<Item = char>) -> String {
    s.nfkd().filter(|c| !is_combining_mark(*c)).collect()
}
/// The Latin letters that this one looks like, or itself. Some small letters, as the Cyrillic ones of `\u{43c}` and `\u{442}`, are in the
/// table only as a capital.
fn latin(c: char) -> String {
    let of = |c: String| bare(skeleton(&c));
    let (small, large) = (of(c.into()), of(c.to_uppercase().collect()));
    if !small.is_ascii() && large.is_ascii() {
        large
    } else {
        small
    }
}
/// How one character reads. What has no letter in it reads as nothing.
fn read(c: char) -> String {
    // The table is asked before the letter is made plain, since that turns some into others, and again after it. And what a round finds may be
    // a capital, or a letter that itself looks like another.
    let mut s = c.to_string();
    for _ in 0..3 {
        s = s.chars().map(latin).collect::<String>().to_lowercase();
    }
    let mut to = String::new();
    for c in s.chars().filter(|c| c.is_alphanumeric()) {
        match c {
            'i' | '1' => to.push('l'),
            '0' => to.push('o'),
            'w' => to.push_str("vv"),
            // As the table does with `m`, which it reads as `rn`.
            'd' => to.push_str("cl"),
            'ß' => to.push_str("ss"),
            // Letters of living alphabets that the table compares with nothing. A person reads them as the nearest one.
            'ŋ' => to.push('n'),
            'þ' => to.push('p'),
            'ə' | 'ǝ' => to.push('e'),
            'ĸ' => to.push('k'),
            c => to.push(c),
        }
    }
    to
}
fn reads(c: char) -> Cow<'static, str> {
    static ASCII: OnceLock<Vec<String>> = OnceLock::new();
    match ASCII.get_or_init(|| (0..128u8).map(|c| read(c.into())).collect()).get(c as usize) {
        Some(s) => s.as_str().into(),
        None => read(c).into(),
    }
}
/// Letters that are not of the Latin alphabet, or that no name is written with: small capitals, letters in circles, those of mathematics.
/// What is left all reads as a plain letter, so `Look::all` can compare it.
fn strange(c: char) -> bool {
    let fine = || match c.script() {
        Script::Latin => matches!(&*reads(c), s if !s.is_empty() && s.is_ascii()),
        // An accent, and not a line through the letter, which makes it another one.
        Script::Inherited => is_combining_mark(c) && canonical_combining_class(c) != OVERLAY,
        _ => c.is_ascii_digit(),
    };
    // The two of `Mª` and `Nº` are not for names of files and programs, which is what that list is about, and people do write them.
    !SIGNS.contains(c) && !"ªº".contains(c) && !(c.identifier_allowed() && fine())
}
/// What a name looks like.
#[derive(Debug, PartialEq)]
pub struct Look {
    /// Two names that a person would read as the same have the same one. Without capitals, accents, spaces, signs and what nobody sees, and
    /// with the letters of other alphabets, and the digits, as the Latin letter that they look like.
    pub all: String,
    /// Where each word begins in `all`, and its end.
    cuts: Vec<usize>,
    /// First and last name, or more.
    pub full: bool,
    /// The whole name is what the board itself calls somebody.
    pub reserved: bool,
    /// It has letters that are not of the Latin alphabet, or that names are not written with.
    pub foreign: bool,
}
impl Look {
    fn new(name: &str) -> Self {
        static OF_THE_BOARD: OnceLock<[HashSet<String>; 2]> = OnceLock::new();
        let plain = |s: &str| s.chars().map(reads).collect::<String>();
        let [words, articles] = OF_THE_BOARD.get_or_init(|| [WORDS.iter().map(|w| plain(w)).collect(), ARTICLES.iter().map(|w| plain(w)).collect()]);
        let (mut all, mut cuts, mut before) = (String::new(), vec![0], ' ');
        for c in name.chars().filter(|c| !is_combining_mark(*c)) {
            // `BoLima` and `Bo2` are two words too.
            let new = !before.is_alphanumeric() || before.is_lowercase() && c.is_uppercase() || before.is_numeric() != c.is_numeric();
            if new && cuts.last() != Some(&all.len()) {
                cuts.push(all.len());
            }
            all.push_str(&reads(c));
            before = c;
        }
        if cuts.last() != Some(&all.len()) {
            cuts.push(all.len());
        }
        let rest = cuts.get(1).map_or("", |n| &all[*n..]);
        Self {
            reserved: words.contains(&all) || words.contains(rest) && articles.contains(&all[..cuts[1]]),
            full: name.split([' ', '.']).filter(|w| w.contains(char::is_alphanumeric)).count() > 1,
            foreign: name.nfc().any(strange),
            all,
            cuts,
        }
    }
    /// Every run of whole words in it, up to `most` letters long, and how many words that is: `Bo Lima` in `Bo Lima Jr`.
    pub fn inside(&self, most: usize) -> impl Iterator<Item = (&str, usize)> {
        let cuts = &self.cuts;
        (0..cuts.len()).flat_map(move |a| (a + 1..cuts.len()).map(move |b| (cuts[a], cuts[b], b - a)).take_while(move |(a, b, _)| b - a <= most)).map(|(a, b, n)| (&self.all[a..b], n))
    }
}
/// The looks of names that were seen before. Working one out takes long, and the same names come back every time that something changes.
#[derive(Default)]
pub struct Looks(pub(crate) Mutex<HashMap<String, Arc<Look>>>);
impl Looks {
    pub fn of(&self, name: &str) -> Arc<Look> {
        if let Some(look) = lock(&self.0).get(name) {
            return look.clone();
        }
        // Nobody waits for this one meanwhile.
        let look = Arc::new(Look::new(name));
        lock(&self.0).insert(name.into(), look.clone());
        look
    }
    /// Forgets the names that nobody has any more, when they are most of it.
    pub fn only(&self, names: &HashSet<&str>) {
        let mut all = lock(&self.0);
        if all.len() > 2 * names.len() + 100 {
            all.retain(|name, _| names.contains(name.as_str()));
        }
    }
}
/// A name with nothing that the board writes itself: letters, digits, spaces and the few signs that names have. So what comes in brackets
/// after a name, and what comes after a dot, is always from the board. Of the accents over a letter only the first ones stay, each of them once:
/// a pile of them reaches into the lines around it.
pub fn own(name: &str) -> String {
    let sign = |c: char| SIGNS.contains(c);
    let ours = |s: &str| skeleton(s).any(|c| OURS.contains(c));
    let fine = |c: char| sign(c) || std::iter::once(c).nfkd().all(|d| d.is_alphanumeric() || is_combining_mark(d) || sign(d)) && !ours(c.encode_utf8(&mut [0; 4]));
    let mut pile = vec![];
    let s: String = name
        .nfc()
        .map(|c| if fine(c) { c } else { ' ' })
        .filter(|c| {
            if !is_combining_mark(*c) {
                pile = std::iter::once(*c).nfd().filter(|d| is_combining_mark(*d)).collect();
                return true;
            }
            // Two are what the Latin alphabet, the Arabic one and the Thai one need, and those of the classes 220 and 230 go one under or over the
            // other in any alphabet. Others have vowels that count as accents, and find a place around the letter. A Burmese letter may have
            // three consonants in it, two parts of a vowel and a tone.
            let most = match c.script() {
                Script::Inherited | Script::Thai => 2,
                _ if matches!(canonical_combining_class(*c), 220 | 230) => 2,
                Script::Lao if *c == LAO_L || pile.contains(&LAO_L) => 3,
                Script::Lao => 2,
                Script::Myanmar => 6,
                _ => 4,
            };
            let stays = pile.len() < most && !pile.contains(c);
            if stays {
                pile.push(*c);
            }
            stays
        })
        .collect();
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
    fn look(name: &str) -> String {
        Look::new(name).all
    }
    fn reserved(name: &str) -> bool {
        Look::new(name).reserved
    }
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
            ("Dora", "Clora"),
            ("Nadia", "Nac1ia"),
            ("Edu Prado", "EcIu Praclo"),
            ("\u{501}ora", "Clora"),
            ("Søren", "Soren"),
            ("Weiß", "Weiss"),
            // The table knows these only before they are made plain.
            ("Bo Lima", "B\u{2c9f} Lima"),
            ("Nico Reis", "\u{39d}\u{399}\u{3f9}\u{39f} Reis"),
            ("Lu Prado", "L\u{57d} Prado"),
            ("Cy Nunes", "\u{3f9}\u{3b3} Nunes"),
            ("Monica Souza", "\u{39c}\u{39f}\u{39d}\u{399}\u{3f9}\u{391} Souza"),
            // And these it does not know.
            ("Ana Souza", "A\u{14b}a Souza"),
            ("Pedro", "\u{de}edro"),
            ("Beto", "B\u{259}to"),
            ("Kate", "\u{138}ate"),
        ] {
            assert_eq!(look(a), look(b), "{a} {b:?}");
        }
        // This capital is not in the table at all, as others are not. The one who writes it is noticed for the alphabet: see `foreign`.
        assert!(look("\u{2c82}o Lima") != look("Bo Lima") && Look::new("\u{2c82}o Lima").foreign);
        for (a, b) in [("Ana Souza", "Ana Sousa"), ("Bo", "Bob"), ("\u{674e}\u{5a1c}", "\u{674e}\u{654f}")] {
            assert_ne!(look(a), look(b));
        }
        assert_eq!(look(" . - "), "");
    }
    #[test]
    fn whole_names_inside_a_longer_one() {
        let within = |name: &str, whole: &str| Look::new(name).inside(99).any(|(run, _)| run == look(whole));
        for name in ["Bo Lima Jr", "Bo Lima bo.lima", "BoLima Jr", "Bo LimaJr", "Bo Lima2", "The real B\u{43e} Lima", "B\u{2c9f} Lima \u{674e}", "Bo Lima"] {
            assert!(within(name, "Bo Lima"), "{name:?}");
        }
        for name in ["Bob Lima", "Bo Limar", "Lima Bo", "Bo de Lima", "Jumbo Lima"] {
            assert!(!within(name, "Bo Lima"), "{name:?}");
        }
        assert!(Look::new("Bo Lima").inside(3).all(|(run, words)| run.len() <= 3 && words == 1));
        for (name, full) in [("Bo Lima", true), ("bo.lima", true), ("Bo", false), ("Bo .", false), ("McBo", false), ("Ana-Lu", false)] {
            assert_eq!(Look::new(name).full, full, "{name:?}");
        }
    }
    #[test]
    fn names_that_are_not_of_plain_letters() {
        for name in [
            "\u{1d00}\u{274}\u{1d00} Souza",
            "An\u{430} Souza",
            "\u{41f}aul",
            "\u{418}\u{432}\u{430}\u{43d} \u{41f}\u{435}\u{442}\u{440}\u{43e}\u{432}",
            "\u{674e}\u{5a1c} Li",
            "\u{5d3}\u{5e0}\u{5d4}",
            "\u{938}\u{941}\u{928}\u{940}\u{932}",
            // In circles, in squares, wide, of mathematics, Roman numerals, an Egyptian one and a digit of another alphabet.
            "\u{24b7}\u{24de} Lima",
            "\u{1f131}\u{1f13e} Lima",
            "\u{ff22}\u{ff4f} Lima",
            "\u{1d401}\u{1d428} Lima",
            "Bo \u{2164}",
            "\u{13080} Lima",
            "Bo \u{662}",
            // A line through the letter, and a circle around it.
            "Bo\u{336} Lima",
            "Bo\u{20dd} Lima",
            "Bo\u{335} Lima",
            "Bo\u{338} Lima",
            "B\u{338}o Lima",
        ] {
            assert!(Look::new(name).foreign, "{name:?}");
        }
        for name in [
            "Ana Souza",
            "José da Conceição",
            "Jose\u{301} da Conceic\u{327}a\u{303}o",
            "Łucja",
            "Søren O’Neil-Ågren",
            "Þór Ægisson",
            "Əli Əliyev",
            "Kwaŋ",
            "Mª Souza",
            "Nº 2",
            "Đỗ Thị Hường",
            "Gülşen Işık",
            "Žofie Dvořáková",
            "Ka\u{2bb}iulani",
            "Weiß",
            "Œuvrard",
            "Dona Maria",
            "Bo 2",
            "Maria Antonieta da Conceição…",
        ] {
            assert!(!Look::new(name).foreign, "{name:?}");
        }
        // Nothing gets by that could not be compared: whatever is not foreign reads as plain letters, or is a sign or an accent.
        for c in (0..=0x10ffff).filter_map(char::from_u32).filter(|c| !strange(*c)) {
            let s = reads(c);
            assert!(s.is_ascii() && (!s.is_empty() || SIGNS.contains(c) || is_combining_mark(c)), "{c:?} {s:?}");
        }
    }
    #[test]
    fn the_words_of_the_board_are_nobodys_name() {
        for name in ["You", "Você", "VOCE", "Y o u", "\u{3a5}ou", "V\u{43e}c\u{ea}", "Eu", "Alguém", "Algu\u{435}m", "O painel", "The board", "THE B0ARD", "TheBoard", "0wner", "O dono", "A Dona", "an agent", "Door", "Porta"] {
            assert!(reserved(name), "{name:?}");
        }
        for name in ["Ana Souza", "Youssef", "Eunice", "Donato", "Agenor", "Portela", "Ivo", "Dona Maria", "Bruno Porta", "Marcos Bot", "Bia Agente", "Ana Dono", "The Ana", "Ana"] {
            assert!(!reserved(name), "{name:?}");
        }
        // Whatever the page says in the place of a name, in every language that it has.
        let page = include_str!("../web/strings.js");
        let said = |key: &str| -> Vec<&str> { page.split(&format!(" {key}: \"")).skip(1).map(|s| s.split('"').next().unwrap()).collect() };
        for key in ["byYou", "bySomeone", "byBoard", "door", "roleOwner", "roleGuest", "roleLeft"] {
            let all = said(key);
            assert_eq!(all.len(), 2, "{key}");
            assert!(all.iter().all(|s| reserved(s)), "{key}: {all:?}");
        }
        assert_eq!(said("byDoor"), DOOR.map(|d| format!("{d}{{name}}")));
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
            // A pile of accents, on a plain letter and on one that has two already. Two of them stay, and the same one only once.
            ("Bo\u{30d}\u{30d}\u{30d}\u{30d}\u{30d} Lima", "Bo\u{30d} Lima"),
            ("Bo\u{30d}\u{308}\u{301}\u{316} Lima", "Bo\u{316}\u{30d} Lima"),
            ("Th\u{1ebf}\u{30d}\u{316} Anh", "Th\u{1ebf} Anh"),
            // The same in Thai, with one tone, with four and with four vowels, and with marks of the Cyrillic, the Arabic and the Indian ones.
            ("\u{e17}\u{e35}\u{e48}\u{e17}\u{e39}\u{e49}", "\u{e17}\u{e35}\u{e48}\u{e17}\u{e39}\u{e49}"),
            ("\u{e17}\u{e35}\u{e49}\u{e49}\u{e49}\u{e49}\u{e17}\u{e39}\u{e39}\u{e39}\u{e39}", "\u{e17}\u{e35}\u{e49}\u{e17}\u{e39}"),
            ("\u{e17}\u{e34}\u{e35}\u{e36}\u{e37}", "\u{e17}\u{e34}\u{e35}"),
            ("\u{430}\u{2de0}\u{2de1}\u{2de2}\u{2de3}", "\u{430}\u{2de0}\u{2de1}"),
            ("\u{645}\u{6d6}\u{6d7}\u{6d8}\u{6d9}", "\u{645}\u{6d6}\u{6d7}"),
            ("\u{928}\u{941}\u{941}\u{941}\u{941}", "\u{928}\u{941}"),
            // Whole letters of Burmese and Hebrew, with three.
            ("\u{1019}\u{103c}\u{103d}\u{103e}", "\u{1019}\u{103c}\u{103d}\u{103e}"),
            // With four, five and all six that a syllable may need: a town, a secret, to make less, and one that nobody says.
            ("\u{1019}\u{103c}\u{102d}\u{102f}\u{1037}", "\u{1019}\u{103c}\u{102d}\u{102f}\u{1037}"),
            ("\u{101c}\u{103b}\u{103e}\u{102d}\u{102f}\u{1037}", "\u{101c}\u{103b}\u{103e}\u{102d}\u{102f}\u{1037}"),
            ("\u{101c}\u{103b}\u{103e}\u{1031}\u{102c}\u{1037}", "\u{101c}\u{103b}\u{103e}\u{1031}\u{102c}\u{1037}"),
            ("\u{101c}\u{103b}\u{103d}\u{103e}\u{1031}\u{102c}\u{1038}", "\u{101c}\u{103b}\u{103d}\u{103e}\u{1031}\u{102c}\u{1038}"),
            ("\u{1019}\u{102d}\u{102e}\u{102f}\u{1030}\u{1032}\u{1036}\u{103d}\u{103e}", "\u{1019}\u{102d}\u{102e}\u{102f}\u{1030}\u{1032}\u{1036}"),
            // To play and a drink, in Lao: the l under the letter, a vowel and a tone. Without that l, two.
            ("\u{eab}\u{ebc}\u{eb4}\u{ec9}\u{e99}", "\u{eab}\u{ebc}\u{eb4}\u{ec9}\u{e99}"),
            ("\u{ec0}\u{eab}\u{ebc}\u{ebb}\u{ec9}\u{eb2}", "\u{ec0}\u{eab}\u{ebc}\u{ebb}\u{ec9}\u{eb2}"),
            ("\u{e81}\u{eb4}\u{eb5}\u{ec9}\u{eca}", "\u{e81}\u{eb4}\u{eb5}"),
            ("\u{eab}\u{ebc}\u{eb4}\u{eb5}\u{eb6}\u{ec9}", "\u{eab}\u{ebc}\u{eb4}\u{eb5}"),
            ("\u{5e9}\u{5c1}\u{5bc}\u{5b8}\u{5dc}", "\u{5e9}\u{5c1}\u{5bc}\u{5b8}\u{5dc}"),
        ] {
            assert_eq!(own(name).nfd().collect::<String>(), want.nfd().collect::<String>(), "{name:?}");
        }
    }
    #[test]
    fn a_name_is_read_only_once() {
        let looks = Looks::default();
        let first = looks.of("Bo Lima");
        assert!(Arc::ptr_eq(&first, &looks.of("Bo Lima")));
        for n in 0..300 {
            looks.of(&format!("Bo {n}"));
        }
        looks.only(&["Bo Lima"].into());
        assert!(lock(&looks.0).len() == 1 && Arc::ptr_eq(&first, &looks.of("Bo Lima")));
    }
}
