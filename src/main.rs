// They panic when whoever reads leaves early. `out!` and `err!`, in src/util.rs, do not.
#![deny(clippy::print_stdout, clippy::print_stderr)]
use boardlings::{
    access::{machine_in, project_in, project_key, Access, MAIN},
    backup, client,
    client::Origin,
    door,
    door::Terms,
    door::WhenDone,
    err, http,
    leave_out::Change,
    net, out, paths,
    people::By,
    rules::Rules,
    rules::KNOWN,
    shell, signin, spaces,
    spaces::Spaces,
    store::Fail,
    store::Store,
    t3, util,
};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const PORT: u16 = 4747;
const HELP: &str = "Boardlings: a living board for your coding agents.
Works with T3 Code. Not affiliated with or endorsed by T3 Code.

  boardlings                    open the board
  boardlings demo               open an example board; nothing is saved
  boardlings status             what is running and what is connected
  boardlings disconnect         disconnect T3 Code and delete its cards
  boardlings t3 leave-out       what of T3 Code stays off the board; also before connecting, and with the board running
      --title <start>           conversations whose title begins like this; once for each
      --project <id>            a project; once for each. With --machine <id>, of a machine linked in T3 Code
      --only-live <on or off>   show only what works, waits or asks for something
                                what you give is added; --title none and --project none take away all there were
  boardlings t3 route           in which space the conversations of T3 Code are, before their project is asked; also as above
      --title <start>           those whose title begins like this, in --space <id>; the longest beginning wins
      --group <name>            those of this group, in --space <id>, when no title decides
                                what you give is added; --title none and --group none take away all there were
  boardlings key new <name>     create a key for an agent; --with-t3 lets it see the T3 Code cards,
                                --space <id> puts it in another space
  boardlings key list           list the keys
  boardlings key revoke <name>  end a key
  boardlings space new <name>   create a space: a board apart, with its own cards and agents
  boardlings space list         list the spaces and their ids
  boardlings space rename <id> <name>
  boardlings space delete <id>  delete a space, its cards and its keys; asks first
  boardlings space show <id>    show the rules of a space; the first one is main
  boardlings space set <id>     change them:
      --owner <name>            the person this space belongs to
      --person-tag <tag>        with this tag and the owner in charge, a card waits for the owner, never for an agent
      --ask <what>              what a card for an agent has to say: context, deliver, check, or \"Name: example\";
                                once for each. For all of these, none takes the rule away
      --proof <on or off>       ask for a link or a sentence when a card is done
      --hide-tag <tag>          a tag that does not show on a closed card, or \"start*\" for all that begin that way;
                                once for each, and none shows them all again
  boardlings people owner <email>            add an owner, who opens everything; for boards with --sign-in
  boardlings people add <email> --space <id> add a guest, who opens only this space; more than one: --space <id>,<id>
                                             --with-t3 also shows them the T3 Code cards
  boardlings people list                     list the people
  boardlings people remove <email>           take somebody off the list and end their sessions
  boardlings people release <email>          let somebody come in with a new account of the same address
  boardlings backup <folder>    copy every space to a new folder inside this one; the board may be running
  boardlings restore <copy>     bring a copy back, where there is no board yet
  boardlings door new <name>    let a program leave errors on the board, and do nothing else; --space <id> as above
      --per-hour <number>       how many it can send in an hour, from 1 to 1000; the rest is counted (60)
      --when-done <what>        when an error comes back after its card is done: reopen the card, or make a new one
  boardlings door set <name>    change --per-hour or --when-done
  boardlings door list          list the doors
  boardlings door revoke <name> end a door; its cards stay
  boardlings uninstall          delete the program; --purge also deletes your data

Options for boardlings and boardlings demo:
  --host <address>   also listen on this address; the board then asks for an access key
  --public-url <url> the https:// address of a proxy in front of the board; the board then asks for an access key
  --require-key      ask for an access key on this computer too; for computers that several people use
  --sign-in <url>    let the people on the list enter with their account at this OpenID Connect provider, instead of
                     the access key; needs --public-url, --client-id and the client secret
  --client-id <id>   what the provider calls this board
  --client-secret-file <file>  the file with the secret the provider gave you; or set BOARDLINGS_CLIENT_SECRET
  --spare-key        with --sign-in, keep the access key too: whoever has it enters as an owner
  --port <number>    use this port (4747, or the next free one)
  --no-open          do not open the browser
  --new-access-key   replace the access key

  --version, --help

BOARDLINGS_DATA changes the data folder. BOARDLINGS_T3_ORIGIN changes where T3 Code is looked for.";

type Out<T> = Result<T, String>;
fn say(e: Fail) -> String {
    e.2
}
fn io(what: &'static str) -> impl Fn(std::io::Error) -> String {
    move |e| format!("{what}: {e}")
}

