//! Reads a value that comes right after its name, in the ways that programs write one. In doubt it reads too much: half of a
//! password that stays is worse than a word that goes.
use super::kind;

/// From the place where the name ends: where what goes begins and ends.
pub type Read = fn(&str, usize) -> Option<(usize, usize)>;

/// One word, or all that is in quotes, or the block of YAML that `|` and `>` begin.
pub fn value(t: &str, from: usize) -> Option<(usize, usize)> {
    let s = &t[from..];
    if s.starts_with(char::is_whitespace) || s.is_empty() {
        return None;
    }
    if let Some(end) = gone(s) {
        return Some((from, from + end));
    }
    if let Some(range) = block(t, from) {
        return Some(range);
    }
    if let Some(end) = quoted(s) {
        return Some((from, from + end));
    }
    // A list, as in `["x y", "z"]`, and the letters that code puts before a text, as in `b'x y'`.
    let word = |i: usize| s[i..].find(char::is_whitespace).map_or(s.len(), |n| i + n);
    let open = if s.starts_with(['[', '(', '{']) { s.len() - s.trim_start_matches(|c: char| "[({".contains(c) || c.is_whitespace()).len() } else { 0 };
    let start = open + letters(&s[open..]);
    // With a space after the `{`, a text that has its own value is a name, and not the value.
    let name = |end: usize| s[..open].contains(char::is_whitespace) && s[end..].trim_start().starts_with([':', '=']);
    let text = Some(start).filter(|n| *n > 0).and_then(|n| quoted(&s[n..]).map(|end| n + end)).filter(|end| !name(*end));
    let more = |end: usize| {
        let rest = s[end..].trim_start().strip_prefix(',')?.trim_start();
        quoted(rest).map(|n| s.len() - rest.len() + n).filter(|end| !s[*end..].trim_start().starts_with([':', '=']))
    };
    let end = text.map(|end| if open > 0 { std::iter::successors(Some(end), |end| more(*end)).last().unwrap_or(end) } else { end });
    Some((from, from + end.map_or(word(0), word)))
}
/// How many letters say what kind of text comes in the quotes after them.
fn letters(s: &str) -> usize {
    let n = s.bytes().take(3).take_while(|b| b.is_ascii_alphabetic() || b"@$".contains(b)).count();
    let mut known = ["b", "r", "u", "f", "e", "n", "l", "br", "rb", "fr", "rf", "@", "$", "$@", "@$"].iter().filter(|k| s[..n].eq_ignore_ascii_case(k));
    known.next().filter(|_| s[n..].starts_with(['"', '\'']) && inside(&s[n + 1..])).map_or(0, |k| k.len())
}
/// Whether what comes after a quote is in it, and not after its end.
fn inside(s: &str) -> bool {
    s.starts_with(|c: char| !c.is_whitespace() && !",;:)}]>/&\\|\"'".contains(c))
}
/// A value that has the rest of the line to itself, as in YAML.
pub fn line(t: &str, from: usize) -> Option<(usize, usize)> {
    let s = &t[from..];
    let end = gone(s).or_else(|| quoted(s)).unwrap_or_else(|| {
        let line = &s[..s.find('\n').unwrap_or(s.len())];
        line.find("\\n").into_iter().chain(line.find("\\r")).min().unwrap_or(line.len())
    });
    block(t, from).or(Some((from, from + end)))
}
/// What comes after the name of a header: to the end of the line, more often than not.
pub fn header(t: &str, from: usize) -> Option<(usize, usize)> {
    let s = &t[from..];
    let end = |s: &str| s.find('\n').unwrap_or(s.len());
    if let Some(range) = block(t, from) {
        return Some(range);
    }
    let object = || s.starts_with('{').then(|| s[1..].find(['{', '}'])).flatten().filter(|n| s[n + 1..].starts_with('}')).map(|n| n + 2);
    // The width of a line may come between the kind and the key.
    let kind_alone = || {
        let first = s[..end(s)].trim_end();
        let more = s.get(end(s) + 1..)?;
        let space = more.len() - more.trim_start_matches([' ', '\t']).len();
        ["bearer", "basic"].iter().any(|k| first.eq_ignore_ascii_case(k)).then(|| end(s) + 1 + space + more[space..].find(char::is_whitespace).unwrap_or(more.len() - space))
    };
    let to = gone(s).or_else(object).or_else(|| quoted(s)).or_else(kind_alone).unwrap_or(end(s));
    (to > 0).then_some((from, from + to))
}
/// Only what is in quotes.
pub fn text(t: &str, from: usize) -> Option<(usize, usize)> {
    let start = from + letters(&t[from..]);
    quoted(&t[start..]).map(|n| (from, start + n))
}
/// The second and last of a pair: `'x')`. When its quotes never close, the rest of the line.
pub fn last(t: &str, from: usize) -> Option<(usize, usize)> {
    let end = |to: usize| t[to..].trim_start_matches([' ', '\t']);
    text(t, from).filter(|(_, to)| end(*to).starts_with(')') || t[*to..].starts_with('\n') || *to == t.len())
}

