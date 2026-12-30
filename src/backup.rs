//! A copy of every space, made while the board runs, and the way back. The copy has no session, nothing of the connection to T3 Code, and
//! no secret: of the keys it has the same digests as the board, which open nothing.
use crate::access::{Row, MAIN};
use crate::paths;
use crate::util;
use rusqlite::{Connection, OpenFlags};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

type Out<T> = Result<T, String>;
/// What is in a copy: each space, and how many cards it has.
pub struct Copied {
    pub folder: PathBuf,
    pub spaces: Vec<(Row, i64)>,
}
fn why(what: impl std::fmt::Display) -> impl Fn(rusqlite::Error) -> String {
    move |e| format!("{what}: {e}")
}
fn io(what: impl std::fmt::Display) -> impl Fn(std::io::Error) -> String {
    move |e| format!("{what}: {e}")
}
fn file_of(id: &str) -> String {
    if id == MAIN {
        paths::DATABASE.into()
    } else {
        paths::space_file(id)
    }
}
/// Opens what is there and never makes a new file.
fn open(path: &Path, flags: OpenFlags) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(path, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    c.busy_timeout(Duration::from_secs(5))?;
    Ok(c)
}
/// Reads every page of a file, and gives the number of its cards.
fn whole(path: &Path) -> Out<i64> {
    let bad = why(format!("The file {} is damaged", path.display()));
    let c = open(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(&bad)?;
    let said: String = c.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0)).map_err(&bad)?;
    if said != "ok" {
        return Err(format!("The file {} is damaged: {said}", path.display()));
    }
    c.query_row("SELECT count(*) FROM cards", [], |r| r.get(0)).map_err(&bad)
}
fn checked(folder: &Path, id: &str) -> Out<i64> {
    whole(&folder.join(file_of(id)))
}
fn rows(folder: &Path) -> rusqlite::Result<Vec<Row>> {
    let c = open(&folder.join(paths::DATABASE), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut q = c.prepare("SELECT id,name FROM spaces WHERE gone=0 ORDER BY ord")?;
    let r = q.query_map([], |r| Ok(Row { id: r.get(0)?, name: r.get(1)? }))?.collect();
    r
}
/// One file, as it is at one moment, even if the board writes to it meanwhile.
fn copy(from: &Path, to: &Path) -> Out<()> {
    let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
    paths::create_private(to).map_err(io("Could not write the copy"))?;
    let c = open(from, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(why(format!("Could not read {name}")))?;
    c.execute("VACUUM INTO ?1", [to.to_str().ok_or("The name of this folder has characters that cannot be used here.")?]).map_err(why(format!("Could not copy {name}")))?;
    Ok(())
}
/// Sessions would let whoever has the copy, and an old cookie, in after they were taken off the list.
fn strip(path: &Path) -> rusqlite::Result<()> {
    let c = open(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // In memory: nothing of what is taken out stays in a file on the way.
    c.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA journal_mode=MEMORY; PRAGMA secure_delete=ON;")?;
    // `people_sessions` is not there when no board of this version has opened the folder yet.
    for (table, only) in [("sessions", ""), ("people_sessions", ""), ("t3_machines", " WHERE k='connected'")] {
        if c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [table], |r| r.get::<_, i64>(0))? > 0 {
            c.execute(&format!("DELETE FROM {table}{only}"), [])?;
        }
    }
    Ok(())
}
fn settle(path: &Path) -> std::io::Result<()> {
    File::options().write(true).open(path)?.sync_all()
}

/// Copies every space of the board in `data` to a new folder inside `into`. Either all of it is there and was checked, or nothing is.
pub fn backup(data: &Path, into: &Path) -> Out<Copied> {
    if !data.join(paths::DATABASE).exists() {
        return Err(format!("There is no board in {}.", data.display()));
    }
    // It is not made here: a disk that is not connected would go unnoticed, and the copy would be on the wrong one.
    if !into.is_dir() {
        return Err(format!("The folder {} does not exist. Create it first.", into.display()));
    }
    let now = util::iso(util::now_s());
    let digits: String = now.chars().filter(char::is_ascii_digit).collect();
    let folder = into.join(format!("boardlings-{}-{}", &digits[..8], &digits[8..14]));
    let part = folder.with_extension("part");
    if folder.exists() {
        return Err("There is already a copy from this second. Try again.".into());
    }
    std::fs::create_dir(&part).map_err(io(format!("Could not create {}", part.display())))?;
    let done = fill(data, &part).and_then(|spaces| {
        std::fs::rename(&part, &folder).map_err(io("Could not finish the copy"))?;
        Ok(Copied { folder, spaces })
    });
    if done.is_err() {
        // Made a moment ago, by us.
        let _ = std::fs::remove_dir_all(&part);
    }
    done
}
fn fill(data: &Path, part: &Path) -> Out<Vec<(Row, i64)>> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(part, std::fs::Permissions::from_mode(0o700)).map_err(io("Could not protect the copy"))?;
    }
    // The list first: it says which other files belong to this copy.
    let main = part.join(paths::DATABASE);
    copy(&data.join(paths::DATABASE), &main)?;
    strip(&main).map_err(why("Could not take the sessions out of the copy"))?;
    let mut all = vec![];
    for r in rows(part).map_err(why("Could not read the list of spaces"))? {
        if r.id != MAIN {
            copy(&data.join(file_of(&r.id)), &part.join(file_of(&r.id)))?;
        }
        let cards = checked(part, &r.id)?;
        settle(&part.join(file_of(&r.id))).map_err(io("Could not write the copy"))?;
        all.push((r, cards));
    }
    Ok(all)
}