#[derive(Default, Debug, PartialEq)]
struct Options {
    host: Option<String>,
    public: Option<String>,
    port: Option<u16>,
    no_open: bool,
    require_key: bool,
    new_key: bool,
    purge: bool,
    with_t3: bool,
    space: Option<String>,
    sign_in: Option<String>,
    client: Option<String>,
    secret_file: Option<PathBuf>,
    spare_key: bool,
    owner: Option<String>,
    person_tag: Option<String>,
    asks: Vec<String>,
    proof: Option<bool>,
    hide: Vec<String>,
    per_hour: Option<i64>,
    when_done: Option<WhenDone>,
    titles: Vec<String>,
    groups: Vec<String>,
    projects: Vec<String>,
    machine: Option<String>,
    only_live: Option<bool>,
    words: Vec<String>,
}
impl Options {
    /// Opens a board, instead of doing one thing and ending.
    fn serves(&self) -> bool {
        self.words.is_empty() || self.words == ["demo"]
    }
}
fn on_or_off(name: &str, v: &str) -> Out<bool> {
    match v {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{name} is on or off.")),
    }
}
fn read(args: impl Iterator<Item = String>) -> Out<Options> {
    let mut o = Options::default();
    let mut args = args;
    while let Some(a) = args.next() {
        let (name, mut inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (a, None),
        };
        let mut value = |what: &str| inline.take().or_else(|| args.next()).filter(|v| !v.is_empty() && !v.starts_with("--")).ok_or(format!("{name} needs {what}."));
        match name.as_str() {
            "--host" => o.host = Some(value("an address")?),
            "--public-url" => o.public = Some(http::public_host(&value("an address")?).ok_or("--public-url needs an address that starts with https:// and has no path, such as https://board.example.com.")?),
            "--port" => o.port = Some(value("a number")?.parse().ok().filter(|p| *p > 0).ok_or("--port needs a number from 1 to 65535.")?),
            "--no-open" => o.no_open = true,
            "--require-key" => o.require_key = true,
            "--new-access-key" => o.new_key = true,
            "--purge" => o.purge = true,
            "--with-t3" => o.with_t3 = true,
            "--space" => o.space = Some(value("the id of a space")?),
            "--sign-in" => o.sign_in = Some(value("the address of a provider")?),
            "--client-id" => o.client = Some(value("an id")?),
            "--client-secret-file" => o.secret_file = Some(value("a file")?.into()),
            "--spare-key" => o.spare_key = true,
            "--owner" => o.owner = Some(value("a name")?),
            "--person-tag" => o.person_tag = Some(value("a tag")?),
            "--proof" => o.proof = Some(on_or_off(&name, &value("on or off")?)?),
            "--per-hour" => o.per_hour = Some(value("a number")?.parse().map_err(|_| "--per-hour needs a number from 1 to 1000.")?),
            "--when-done" => o.when_done = Some(WhenDone::parse(&value("reopen or new")?).ok_or("--when-done is reopen or new.")?),
            "--ask" => o.asks.push(value("something to ask")?),
            "--hide-tag" => o.hide.push(value("a tag")?),
            "--title" => o.titles.push(value("the beginning of a title")?),
            "--group" => o.groups.push(value("the name of a group")?),
            "--project" => o.projects.push(value("the id of a project")?),
            "--machine" => o.machine = Some(value("the id of a machine")?),
            "--only-live" => o.only_live = Some(on_or_off(&name, &value("on or off")?)?),
            "--help" | "-h" => o.words = vec!["help".into()],
            "--version" | "-V" => o.words = vec!["version".into()],
            n if n.starts_with('-') => return Err(format!("Unknown option: {n}. See boardlings --help.")),
            _ => o.words.push(name),
        }
        if inline.is_some() {
            return Err("This option does not take a value. See boardlings --help.".into());
        }
    }
    Ok(o)
}

