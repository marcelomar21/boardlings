//! Where Boardlings keeps its files, the lock that allows one server per folder, and private file writes.
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const DATABASE: &str = "board.db";
/// The database while `boardlings restore` writes it.
pub const NEW_DATABASE: &str = "board.db.new";
pub const TOKEN: &str = "t3-token.json";
const LOCK: &str = "boardlings.lock";
const RUNNING: &str = "running.json";
/// The file of a space other than the main one, which is in `DATABASE`. Ids have only small letters, numbers and dashes.
pub fn space_file(id: &str) -> String {
    format!("space-{id}.db")
}
/// Everything we ever write in the folder, besides the files of the spaces.
pub const FILES: &[&str] = &[DATABASE, "board.db-wal", "board.db-shm", NEW_DATABASE, "board.db.new-wal", "board.db.new-shm", "board.db.new-journal", TOKEN, "t3-token.json.new", RUNNING, "running.json.new", LOCK];

/// Is this file ours? `uninstall --purge` removes those and nothing else.
pub fn ours(name: &str) -> bool {
    let space = ["", "-wal", "-shm", "-journal"].iter().find_map(|end| name.strip_prefix("space-")?.strip_suffix(&format!(".db{end}")));
    FILES.contains(&name) || space.is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

fn var(k: &str) -> Option<PathBuf> {
    std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}
pub fn data_dir() -> Result<PathBuf, String> {
    if let Some(d) = var("BOARDLINGS_DATA") {
        return Ok(d);
    }
    let found = if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join("Boardlings").join("data"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|d| d.join("Library/Application Support/Boardlings"))
    } else {
        var("XDG_DATA_HOME").filter(|d| d.is_absolute()).or_else(|| var("HOME").map(|d| d.join(".local/share"))).map(|d| d.join("boardlings"))
    };
    found.ok_or_else(|| "Could not find your data folder. Set BOARDLINGS_DATA to a folder.".into())
}
/// Creates the folder, readable only by its owner.
pub fn prepare(d: &Path) -> io::Result<()> {
    let new = !d.exists();
    std::fs::create_dir_all(d)?;
    #[cfg(unix)]
    if new {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))?;
    }
    let _ = new;
    create_private(&d.join(DATABASE)).map(|_| ())
}
/// Makes an empty file readable only by its owner. `false`: it was there, and stays as it is.
/// SQLite gives its side files the mode of the database, so making it private once is enough.
pub fn create_private(path: &Path) -> io::Result<bool> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    match o.open(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}
/// Writes a whole file or nothing, readable only by its owner from the first byte.
pub fn write_private(path: &Path, content: &str) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = path.with_file_name(name);
    match std::fs::remove_file(&new) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&new)?;
    f.write_all(content.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, path)
}
/// Removes a file that may already be gone.
pub fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}
/// Held while the server runs. `None` means another one is already using this folder.
pub fn lock(d: &Path) -> io::Result<Option<File>> {
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(d.join(LOCK))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}
/// What the board that runs was started with, for whoever asks for something else later.
#[derive(serde::Serialize, serde::Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Running {
    pub url: String,
    pub port: u16,
    pub host: Option<String>,
    pub public: Option<String>,
    /// It asks for the access key, or for an account.
    pub locked: bool,
    /// The provider of `--sign-in`.
    pub sign_in: Option<String>,
    pub spare_key: bool,
}
pub fn write_running(d: &Path, r: &Running) -> io::Result<()> {
    write_private(&d.join(RUNNING), &serde_json::to_string(r)?)
}
pub fn clear_running(d: &Path) {
    let _ = remove(&d.join(RUNNING));
}
/// The server that holds the lock, if there is one.
pub fn running(d: &Path) -> Option<Running> {
    if !d.join(LOCK).exists() || !matches!(lock(d), Ok(None)) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(d.join(RUNNING)).ok()?).ok()
}