/// A piece that already went, with what was glued to it.
fn gone(s: &str) -> Option<usize> {
    let first = s.chars().next().filter(|c| kind(*c).is_some())?.len_utf8();
    Some(s[first..].find(|c: char| c.is_whitespace() || ",;&\"'}])\\".contains(c)).map_or(s.len(), |n| first + n))
}
/// What is in quotes, or the rest of the line when they never close.
fn quoted(s: &str) -> Option<usize> {
    let sign = s.trim_start_matches('\\').starts_with(['"', '\'']);
    sign.then(|| closed(s).unwrap_or_else(|| if s.starts_with("\"\"\"") || s.starts_with("'''") { s.len() } else { s.find('\n').unwrap_or(s.len()) }))
}
/// To the end of what is in quotes, with the ones that are glued to them: `'x'"y z"`. When a word is glued, as in `"x "y z""`,
/// nobody can say which quote is the last one: then it goes to the end of the line.
fn closed(s: &str) -> Option<usize> {
    let mut end = pair(s)?;
    while s[end..].starts_with(['"', '\'']) && inside(&s[end + 1..]) {
        end += pair(&s[end..]).unwrap_or_else(|| s[end..].find('\n').unwrap_or(s.len() - end));
    }
    let word = s[end..].starts_with(char::is_alphanumeric);
    Some(if word { end + s[end..].find('\n').unwrap_or(s.len() - end) } else { end })
}
/// One pair of quotes. A quote may be inside them, written as `\"`, `""` or, in a shell, `'\''`.
fn pair(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let deep = b.iter().take_while(|c| **c == b'\\').count();
    let q = *b.get(deep).filter(|q| b"\"'".contains(q))?;
    let line = s.find('\n').unwrap_or(s.len());
    for sign in ["\"\"\"", "'''"] {
        if let Some(rest) = s.strip_prefix(sign) {
            return rest.find(sign).map(|n| n + 6);
        }
    }
    // `""x y""`, as a table with commas writes it.
    for sign in ["\"\"", "''"] {
        let rest = s[..line].strip_prefix(sign).filter(|r| inside(r));
        if let Some(n) = rest.and_then(|r| r.find(sign)) {
            return Some(n + 4);
        }
    }
    let mut i = deep + 1;
    while i < line {
        let slashes = b[i..line].iter().take_while(|c| **c == b'\\').count();
        i += slashes;
        if b.get(i) != Some(&q) || i >= line {
            i += 1;
            continue;
        }
        // More slashes than the first quote had: it is part of what is written.
        let inside = if deep == 0 { slashes % 2 == 1 } else { slashes > deep };
        if inside || deep == 0 && b.get(i + 1) == Some(&q) {
            i += if inside { 1 } else { 2 };
        } else if deep == 0 && q == b'\'' && b[i..].starts_with(b"'\\''") {
            i += 4;
        } else {
            return Some(i + 1);
        }
    }
    None
}
/// `|` and `>` say that the value is on the next lines, further in than its name. The first of them goes whatever it is, except
/// for the place where an error happened.
fn block(t: &str, from: usize) -> Option<(usize, usize)> {
    let rest = t[from..].strip_prefix(['|', '>'])?.trim_start_matches(|c: char| "+-".contains(c) || c.is_ascii_digit()).trim_start_matches([' ', '\t']);
    let rest = if rest.starts_with('#') { &rest[rest.find('\n').into_iter().chain(rest.find("\\n")).min()?..] } else { rest };
    // The line may end with the sign for its end, when all of it is inside another text.
    let sign = ["\n", "\\n"].into_iter().find(|n| rest.starts_with(n))?;
    let inner = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let line = &t[t[..from].rfind(sign).map_or(0, |i| i + sign.len())..from];
    let name = line.len() - line.trim_start_matches([' ', '\t', '-']).len();
    let (mut at, mut found) = (t.len() - rest.len() + sign.len(), None);
    while at < t.len() {
        let end = t[at..].find(sign).into_iter().chain(t[at..].find('\n')).min().map_or(t.len(), |n| at + n);
        let l = &t[at..end];
        if !l.trim().is_empty() {
            let trace = found.is_none() && l.trim_start().starts_with("at ");
            if trace || found.is_some() && inner(l) <= name {
                break;
            }
            found = Some((found.map_or(at + inner(l), |f: (usize, usize)| f.0), end));
        }
        at = end + if t[end..].starts_with('\n') { 1 } else { sign.len() };
    }
    found
}