#[tokio::main(worker_threads = 2)]
async fn main() -> ExitCode {
    let mut serves = false;
    let done = match read(std::env::args().skip(1)) {
        Ok(o) => {
            serves = o.serves();
            run(o).await
        }
        Err(e) => Err(e),
    };
    match done {
        Ok(()) if !serves && util::lost() => {
            err!("Could not write the whole answer.");
            ExitCode::FAILURE
        }
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            err!("{e}");
            ExitCode::FAILURE
        }
    }
}
async fn run(o: Options) -> Out<()> {
    let words: Vec<&str> = o.words.iter().map(String::as_str).collect();
    let signs = o.sign_in.is_some() || o.client.is_some() || o.secret_file.is_some() || o.spare_key;
    if !o.serves() && (o.host.is_some() || o.public.is_some() || o.port.is_some() || o.no_open || o.require_key || o.new_key || signs)
        || (o.purge && words != ["uninstall"])
        || (o.with_t3 && !matches!(words.as_slice(), ["key", "new", _] | ["people", "add", _]))
        || (o.space.is_some() && !matches!(words.as_slice(), ["key" | "door", "new", _] | ["people", "add", _] | ["t3", "route"]))
        || ((o.per_hour.is_some() || o.when_done.is_some()) && !matches!(words.as_slice(), ["door", "new" | "set", _]))
        || ((o.owner.is_some() || o.person_tag.is_some() || o.proof.is_some() || !o.asks.is_empty() || !o.hide.is_empty()) && !matches!(words.as_slice(), ["space", "set", _]))
        || (!o.titles.is_empty() && !matches!(words.as_slice(), ["t3", "leave-out" | "route"]))
        || (!o.groups.is_empty() && words != ["t3", "route"])
        || ((!o.projects.is_empty() || o.machine.is_some() || o.only_live.is_some()) && words != ["t3", "leave-out"])
    {
        return Err("This option does not go with this command. See boardlings --help.".into());
    }
    match words.as_slice() {
        [] => serve(o, false).await,
        ["demo"] => serve(o, true).await,
        ["status"] => status(),
        ["disconnect"] => disconnect().await,
        ["t3", "leave-out"] => leave_out(&o),
        ["t3", "route"] => route(&o),
        ["key", "new", name] => {
            let (access, space) = (access()?, o.space.as_deref().unwrap_or(MAIN));
            let key = access.new_key(name, o.with_t3, space).map_err(say)?;
            out!("{key}");
            let spaces = access.spaces().map_err(say)?;
            if let Some(s) = spaces.iter().find(|s| s.id == space).filter(|_| spaces.len() > 1) {
                err!("This agent opens only the space {}.", s.title());
            }
            err!("{}", if o.with_t3 { "This agent sees the whole board, with the T3 Code conversations." } else { "This agent does not see the T3 Code cards. To allow it, make a key with --with-t3." });
            err!("Keep this key now: it is not shown again.\nMCP address: <board address>/mcp, with the header Authorization: Bearer <key>");
            Ok(())
        }
        ["key", "list"] => {
            for k in access()?.keys().map_err(say)? {
                let space = if k.space == MAIN { String::new() } else { format!("  space {}", k.space) };
                out!("{}  created {}{space}{}", k.name, k.created, if k.t3 { "  sees T3 Code" } else { "" });
            }
            Ok(())
        }
        ["key", "revoke", name] => {
            if !access()?.revoke(name).map_err(say)? {
                return Err(format!("There is no key named {name}."));
            }
            out!("The key {name} no longer works.");
            Ok(())
        }
        ["door", "new", name] => {
            let (access, space) = (access()?, o.space.as_deref().unwrap_or(MAIN));
            let password = access.new_door(name, space, Terms { per_hour: o.per_hour, when_done: o.when_done }).map_err(say)?;
            out!("{password}");
            err!("This door takes errors for the space {space}. It reads nothing and changes nothing else.");
            err!("Keep this password now: it is not shown again.\nAddress: <board address>{}, with the header Authorization: Bearer <password>", door::PATH);
            Ok(())
        }
        ["door", "set", name] => {
            if o.per_hour.is_none() && o.when_done.is_none() {
                return Err("Say what to change: --per-hour or --when-done. See boardlings --help.".into());
            }
            let access = access()?;
            access.door(name, None).and_then(|_| access.change_door(name, Terms { per_hour: o.per_hour, when_done: o.when_done })).map_err(say)?;
            print_door(&access.door(name, None).map_err(say)?);
            Ok(())
        }
        ["door", "list"] => {
            access()?.doors().map_err(say)?.iter().for_each(print_door);
            Ok(())
        }
        ["door", "revoke", name] => {
            let access = access()?;
            access.door(name, None).and_then(|_| access.revoke_door(name)).map_err(say)?;
            out!("The door {name} no longer works.");
            Ok(())
        }
        ["space", "new", name] => {
            let id = spaces::create(&folder()?, &access()?, name).map_err(say)?;
            out!("Created the space {}. Its id is {id}.", name.trim());
            out!("Create a key for an agent in it with: boardlings key new <name> --space {id}");
            Ok(())
        }
        ["space", "list"] => {
            for s in access()?.spaces().map_err(say)? {
                out!("{}  {}", s.id, s.title());
            }
            Ok(())
        }
        ["space", "rename", id, name] => {
            access()?.rename_space(id, name).map_err(say)?;
            out!("The space {id} is now called {}.", name.trim());
            Ok(())
        }
        ["space", "show", id] => {
            print_rules(&space_store(id)?.rules().map_err(say)?);
            Ok(())
        }
        ["space", "set", id] => {
            let change = rules_asked(&o);
            if change.as_object().is_some_and(|c| c.is_empty()) {
                return Err("Say what to change: --owner, --person-tag, --ask, --proof or --hide-tag. See boardlings --help.".into());
            }
            print_rules(&space_store(id)?.change_rules(&change).map_err(say)?);
            Ok(())
        }
        ["space", "delete", id] => delete_space(id).await,
        ["people", "owner", email] => {
            let p = access()?.set_person(email, true, false, &[], By::Terminal).map_err(say)?;
            out!("{} is an owner now, and opens everything.", p.email);
            Ok(())
        }
        ["people", "add", email] => {
            let ids: Vec<String> = o.space.as_deref().ok_or("Say what this person opens, with --space <id>. See boardlings space list.")?.split(',').map(|s| s.trim().into()).collect();
            let access = access()?;
            // On the board, somebody else has to take over first. Here, it only takes a warning.
            let p = access.set_person(email, false, o.with_t3, &ids, By::Terminal).map_err(say)?;
            out!("{} is a guest now, and opens only: {}.{}", p.email, p.spaces.join(", "), if p.t3 { " They see the T3 Code cards there." } else { "" });
            no_owner(&access)
        }
        ["people", "list"] => {
            for p in access()?.people().map_err(say)? {
                out!("{}  {}{}{}", p.email, p.role(), if p.owner { String::new() } else { format!("  {}", p.spaces.join(",")) }, if p.t3 && !p.owner { "  sees T3 Code" } else { "" });
            }
            Ok(())
        }
        ["people", "remove", email] => {
            let access = access()?;
            if !access.remove_person(email, By::Terminal).map_err(say)? {
                return Err(format!("{email} is not on the list."));
            }
            out!("{email} is off the list, and signed out of every device.");
            no_owner(&access)
        }
        ["people", "release", email] => {
            if !access()?.release_person(email, By::Terminal).map_err(say)? {
                return Err(format!("{email} is not on the list."));
            }
            out!("{email} is signed out of every device. The next account that comes in with this address is the one that stays.");
            Ok(())
        }
        ["backup", folder] => {
            let c = backup::backup(&paths::data_dir()?, folder.as_ref())?;
            tell(&c);
            out!("Checked, and saved in {}", c.folder.display());
            out!("The copy has no sessions, no T3 Code token and no client secret.");
            Ok(())
        }
        ["restore", copy] => {
            // Not `folder()`: this is the one command that goes on after a restore that was cut short.
            let d = paths::data_dir()?;
            paths::prepare(&d).map_err(io("Could not prepare the data folder"))?;
            let _lock = paths::lock(&d).map_err(io("Could not lock the data folder"))?.ok_or("Boardlings is running. Stop it first, then restore.")?;
            let c = backup::restore(copy.as_ref(), &d)?;
            tell(&c);
            out!("Checked, and brought back to {}", c.folder.display());
            out!("The keys and the people are those of the day of the copy. Look at them with: boardlings key list, boardlings people list");
            out!("Everybody signs in again. To see the T3 Code cards, connect it again on the board.");
            Ok(())
        }
        ["uninstall"] => uninstall(o.purge).await,
        ["help"] => {
            out!("{HELP}");
            Ok(())
        }
        ["version"] => {
            out!("boardlings {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err("Unknown command. See boardlings --help.".into()),
    }
}
fn print_door(d: &door::Door) {
    out!("{}  created {}  space {}  up to {} an hour  when done: {}", d.name, d.created, d.space, d.per_hour, d.when_done.key());
}
fn folder() -> Out<PathBuf> {
    let d = paths::data_dir()?;
    if backup::half(&d) {
        return Err(backup::HALF.into());
    }
    paths::prepare(&d).map_err(io("Could not prepare the data folder"))?;
    Ok(d)
}
fn access() -> Out<Access> {
    Access::open(Some(&folder()?.join(paths::DATABASE))).map_err(|e| format!("Could not open the database: {e}"))
}

fn tell(c: &backup::Copied) {
    for (s, cards) in &c.spaces {
        out!("{}: {cards} {}", s.title(), if *cards == 1 { "card" } else { "cards" });
    }
}
/// Somebody with this command can always fix it, so it is only said.
fn no_owner(access: &Access) -> Out<()> {
    if !access.people().map_err(say)?.iter().any(|p| p.owner) {
        err!("No owner is on the list now. Add one with: boardlings people owner <email>");
    }
    Ok(())
}
/// The board of a space, for a command to look at. A running board follows what changes in it.
fn space_store(id: &str) -> Out<Store> {
    let d = folder()?;
    if !access()?.has_space(id).map_err(say)? {
        return Err("There is no space with this id. See boardlings space list.".into());
    }
    let file = if id == MAIN { paths::DATABASE.into() } else { paths::space_file(id) };
    Store::open_existing(&d.join(file)).map_err(|e| format!("Could not open the space: {e}"))
}
/// The rules in the words of the command line, as the API takes them.
fn rules_asked(o: &Options) -> Value {
    let some = |v: &String| if v == "none" { Value::Null } else { json!(v) };
    let mut c = serde_json::Map::new();
    if let Some(v) = &o.owner {
        c.insert("owner".into(), some(v));
    }
    if let Some(v) = &o.person_tag {
        c.insert("personTag".into(), some(v));
    }
    if let Some(v) = o.proof {
        c.insert("proof".into(), json!(v));
    }
    if !o.asks.is_empty() {
        let ask = |a: &String| match a.split_once(':') {
            Some((name, example)) => json!({ "name": name, "example": example }),
            None if KNOWN.iter().any(|k| k.0 == a) => json!(a),
            None => json!({ "name": a }),
        };
        c.insert("asks".into(), o.asks.iter().filter(|a| *a != "none").map(ask).collect());
    }
    if !o.hide.is_empty() {
        c.insert("hiddenTags".into(), o.hide.iter().filter(|t| *t != "none").map(|t| json!(t)).collect());
    }
    c.into()
}
fn print_rules(r: &Rules) {
    let v = r.json();
    out!("Owner: {}", v["owner"].as_str().unwrap_or("none"));
    out!("Tag for a person: {}", v["personTag"].as_str().unwrap_or("none"));
    let asks = r.asks();
    out!("A card for an agent has to say: {}", if asks.is_empty() { "only its title".into() } else { asks.iter().map(|a| a.name()).collect::<Vec<_>>().join(", ") });
    out!("Proof when a card is done: {}", if r.proof { "on" } else { "off" });
    out!("Tags that do not show on a closed card: {}", if r.hidden().is_empty() { "none".into() } else { r.hidden().join(", ") });
}
/// `boardlings t3 leave-out`: says what stays off the board, after changing what was asked.
fn leave_out(o: &Options) -> Out<()> {
    if o.machine.is_some() && !o.projects.iter().any(|p| p != "none") {
        return Err("--machine goes with --project. See boardlings --help.".into());
    }
    // Most names have a space, and a name would leave nothing out. A project with such an id can be left out on the board.
    if o.projects.iter().any(|p| p.contains(char::is_whitespace)) {
        return Err("Use the id of the project, and not its name.".into());
    }
    let access = access()?;
    if !o.titles.is_empty() || !o.projects.is_empty() || o.only_live.is_some() {
        let (none, machine) = (|l: &[String]| l.iter().any(|x| x == "none"), o.machine.as_deref().unwrap_or(""));
        access
            .change_leave_out(&Change {
                forget_titles: none(&o.titles),
                titles: o.titles.iter().filter(|t| *t != "none").cloned().collect(),
                only_live: o.only_live,
                forget_projects: none(&o.projects),
                projects: o.projects.iter().filter(|p| *p != "none").map(|p| project_key(machine, p)).collect(),
                ..Default::default()
            })
            .map_err(say)?;
        spaces::leave_out(&folder()?, &access).map_err(say)?;
    }
    let rule = access.leave_out().map_err(say)?;
    let list = |l: Vec<String>| if l.is_empty() { "none".into() } else { l.join(", ") };
    let project = |k: &String| match machine_in(k) {
        "" => k.clone(),
        machine => format!("{} on machine {machine}", project_in(k)),
    };
    out!("Left out, by how the title begins: {}", list(rule.titles.clone()));
    out!("Projects left out: {}", list(rule.projects.iter().map(project).collect()));
    out!("Only what is going on: {}", if rule.only_live { "on" } else { "off" });
    Ok(())
}
/// `boardlings t3 route`: says which titles and groups have a space of their own, after changing what was asked.
fn route(o: &Options) -> Out<()> {
    let none = |l: &[String]| l.iter().any(|x| x == "none");
    let new = |l: &[String], space: &str| l.iter().filter(|x| *x != "none").map(|x| (x.clone(), space.to_string())).collect::<Vec<_>>();
    let sends = o.titles.iter().chain(&o.groups).any(|x| x != "none");
    if sends != o.space.is_some() {
        return Err("--title and --group go with --space, and --space with one of them. See boardlings --help.".into());
    }
    let access = access()?;
    if !o.titles.is_empty() || !o.groups.is_empty() {
        let space = o.space.as_deref().unwrap_or(MAIN);
        access.change_leave_out(&Change { forget_title_spaces: none(&o.titles), title_spaces: new(&o.titles, space), forget_group_spaces: none(&o.groups), group_spaces: new(&o.groups, space), ..Default::default() }).map_err(say)?;
        spaces::leave_out(&folder()?, &access).map_err(say)?;
    }
    let rule = access.leave_out().map_err(say)?;
    let list = |l: &[(String, String)]| if l.is_empty() { " none".into() } else { l.iter().map(|(name, space)| format!("\n  {name} -> {space}")).collect::<String>() };
    out!("Space by how the title begins:{}", list(&rule.title_spaces));
    out!("Space by group:{}", list(&rule.group_spaces));
    Ok(())
}
async fn delete_space(id: &str) -> Out<()> {
    let (d, access) = (folder()?, access()?);
    let s = access.spaces().map_err(say)?.into_iter().find(|s| s.id == id).ok_or("There is no space with this id. See boardlings space list.")?;
    if id == MAIN {
        return Err("This is the main space. It cannot be deleted.".into());
    }
    let keys = access.keys().map_err(say)?.iter().filter(|k| k.space == id).count();
    let cards = Store::open_existing(&d.join(paths::space_file(id))).ok().and_then(|s| s.count(None).ok()).map_or("its cards".into(), |n| format!("its {n} cards"));
    err!("This deletes the space {}, {cards} and its {keys} agent keys. It cannot be undone.\nIts T3 Code projects go back to the main space.\nType {id} to delete it:", s.title());
    let mut said = String::new();
    std::io::stdin().read_line(&mut said).map_err(io("Could not read the answer"))?;
    if said.trim() != id {
        return Err("Nothing was deleted.".into());
    }
    access.delete_space(id).map_err(say)?;
    out!("Deleted the space {}.", s.title());
    // Windows does not delete a file that a running board has open. The board lets go of it in a second.
    for _ in 0..25 {
        if spaces::clean(&d, &access).map_err(say)? {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    out!("Its file is still in use. Boardlings deletes it the next time it starts.");
    Ok(())
}

fn status() -> Out<()> {
    let d = paths::data_dir()?;
    match paths::running(&d) {
        Some(r) => out!("Board: running at {}", r.url),
        None => out!("Board: not running"),
    }
    match t3::stored(&d.join(paths::TOKEN)) {
        Some((origin, expires)) if expires > util::now_s() => out!("T3 Code: connected to {origin}, read only, until {}", &util::iso(expires)[..10]),
        Some(_) => out!("T3 Code: the connection expired; connect again on the board"),
        None => out!("T3 Code: not connected"),
    }
    // Looking must not create anything.
    if d.join(paths::DATABASE).exists() {
        let access = access()?;
        let spaces = access.spaces().map_err(say)?;
        if spaces.len() > 1 {
            out!("Spaces: {}", spaces.iter().map(|s| format!("{} ({})", s.title(), s.id)).collect::<Vec<_>>().join(", "));
        }
        let names: Vec<String> = access.keys().map_err(say)?.into_iter().map(|k| if k.t3 { format!("{} (sees T3 Code)", k.name) } else { k.name }).collect();
        out!("Agent keys: {}", if names.is_empty() { "none".into() } else { names.join(", ") });
        let people = access.people().map_err(say)?;
        if !people.is_empty() {
            out!("People: {}", people.iter().map(|p| format!("{} ({})", p.email, p.role())).collect::<Vec<_>>().join(", "));
        }
        let doors = access.doors().map_err(say)?;
        if !doors.is_empty() {
            out!("Doors for errors: {}", doors.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "));
        }
    }
    out!("Data: {}", d.display());
    Ok(())
}
async fn disconnect() -> Out<()> {
    let d = paths::data_dir()?;
    let r = t3::disconnect_file(&d.join(paths::TOKEN)).await.map_err(io("Could not delete the token file"))?;
    if d.join(paths::DATABASE).exists() {
        // A running board notices that the file is gone and clears its screen by itself.
        spaces::forget_t3(&d, &access()?).map_err(say)?;
    }
    out!(
        "{}",
        match r {
            None => "T3 Code was not connected.",
            Some(true) => "Disconnected. T3 Code revoked the access, and its cards were deleted.",
            Some(false) => "Disconnected here, and the T3 Code cards were deleted. T3 Code did not answer: revoke Boardlings there, under Settings, Sharing & access.",
        }
    );
    Ok(())
}
async fn uninstall(purge: bool) -> Out<()> {
    let d = paths::data_dir()?;
    if paths::running(&d).is_some() {
        return Err("Boardlings is running. Stop it first, then uninstall.".into());
    }
    let exe = std::env::current_exe().map_err(io("Could not find the program file"))?;
    if exe.file_stem().and_then(|s| s.to_str()) != Some("boardlings") {
        return Err(format!("This program was renamed, so it will not delete itself: {}", exe.display()));
    }
    if purge && d.exists() {
        if t3::disconnect_file(&d.join(paths::TOKEN)).await.map_err(io("Could not delete the token file"))? == Some(false) {
            out!("T3 Code did not answer: revoke Boardlings there, under Settings, Sharing & access.");
        }
        let gone = io("Could not delete your data");
        for f in std::fs::read_dir(&d).map_err(&gone)? {
            let f = f.map_err(&gone)?;
            if f.file_name().to_str().is_some_and(paths::ours) {
                paths::remove(&f.path()).map_err(&gone)?;
            }
        }
        // Only when empty: anything else in there is not ours.
        match std::fs::remove_dir(&d) {
            Ok(()) => out!("Deleted your data: {}", d.display()),
            Err(_) => out!("Deleted your data. The folder has other files, so it stays: {}", d.display()),
        }
    } else if d.exists() {
        // The program is about to go, so it cannot be the one to do this later.
        out!("Your data stays in {}. To delete it too, delete that folder.", d.display());
    }
    // Windows does not delete a running program, but it lets it be moved away.
    #[cfg(windows)]
    let gone = std::fs::rename(&exe, std::env::temp_dir().join(format!("boardlings-removed-{}.exe", util::new_id())));
    #[cfg(not(windows))]
    let gone = std::fs::remove_file(&exe);
    match gone {
        Ok(()) => out!("Deleted the program: {}", exe.display()),
        Err(e) => return Err(format!("Could not delete the program ({e}). Delete it by hand: {}", exe.display())),
    }
    #[cfg(not(windows))]
    clean_shell()?;
    Ok(())
}
/// The installer put its folder in the PATH. The lines stay while there is still a program there.
#[cfg(not(windows))]
fn clean_shell() -> Out<()> {
    let folder = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let Some(home) = folder("HOME").filter(|h| !h.join(".local/bin/boardlings").exists()) else { return Ok(()) };
    let mut wrong = vec![];
    for f in shell::files(&home, folder("ZDOTDIR"), folder("XDG_CONFIG_HOME")) {
        match shell::clean(&f) {
            Some(Ok(said)) => out!("{said}"),
            Some(Err(e)) => wrong.push(e),
            None => {}
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

/// Every address to listen on for a port, or nothing if one of them is taken.
fn listen(ips: &[IpAddr], port: u16) -> std::io::Result<Vec<tokio::net::TcpListener>> {
    // macOS lets one program take 127.0.0.1 and another every address, on the same port. Then one answers for the other.
    if std::net::TcpStream::connect_timeout(&SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port), Duration::from_millis(200)).is_ok() {
        return Err(std::io::ErrorKind::AddrInUse.into());
    }
    ips.iter().map(|ip| net::listen(SocketAddr::new(*ip, port))).collect()
}
/// What was asked for and the board that already runs does not do. Saying yes to `--require-key` would leave it open.
fn unmet(o: &Options, r: &paths::Running) -> Vec<String> {
    let mut all = vec![];
    if let Some(h) = o.host.as_ref().filter(|_| o.host != r.host) {
        all.push(format!("--host {h}"));
    }
    if let Some(p) = o.public.as_ref().filter(|_| o.public != r.public) {
        all.push(format!("--public-url https://{p}"));
    }
    if let Some(p) = o.port.filter(|p| *p != r.port) {
        all.push(format!("--port {p}"));
    }
    if o.require_key && !r.locked {
        all.push("--require-key".into());
    }
    if let Some(p) = o.sign_in.as_ref().filter(|_| o.sign_in != r.sign_in) {
        all.push(format!("--sign-in {p}"));
    }
    if o.spare_key && !r.spare_key {
        all.push("--spare-key".into());
    }
    if o.new_key {
        all.push("--new-access-key".into());
    }
    all
}
/// What `--sign-in` and its friends ask for. All of it, or nothing.
fn sign_in(o: &Options, example: bool) -> Out<Option<signin::SignIn>> {
    let Some(issuer) = &o.sign_in else {
        let alone = [("--client-id", o.client.is_some()), ("--client-secret-file", o.secret_file.is_some()), ("--spare-key", o.spare_key)];
        return alone.iter().find(|x| x.1).map_or(Ok(None), |x| Err(format!("{} only makes sense with --sign-in.", x.0)));
    };
    if example {
        return Err("The example has no list of people, so nobody could sign in.".into());
    }
    let public = o.public.clone().ok_or("--sign-in needs --public-url: accounts only work through https.")?;
    let client = o.client.clone().ok_or("--sign-in needs --client-id, the id your provider gave to this board.")?;
    let config = signin::Config { issuer: issuer.clone(), client, secret: signin::secret(o.secret_file.as_ref())?, public, owner: client::owner };
    signin::SignIn::new(config).map(Some).ok_or("--sign-in needs the address of a provider, such as https://accounts.example.com. Only on this computer may it start with http://.".into())
}
async fn serve(o: Options, example: bool) -> Out<()> {
    if example && o.new_key {
        return Err("The example keeps no access key, so there is none to replace.".into());
    }
    let signs = sign_in(&o, example)?;
    let folder = if example { None } else { Some(folder()?) };
    let _lock = match &folder {
        Some(d) => match paths::lock(d).map_err(io("Could not lock the data folder"))? {
            Some(l) => Some(l),
            None => {
                let r = paths::running(d).ok_or("Another Boardlings is using this data folder.")?;
                let unmet = unmet(&o, &r);
                if !unmet.is_empty() {
                    let (all, key) = (unmet.join(" "), if o.new_key { " The access key was not replaced." } else { "" });
                    return Err(format!("Boardlings is already running at {}, without {all}.{key} Stop it first, then start it with {all}.", r.url));
                }
                out!("Boardlings is already running at {}", r.url);
                if !o.no_open {
                    open_browser(&r.url);
                }
                return Ok(());
            }
        },
        None => None,
    };
    let home = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let mut ips = vec![home];
    let mut extra = None;
    if let Some(h) = &o.host {
        let bare = h.trim_start_matches('[').trim_end_matches(']');
        let ip = match bare.parse::<IpAddr>() {
            Ok(ip) => ip,
            Err(_) => tokio::net::lookup_host((bare, 0)).await.map_err(|_| format!("Could not find the address {h}."))?.next().ok_or(format!("Could not find the address {h}."))?.ip(),
        };
        if ip.is_unspecified() {
            ips = vec![ip];
        } else if ip != home {
            ips.push(ip);
        }
        if !ip.is_loopback() {
            extra = Some(bare.to_string());
        }
    }
    let locked = extra.is_some() || o.public.is_some() || o.require_key;
    let ports = o.port.map_or(PORT..=PORT + 20, |p| p..=p);
    let mut bound = None;
    let mut why = String::new();
    for p in ports {
        match listen(&ips, p) {
            Ok(l) => {
                bound = Some((p, l));
                break;
            }
            Err(e) => why = format!("Could not listen on port {p}: {e}"),
        }
    }
    let (port, listeners) = bound.ok_or(why)?;

    let file = folder.as_ref().map(|d| d.join(paths::DATABASE));
    let db = |e: Fail| e.2;
    let access = Arc::new(Access::open(file.as_deref()).map_err(|e| format!("Could not open the database: {e}"))?);
    let token = folder.as_ref().map(|d| d.join(paths::TOKEN));
    let connected = token.as_ref().is_some_and(|t| t3::stored(t).is_some());
    let spaces = Arc::new(Spaces::open(folder.clone(), access.clone(), example, connected).map_err(db)?);
    let (candidates, cli) = match std::env::var("BOARDLINGS_T3_ORIGIN").ok().filter(|v| !v.trim().is_empty()) {
        Some(v) => (vec![Origin::parse(&v).ok_or("BOARDLINGS_T3_ORIGIN has to start with https://, or be on this computer, such as http://localhost:3773.")?], None),
        None => (["http://localhost:3773", "http://127.0.0.1:3773"].iter().filter_map(|o| Origin::parse(o)).collect(), Some("t3".into())),
    };
    let t3 = Arc::new(
        t3::T3::new(
            t3::Config { token, candidates, cli, port, every: Duration::from_secs(3), look_again: Duration::from_secs(30), machines: Duration::from_secs(15), slowest: t3::SLOWEST, public: o.public.clone(), owner: client::owner },
            spaces.clone(),
            access.clone(),
        )
        .map_err(db)?,
    );
    // With a sign-in the key opens nothing, unless it was asked for as a spare.
    let keyed = locked && (signs.is_none() || o.spare_key);
    let owners = access.people().map_err(db)?.iter().filter(|p| p.owner).count();
    let key = if o.new_key || (keyed && !access.has_access_key().map_err(db)?) { Some(access.new_access_key().map_err(db)?) } else { None };
    let app = http::App::new(spaces, access, t3, http::Hosts { port, extra: extra.clone(), public: o.public.clone() }, locked);
    let signed = signs.is_some();
    let app = Arc::new(match signs {
        Some(s) => app.with_sign_in(s, o.spare_key).map_err(say)?,
        None => app,
    });
    let routes = http::routes(app.clone());
    let servers: Vec<_> = listeners.into_iter().map(|l| tokio::spawn(net::serve(l, routes.clone(), net::STALLED))).collect();
    http::background(&app);

    let url = format!("http://127.0.0.1:{port}");
    if let Some(d) = &folder {
        paths::write_running(d, &paths::Running { url: url.clone(), port, host: o.host.clone(), public: o.public.clone(), locked, sign_in: o.sign_in.clone(), spare_key: o.spare_key }).map_err(io("Could not write to the data folder"))?;
    }
    out!("Boardlings is running at {url}");
    if let Some(p) = &o.public {
        out!("Through your proxy: https://{p}");
        out!("The proxy has to pass on the Host it received, unchanged.");
    } else if let Some(h) = &extra {
        let any = h.parse::<IpAddr>().is_ok_and(|ip| ip.is_unspecified());
        if any {
            out!("Other devices reach it at this computer's address, port {port}.");
        } else {
            out!("Other devices: http://{}:{port}", if h.contains(':') { format!("[{h}]") } else { h.clone() });
        }
    }
    match key {
        Some(k) => out!("Access key (shown only now): {k}"),
        None if keyed => {
            out!("It asks for the access key you already have. Lost it? Start with --new-access-key.");
            if signed {
                out!("That key enters as an owner. Did you ever give it to others? Change it: start with --new-access-key.");
            }
        }
        None => {}
    }
    if o.new_key {
        out!("The old key and the sessions opened with it no longer work.");
        if !keyed && signed {
            out!("This board does not take a key now, only accounts. It does with --spare-key.");
        } else if !locked {
            out!("This board does not ask for a key now. It does with --require-key, --host or --public-url.");
        }
    }
    if let (Some(at), Some(p)) = (&o.sign_in, &o.public) {
        out!("People enter with their account at {at}. The way back to register there: https://{p}{}", signin::BACK);
        if owners == 0 {
            out!("Nobody can enter as an owner yet. Add yourself with: boardlings people owner <email>");
        }
    }
    if extra.is_some() {
        out!("What reaches this computer from another one is not encrypted. Use it only on a network you trust.");
    }
    out!("Press Ctrl+C to stop.");
    if !o.no_open {
        open_browser(&url);
    }
    wait_for_stop().await;
    for s in servers {
        s.abort();
    }
    if let Some(d) = &folder {
        paths::clear_running(d);
    }
    Ok(())
}
async fn wait_for_stop() {
    #[cfg(unix)]
    if let Ok(mut t) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! { _ = t.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
/// The address is always printed too, so a computer without a browser loses nothing.
fn open_browser(url: &str) {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    let _ = c.arg(url).env_remove(signin::SECRET).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// `--purge` promises to delete everything we write, so the list has to know every file.
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn args(a: &[&str]) -> Out<Options> {
        read(a.iter().map(|s| s.to_string()))
    }
    #[test]
    fn reads_the_command_line() {
        let o = args(&["demo", "--port", "5000", "--host=0.0.0.0", "--no-open"]).unwrap();
        assert_eq!((o.words, o.port, o.host.as_deref(), o.no_open), (vec!["demo".to_string()], Some(5000), Some("0.0.0.0"), true));
        assert_eq!(args(&["--public-url", "https://Board.Example/"]).unwrap().public.as_deref(), Some("board.example"));
        assert!(args(&["--public-url", "http://board.example"]).is_err());
        for bad in [&["--port"][..], &["--port", "x"], &["--port", "0"], &["--nope"], &["--no-open=1"], &["--host", "--no-open"]] {
            assert!(args(bad).is_err(), "{bad:?}");
        }
    }
    #[test]
    fn purge_knows_every_file() {
        for f in [paths::DATABASE, paths::TOKEN] {
            assert!(paths::FILES.contains(&f) && Path::new(f).components().count() == 1);
        }
        let file = paths::space_file("studio-2");
        for ours in [paths::DATABASE.into(), file.clone(), format!("{file}-wal"), format!("{file}-shm")] {
            assert!(paths::ours(&ours), "{ours}");
        }
        for not in ["space-.db", "space-Studio.db", "space-studio.db.bak", "my-space-studio.db", "space-a/../b.db", "yours.txt"] {
            assert!(!paths::ours(not), "{not}");
        }
    }
}