/// Brings a copy back to a folder without a board. `data` has to be locked by the caller.
pub fn restore(copy: &Path, data: &Path) -> Out<Copied> {
    let main = copy.join(paths::DATABASE);
    if !main.is_file() || copy.join("board.db-wal").exists() {
        return Err(format!("{} is not a copy made with boardlings backup.", copy.display()));
    }
    let used = |n: &str| n.starts_with("space-") || n == "board.db-wal" || (n == paths::DATABASE && data.join(n).metadata().map_or(true, |m| m.len() > 0));
    let there = std::fs::read_dir(data).map_err(io("Could not read the data folder"))?.flatten().filter_map(|f| f.file_name().into_string().ok()).any(|n| paths::ours(&n) && used(&n));
    if there {
        return Err(format!("There is already a board in {}. Nothing was changed. Move that folder away first, or set BOARDLINGS_DATA to a new one.", data.display()));
    }
    let list = rows(copy).map_err(why("Could not read the list of spaces of the copy"))?;
    // All of the copy is looked at before anything is written.
    for r in &list {
        checked(copy, &r.id)?;
    }
    // The list goes last, and under another name until it is whole: without it there is no board, so a copy cut short is never one.
    let new = data.join(paths::NEW_DATABASE);
    let done = (|| {
        let mut spaces = vec![];
        for r in list.iter().filter(|r| r.id != MAIN) {
            bring(&copy.join(file_of(&r.id)), &data.join(file_of(&r.id)))?;
            spaces.push((r.clone(), checked(data, &r.id)?));
        }
        paths::remove(&new).map_err(io("Could not write to the data folder"))?;
        bring(&main, &new)?;
        let cards = whole(&new)?;
        spaces.extend(list.iter().find(|r| r.id == MAIN).map(|r| (r.clone(), cards)));
        spaces.sort_by_key(|(r, _)| list.iter().position(|l| l.id == r.id));
        std::fs::rename(&new, data.join(paths::DATABASE)).map_err(io("Could not write to the data folder"))?;
        Ok(Copied { folder: data.into(), spaces })
    })();
    if done.is_err() {
        for r in list.iter().filter(|r| r.id != MAIN) {
            let _ = paths::remove(&data.join(file_of(&r.id)));
        }
        let _ = paths::remove(&new);
    }
    done
}
fn bring(from: &Path, to: &Path) -> Out<()> {
    let wrong = io(format!("Could not write {}", to.display()));
    paths::create_private(to).map_err(&wrong)?;
    let mut f = File::options().write(true).truncate(true).open(to).map_err(&wrong)?;
    std::io::copy(&mut File::open(from).map_err(io(format!("Could not read {}", from.display())))?, &mut f).map_err(&wrong)?;
    f.sync_all().map_err(&wrong)
}
