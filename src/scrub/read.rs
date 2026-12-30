//! Reads a value that comes right after its name, in the ways that programs write one. In doubt it reads too much: half of a
//! password that stays is worse than a word that goes.
use super::kind;
use std::cell::Cell;

/// A text, and where the word and the line that were seen last end. A text with a thousand names in one line would take
/// a thousand times longer without them.
pub struct Page<'a> {
    pub text: &'a str,
    word: Cell<(usize, usize)>,
    line: Cell<(usize, usize)>,
    /// The end of a line, and the last `)` in it.
    closing: Cell<(usize, Option<usize>)>,
}
impl<'a> Page<'a> {
    pub fn of(text: &'a str) -> Self {
        // An end before its start: nothing was seen.
        Self { text, word: Cell::new((1, 0)), line: Cell::new((1, 0)), closing: Cell::new((0, None)) }
    }
    fn end(&self, seen: &Cell<(usize, usize)>, from: usize, is: fn(char) -> bool) -> usize {
        let (start, end) = seen.get();
        if (start..=end).contains(&from) {
            return end;
        }
        let end = self.text[from..].find(is).map_or(self.text.len(), |n| from + n);
        seen.set((from, end));
        end
    }
    fn word(&self, from: usize) -> usize {
        self.end(&self.word, from, char::is_whitespace)
    }
    fn line(&self, from: usize) -> usize {
        self.end(&self.line, from, |c| c == '\n')
    }
    fn closing(&self, from: usize) -> Option<usize> {
        let end = self.line(from);
        if self.closing.get().0 != end {
            self.closing.set((end, self.text[from..end].rfind(')').map(|n| from + n)));
        }
        self.closing.get().1.filter(|n| *n >= from)
    }
}
/// From the place where the name ends: where what goes begins and ends.
pub type Read = fn(&Page, usize) -> Option<(usize, usize)>;

/// One word, or all that is in quotes, or the block of YAML that `|` and `>` begin.
pub fn value(p: &Page, from: usize) -> Option<(usize, usize)> {
    let s = &p.text[from..];
    if s.starts_with(char::is_whitespace) || s.is_empty() {
        return None;
    }
    if let Some(range) = block(p, from).or_else(|| after_note(p, from, value)) {
        return Some(range);
    }
    if let Some(end) = gone(p, from).or_else(|| quoted(p, from)) {
        // The class of a field in PHP, `"password":"Db":private]`, and not its value: that one is after the `]`.
        let seen = [":private]", ":protected]"].iter().find(|w| p.text[end..].starts_with(**w)).map_or(0, |w| w.len() - 1);
        return Some((from, end + seen));
    }
    // A list, as in `["x y", "z"]`, and the letters that code puts before a text, as in `b'x y'`.
    let open = if s.starts_with(['[', '(', '{']) { s.len() - s.trim_start_matches(|c: char| "[({".contains(c) || c.is_whitespace()).len() } else { 0 };
    let start = from + open + letters(&s[open..]);
    // A text that has its own value is a name, and not the value.
    let named = |end: usize| p.text[end..].trim_start().starts_with([':', '=']);
    let more = |end: usize| {
        let rest = p.text[end..].trim_start().strip_prefix(',')?.trim_start();
        quoted(p, p.text.len() - rest.len()).filter(|end| !named(*end))
    };
    let text = Some(start).filter(|n| *n > from).and_then(|n| quoted(p, n)).filter(|end| !(s[..open].contains(char::is_whitespace) && named(*end)));
    let end = text.and_then(|end| if open > 0 { std::iter::successors(Some(end), |end| more(*end)).last() } else { Some(end) });
    Some((from, p.word(end.unwrap_or(from))))
}
/// A value that has the rest of the line to itself, as in YAML.
pub fn line(p: &Page, from: usize) -> Option<(usize, usize)> {
    let rest = || {
        let line = &p.text[from..p.line(from)];
        from + line.find("\\n").into_iter().chain(line.find("\\r")).min().unwrap_or(line.len())
    };
    block(p, from).or_else(|| after_note(p, from, line)).or_else(|| Some((from, gone(p, from).or_else(|| quoted(p, from)).unwrap_or_else(rest))))
}
/// What comes after the name of a header: to the end of the line, more often than not.
pub fn header(p: &Page, from: usize) -> Option<(usize, usize)> {
    if let Some(range) = block(p, from).or_else(|| after_note(p, from, header)) {
        return Some(range);
    }
    let (s, line) = (&p.text[from..], p.line(from));
    let object = || s.strip_prefix('{').and_then(|s| s.find(['{', '}']).filter(|n| s[*n..].starts_with('}'))).map(|n| from + n + 2);
    // The width of a line may come between the kind and the key.
    let next = || {
        let kind = p.text[from..line].trim_end();
        let more = p.text.get(line + 1..)?.trim_start_matches([' ', '\t']);
        ["bearer", "basic"].iter().any(|k| kind.eq_ignore_ascii_case(k)).then(|| p.word(p.text.len() - more.len()))
    };
    // One in each line, `[\n  'a=x',\n  'b=y'\n]`.
    let list = || value(p, from).filter(|_| s.starts_with('[')).map(|(_, end)| end.max(line));
    let end = gone(p, from).or_else(object).or_else(list).or_else(|| quoted(p, from)).or_else(next).unwrap_or(line);
    (end > from).then_some((from, end))
}
/// Only what is in quotes.
pub fn text(p: &Page, from: usize) -> Option<(usize, usize)> {
    quoted(p, from + letters(&p.text[from..])).map(|end| (from, end))
}
/// What comes second between parentheses, `'x')`, with all that follows it there: `'x', 'y')`.
pub fn second(p: &Page, from: usize) -> Option<(usize, usize)> {
    let (_, end) = text(p, from)?;
    let closed = p.text[end..].trim_start_matches([' ', '\t']).starts_with(')') || end == p.line(end);
    if closed {
        Some((from, end))
    } else {
        p.closing(end).map(|end| (from, end))
    }
}

