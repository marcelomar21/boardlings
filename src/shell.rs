//! Takes the PATH lines of `install.sh` out of the shell files, with the same care as `install.sh --uninstall`.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const BEGIN: &[u8] = b"# >>> boardlings >>>";
const END: &[u8] = b"# <<< boardlings <<<";
/// What `install.sh` writes between the marks: one of these lines, and nothing else.
const LINES: [&[u8]; 2] = [br#"export PATH="$PATH:$HOME/.local/bin""#, br#"set -gx PATH $PATH "$HOME/.local/bin""#];

/// The files `install.sh` may have written to.
pub fn files(home: &Path, zdotdir: Option<PathBuf>, config: Option<PathBuf>) -> Vec<PathBuf> {
    let fish = config.unwrap_or_else(|| home.join(".config")).join("fish/config.fish");
    let mut all = vec![zdotdir.unwrap_or_else(|| home.into()).join(".zshrc")];
    all.extend([".bash_profile", ".bashrc", ".profile"].map(|f| home.join(f)));
    all.push(fish);
    all
}
#[derive(Debug, PartialEq)]
enum Found {
    Nothing,
    /// Without its two marks, in order, and only our line between them, the block was edited by hand: cutting could eat
    /// what somebody wrote.
    Edited,
    /// What stays, and whether the installer had created the file.
    Block(Vec<u8>, bool),
}
fn cut(text: &[u8]) -> Found {
    if !text.windows(BEGIN.len()).any(|w| w == BEGIN) {
        return Found::Nothing;
    }
    let lines: Vec<&[u8]> = text.split_inclusive(|b| *b == b'\n').collect();
    let bare = |l: &[u8]| l.strip_suffix(b"\n").unwrap_or(l).to_vec();
    let begins: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].starts_with(BEGIN)).collect();
    let ends: Vec<usize> = (0..lines.len()).filter(|i| bare(lines[*i]) == END).collect();
    let (&[from], &[to]) = (&begins[..], &ends[..]) else { return Found::Edited };
    if to != from + 2 || !LINES.contains(&bare(lines[from + 1]).as_slice()) {
        return Found::Edited;
    }
    let note = bare(&lines[from][BEGIN.len()..]);
    let (mut before, after) = (lines[..from].concat(), lines[to + 1..].concat());
    // The installer had to end the last line of the file. With nothing written after the block, it goes back to how it was.
    if after.is_empty() && note == b" no final newline" && before.ends_with(b"\n") {
        before.pop();
    }
    Found::Block([before, after].concat(), note == b" new file")
}
fn backup_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(".boardlings-backup");
    name.into()
}
fn write_over(file: &Path, text: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).truncate(true).open(file)?;
    f.write_all(text)?;
    f.sync_all()
}
/// Writes over the file, in place, to keep links and permissions. That empties it first, so until the new text is all
/// there a copy stays next to it, for a full disk or a computer that turns off halfway.
fn replace(file: &Path, old: &[u8], new: &[u8], write: impl Fn(&Path, &[u8]) -> io::Result<()>) -> Result<(), String> {
    let (name, backup) = (file.display(), backup_of(file));
    let same = |p: &Path, text: &[u8]| fs::read(p).is_ok_and(|t| t == text);
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut copy = o.open(&backup).map_err(|e| format!("Could not keep a copy of {name} ({e}), so it was not changed. Remove the Boardlings lines by hand."))?;
    if copy.write_all(old).and_then(|()| copy.sync_all()).is_err() || !same(&backup, old) {
        let _ = fs::remove_file(&backup);
        return Err(format!("Could not keep a copy of {name}, so it was not changed. Remove the Boardlings lines by hand."));
    }
    if write(file, new).is_ok() && same(file, new) {
        let _ = fs::remove_file(&backup);
        return Ok(());
    }
    if same(file, old) || (write(file, old).is_ok() && same(file, old)) {
        let _ = fs::remove_file(&backup);
        return Err(format!("Could not write to {name}, so it was left as it was. Remove the Boardlings lines by hand."));
    }
    Err(format!("Could not write to {name}. Your file, as it was, is in {}", backup.display()))
}
/// Cleans one file and says what was done, or why it was left alone. `None`: there was nothing of ours in it.
pub fn clean(file: &Path) -> Option<Result<String, String>> {
    let (name, backup) = (file.display(), backup_of(file));
    if backup.exists() {
        return Some(Ok(format!("An earlier removal stopped halfway. Compare {name} with {}, keep the right one and delete the backup.", backup.display())));
    }
    if !file.is_file() {
        return None;
    }
    let old = match fs::read(file) {
        Ok(t) => t,
        Err(e) => return Some(Err(format!("Could not read {name} ({e}). If it has Boardlings lines, remove them by hand."))),
    };
    let done = match cut(&old) {
        Found::Nothing => return None,
        Found::Edited => return Some(Ok(format!("The Boardlings lines in {name} were edited, so they were left there. Remove them by hand."))),
        Found::Block(new, true) if new.is_empty() => fs::remove_file(file).map_err(|e| format!("Could not delete {name}: {e}")),
        Found::Block(new, _) => replace(file, &old, &new, write_over),
    };
    Some(done.map(|()| format!("Removed the Boardlings lines from {name}.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(note: &str) -> String {
        format!("# >>> boardlings >>>{note}\nexport PATH=\"$PATH:$HOME/.local/bin\"\n# <<< boardlings <<<\n")
    }
    fn left(text: &str) -> Option<(String, bool)> {
        match cut(text.as_bytes()) {
            Found::Block(t, new) => Some((String::from_utf8(t).unwrap(), new)),
            _ => None,
        }
    }
    #[test]
    fn gives_the_text_back_as_it_was() {
        let script = include_str!("../install.sh");
        for text in [BEGIN, END, LINES[0], LINES[1]] {
            assert!(script.contains(&format!("'{}'", std::str::from_utf8(text).unwrap())), "install.sh writes these");
        }
        for (before, note, after) in [("a\n\n\n", "", ""), ("a\n", "", "later\n"), ("a\n", "", "later"), ("", " new file", ""), ("", " new file", "later\n"), ("a\n", " no final newline", "later\n"), ("é\r\n", "", "")] {
            assert_eq!(left(&format!("{before}{}{after}", block(note))), Some((format!("{before}{after}"), note == " new file")), "{before:?} {note:?} {after:?}");
        }
        assert_eq!(left(&format!("a\n{}", block(" no final newline"))), Some(("a".into(), false)));
        assert_eq!(cut(b"nothing of ours\n"), Found::Nothing);
        assert_eq!(left(&block("").replace("export PATH=\"$PATH:$HOME/.local/bin\"", "set -gx PATH $PATH \"$HOME/.local/bin\"")), Some((String::new(), false)));
        let (added, changed) = (block("").replace("# <<<", "alias mine=1\n# <<<"), block("").replace(".local/bin", "mine"));
        for edited in [added, changed, "a\n# >>> boardlings >>>\nmine\n".to_string(), block("") + &block(""), "# <<< boardlings <<<\nmine\n# >>> boardlings >>>\nmine\n".into(), format!("echo '{}'\n", "# >>> boardlings >>>")] {
            assert_eq!(cut(edited.as_bytes()), Found::Edited, "{edited:?}");
        }
    }
    #[test]
    fn a_write_that_fails_does_not_lose_the_file() {
        let d = std::env::temp_dir().join(format!("boardlings-shell-{}", crate::util::new_id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("rc");
        fs::write(&f, "whole").unwrap();
        let halfway = |p: &Path, _: &[u8]| fs::write(p, "wh").and(Err(io::ErrorKind::StorageFull.into()));
        // It breaks once, and the file can be put back.
        let broken = std::cell::Cell::new(false);
        let once = |p: &Path, t: &[u8]| if broken.replace(true) { write_over(p, t) } else { halfway(p, t) };
        assert!(replace(&f, b"whole", b"new", once).unwrap_err().contains("left as it was"));
        assert!(fs::read(&f).unwrap() == b"whole" && !backup_of(&f).exists());
        // It cannot be put back either: a whole copy stays, and the next removal touches neither.
        assert!(replace(&f, b"whole", b"new", halfway).unwrap_err().contains("rc.boardlings-backup"));
        assert_eq!(fs::read(backup_of(&f)).unwrap(), b"whole");
        assert!(clean(&f).unwrap().unwrap().contains("stopped halfway"));
        assert!(replace(&f, b"wh", b"new", write_over).is_err() && fs::read(backup_of(&f)).unwrap() == b"whole");
        fs::remove_dir_all(&d).unwrap();
    }
}