/// What is between a tag that has the name in an attribute and its end: `<entry key="password">x</entry>`. Not what a page says to
/// a person, `<button name="reset_password">`, nor what an error says of a tag: `<Field name="password"> is not in a form`.
pub fn tagged(p: &Page, from: usize) -> Option<(usize, usize)> {
    let (before, rest) = (&p.text[..from], &p.text[from..]);
    let tag = before[before.rfind('<')? + 1..].split(|c: char| c.is_whitespace() || c == '>').next()?;
    if ["a", "button", "form", "input", "label", "meta", "select"].iter().any(|t| t.eq_ignore_ascii_case(tag)) {
        return None;
    }
    let start = from + rest.len() - rest.trim_start().len();
    if let Some(data) = p.text[start..].strip_prefix("<![CDATA[") {
        let start = p.text.len() - data.len();
        return Some((start, data.find("]]>").map_or(p.text.len(), |n| start + n)));
    }
    // The text may have been cut before the end of the tag.
    let Some(end) = rest.find('<') else {
        // Or an error says something of the tag, or where it is.
        let said = rest.starts_with(' ') || rest.starts_with(": ") || p.text[start..].starts_with("at ");
        return (!said).then_some((from, p.line(start)));
    };
    let closes = rest[end + 1..].trim_start_matches('\\').strip_prefix('/').is_some_and(|r| r.starts_with(tag));
    closes.then_some((from, from + end))
}
/// The values that a database shows between parentheses: `(id, token)=(7, x)`. They may have a `)` inside, so it is what the
/// database says next that ends them, or else the last `)` of the line.
pub fn key(p: &Page, from: usize) -> Option<(usize, usize)> {
    let line = &p.text[from..p.line(from)];
    let next = [") already exists", ") is not present", ") is still referenced", ") conflicts with"].iter().filter_map(|w| line.find(w)).min();
    Some((from, next.map(|n| from + n).or_else(|| p.closing(from)).or_else(|| p.text[from..].find(')').map(|n| from + n)).unwrap_or_else(|| p.line(from))))
}

/// What YAML may say of a value before it, `!vault |` and `&main x`, or a note, `# why`, with the value on the next line.
fn after_note(p: &Page, from: usize, read: Read) -> Option<(usize, usize)> {
    let s = &p.text[from..];
    let end = if s.starts_with("# ") {
        p.line(from)
    } else {
        let word = &p.text[from..p.word(from)];
        let sign = word.strip_prefix(['!', '&']).filter(|w| w.chars().all(|c| c.is_alphanumeric() || "!_-/.:".contains(c)))?;
        from + 1 + sign.len()
    };
    let rest = p.text[end..].trim_start();
    let next = p.text.len() - rest.len();
    // One of them, and not one after the other: a line of them would take as many steps as it has.
    let near = p.text[end..next].ends_with([' ', '\t']) && !rest.starts_with(['!', '&', '#']);
    read(p, next).filter(|_| near).map(|v| (from, v.1))
}
/// How many letters say what kind of text comes in the quotes after them.
fn letters(s: &str) -> usize {
    let n = s.bytes().take(3).take_while(|b| b.is_ascii_alphabetic() || b"@$".contains(b)).count();
    let known = ["b", "r", "u", "f", "e", "n", "l", "br", "rb", "fr", "rf", "@", "$", "$@", "@$"].iter().any(|k| s[..n].eq_ignore_ascii_case(k));
    let text = s[n..].starts_with(['"', '\'']) && inside(&s[n + 1..]);
    n * usize::from(known && text)
}
/// Whether what comes after a quote is in it, and not after its end.
fn inside(s: &str) -> bool {
    s.starts_with(|c: char| !c.is_whitespace() && !",;:)}]>/&\\|\"'".contains(c))
}
/// A piece that already went, with what was glued to it.
fn gone(p: &Page, from: usize) -> Option<usize> {
    let s = &p.text[from..];
    let first = s.chars().next().filter(|c| kind(*c).is_some())?.len_utf8();
    Some(s[first..].find(|c: char| c.is_whitespace() || ",;&\"'}])\\".contains(c)).map_or(p.text.len(), |n| from + first + n))
}
/// What is in quotes, or the rest of the line when they never close.
fn quoted(p: &Page, from: usize) -> Option<usize> {
    let s = &p.text[from..];
    let long = s.starts_with("\"\"\"") || s.starts_with("'''");
    let sign = s.trim_start_matches('\\').starts_with(['"', '\'']);
    sign.then(|| closed(p, from).unwrap_or_else(|| if long { p.text.len() } else { p.line(from) }))
}
/// To the end of what is in quotes, with the ones that are glued to them: `'x'"y z"`. When a word is glued, as in `"x "y z""`,
/// nobody can say which quote is the last one: then it goes to the end of the line.
fn closed(p: &Page, from: usize) -> Option<usize> {
    let mut end = pair(p, from)?;
    while p.text[end..].starts_with(['"', '\'']) && inside(&p.text[end + 1..]) {
        end = pair(p, end).unwrap_or_else(|| p.line(end));
    }
    Some(if p.text[end..].starts_with(char::is_alphanumeric) { p.line(end) } else { end })
}
/// One pair of quotes. A quote may be inside them, written as `\"`, `""` or, in a shell, `'\''`.
fn pair(p: &Page, from: usize) -> Option<usize> {
    let (s, b, line) = (&p.text[from..], p.text.as_bytes(), p.line(from));
    let deep = s.len() - s.trim_start_matches('\\').len();
    let q = *b.get(from + deep).filter(|q| b"\"'".contains(q))?;
    for sign in ["\"\"\"", "'''"] {
        if let Some(rest) = s.strip_prefix(sign) {
            return rest.find(sign).map(|n| from + n + 6);
        }
    }
    // `""x y""`, as a table with commas writes it.
    for sign in ["\"\"", "''"] {
        let rest = p.text[from..line].strip_prefix(sign).filter(|r| inside(r));
        if let Some(n) = rest.and_then(|r| r.find(sign)) {
            return Some(from + n + 4);
        }
    }
    let mut i = from + deep + 1;
    while i < line {
        let slashes = b[i..line].iter().take_while(|c| **c == b'\\').count();
        i += slashes;
        if i >= line || b[i] != q {
            i += 1;
            continue;
        }
        // More slashes than the first quote had: it is part of what is written.
        let part = if deep == 0 { slashes % 2 == 1 } else { slashes > deep };
        if part {
            i += 1;
        } else if deep == 0 && b.get(i + 1) == Some(&q) {
            i += 2;
        } else if deep == 0 && b[i..].starts_with(b"'\\''") {
            i += 4;
        } else {
            return Some(i + 1);
        }
    }
    None
}
/// `|` and `>` say that the value is on the next lines, further in than its name. The first of them goes whatever it is, except
/// for the place where an error happened.
fn block(p: &Page, from: usize) -> Option<(usize, usize)> {
    let t = p.text;
    // `Unexpected token: |` tells of a sign in some code, and the code comes on the next lines.
    let name = t[..from].trim_end_matches(|c: char| c.is_whitespace() || ":=\\\"'".contains(c)).as_bytes();
    if name.len() >= 14 && name[name.len() - 14..].eq_ignore_ascii_case(b"expected token") {
        return None;
    }
    let rest = t[from..].strip_prefix(['|', '>'])?.trim_start_matches(|c: char| "+-".contains(c) || c.is_ascii_digit()).trim_start_matches([' ', '\t']);
    let note = || {
        let line = &rest[..p.line(t.len() - rest.len()) + rest.len() - t.len()];
        line.find("\\n").unwrap_or(line.len())
    };
    let rest = if rest.starts_with('#') { &rest[note()..] } else { rest };
    // The end of a line is written `\n` when all of it is inside another text.
    let sign = ["\n", "\\n"].into_iter().find(|n| rest.starts_with(n))?;
    let far = |l: &str, of: &[char]| l.len() - l.trim_start_matches(of).len();
    let name = far(&t[t[..from].rfind(sign).map_or(0, |i| i + sign.len())..from], &[' ', '\t', '-']);
    let (mut at, mut found) = (t.len() - rest.len() + sign.len(), None);
    while at < t.len() {
        let line = p.line(at);
        let end = if sign == "\n" { line } else { t[at..line].find(sign).map_or(line, |n| at + n) };
        let (l, spaces) = (&t[at..end], far(&t[at..end], &[' ', '\t']));
        if !l.trim().is_empty() {
            if found.is_none() && l.trim_start().starts_with("at ") || found.is_some() && spaces <= name {
                break;
            }
            found = Some((found.map_or(at + spaces, |f: (usize, usize)| f.0), end));
        }
        at = end + if end == line { 1 } else { sign.len() };
    }
    found
}
