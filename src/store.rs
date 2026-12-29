//! Everything that writes to disk: saving edits, syncing accounts, backups and preferences.
//!
//! Each change is backed up first, written to a temporary file and moved into place. If any
//! part fails, the files already written are put back.

use crate::{
    cfg::Scripts,
    keys,
    steam::{Account, Bind, Config, KEYS, LAUNCH_PATH, MACHINE, Steam, USER, VIDEO, convar_name},
    vdf,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, String>;

/// Values that identify the player or this PC's trust state, which stay with each account.
const OWN: [&str; 3] = ["name", "password", "trusted_launch"];
const LAUNCH_BACKUP: &str = "launch_options.txt";
const CREATED: &str = "created.txt";
const SCRIPTS: &str = "game_cfg";
pub const UNBOUND: &str = "<unbound>";

pub fn running(program: &str) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::*, System::Diagnostics::ToolHelp::*};
        // SAFETY: the entry is a plain struct with its size set, and the handle is closed.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            let mut more = Process32FirstW(snapshot, &mut entry);
            while more != 0 && !found {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                found = name.eq_ignore_ascii_case(program);
                more = Process32NextW(snapshot, &mut entry);
            }
            CloseHandle(snapshot);
            found
        }
    }
    #[cfg(not(windows))]
    {
        let _ = program;
        false
    }
}

/// The app's own folder, for preferences and backups.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) { "APPDATA" } else { "HOME" };
    let base = std::env::var_os(base).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(if cfg!(windows) { "ConfigCenter" } else { ".configcenter" })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    pub main: Option<u32>,
    /// Accounts left out of a sync.
    pub skip: BTreeSet<u32>,
    pub launch_options: bool,
    /// The player has seen the sync page and synced once, so the button can act directly.
    pub ready: bool,
}

impl Prefs {
    pub fn load(dir: &Path) -> Prefs {
        let mut prefs = Prefs { launch_options: true, ..Default::default() };
        for line in fs::read_to_string(dir.join("settings.txt")).unwrap_or_default().lines() {
            match line.split_once('=') {
                Some(("main", id)) => prefs.main = id.parse().ok(),
                Some(("skip", id)) => prefs.skip.extend(id.parse::<u32>().ok()),
                Some(("launch_options", on)) => prefs.launch_options = on == "1",
                Some(("ready", on)) => prefs.ready = on == "1",
                _ => {}
            }
        }
        prefs
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        let mut text = String::new();
        if let Some(id) = self.main {
            text += &format!("main={id}\n");
        }
        for id in &self.skip {
            text += &format!("skip={id}\n");
        }
        text += &format!("launch_options={}\n", self.launch_options as u8);
        text += &format!("ready={}\n", self.ready as u8);
        fs::create_dir_all(dir)
            .and_then(|()| fs::write(dir.join("settings.txt"), text))
            .map_err(|e| format!("Couldn't save ConfigCenter's own settings: {e}"))
    }
}

/// One setting or bind that differs between two accounts.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub name: String,
    pub main: Option<String>,
    pub other: Option<String>,
}

pub fn differences(main: &Config, other: &Config, launch_options: bool) -> Vec<Difference> {
    let flat = |config: &Config| -> BTreeMap<String, String> {
        let settings = config
            .settings
            .iter()
            .filter(|(name, _)| !OWN.contains(&name.as_str()))
            .map(|(name, value)| (name.clone(), value.clone()));
        let binds = config
            .binds
            .iter()
            .filter(|bind| bind.script.is_none())
            .map(|Bind { key, command, .. }| (format!("Key {}", key.to_uppercase()), command.clone()));
        let launch = launch_options
            .then(|| config.launch_options.clone())
            .flatten()
            .map(|options| ("Launch options".to_owned(), options));
        settings.chain(binds).chain(launch).collect()
    };
    let (main, other) = (flat(main), flat(other));
    let names: BTreeSet<&String> = main.keys().chain(other.keys()).collect();
    names
        .into_iter()
        .filter(|name| main.get(*name) != other.get(*name))
        .map(|name| Difference {
            name: name.clone(),
            main: main.get(name).cloned(),
            other: other.get(name).cloned(),
        })
        .collect()
}

/// Files to write for one account, and its new launch options if they change.
#[derive(Default)]
struct Plan {
    /// `None` removes a file that an earlier sync created.
    files: Vec<(&'static str, Option<String>)>,
    launch_options: Option<Option<String>>,
    /// Scripts in the game's cfg folder, by relative path. Every account shares them.
    scripts: Vec<(PathBuf, String)>,
}

fn read(path: &Path) -> Result<Option<String>> {
    match fs::read(path) {
        // Never rewrite a file we can't represent exactly.
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| format!("{} has characters that can't be read safely", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Couldn't read {}: {e}", path.display())),
    }
}

fn write(path: &Path, text: &str) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".configcenter-tmp");
    let temporary = path.with_file_name(name);
    fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, path)).map_err(|e| {
        let _ = fs::remove_file(&temporary);
        format!("Couldn't write {}: {e}", path.display())
    })
}

fn put(path: &Path, text: Option<&str>) -> Result<()> {
    match text {
        Some(text) => write(path, text),
        None => match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                Err(format!("Couldn't remove {}: {e}", path.display()))
            }
            _ => Ok(()),
        },
    }
}

/// CS2 keeps a second copy of the two files it stores in Steam Cloud. If the copies differ, it
/// can bring back the old settings from the cloud, so both are always written together.
fn cloud_copy(name: &str) -> Option<String> {
    [USER, KEYS].contains(&name).then(|| format!("{name}_lastclouded"))
}

fn block(name: &str) -> &'static [&'static str] {
    match name {
        VIDEO => &["video.cfg"],
        KEYS => &["config", "bindings"],
        _ => &["config", "convars"],
    }
}

fn check_closed(steam_too: bool) -> Result<()> {
    if running("cs2.exe") {
        return Err("Close CS2 first. It overwrites these files when it closes.".into());
    }
    if steam_too && running("steam.exe") {
        return Err("Exit Steam first. It overwrites launch options when it closes.".into());
    }
    Ok(())
}

/// Backs up, then writes. Returns the backup folder, or `None` if nothing needed changing.
fn apply(steam: &Steam, data: &Path, account: &Account, plan: Plan, why: &str) -> Result<Option<PathBuf>> {
    let mut writes: Vec<(PathBuf, String, Option<String>)> = Vec::new();
    for (name, text) in plan.files {
        let mut names = vec![name.to_owned()];
        names.extend(cloud_copy(name));
        for name in names {
            let path = account.dir.join(&name);
            if read(&path)? != text {
                writes.push((path, name, text.clone()));
            }
        }
    }
    let own_files = !writes.is_empty();
    for (name, text) in plan.scripts {
        let path = steam.game_cfg.as_ref().ok_or("CS2's cfg folder wasn't found.")?.join(&name);
        let text = Some(text);
        if read(&path)? != text {
            writes.push((path, Path::new(SCRIPTS).join(name).display().to_string(), text));
        }
    }
    let launch = plan.launch_options.filter(|new| *new != steam.launch_options(account.id));
    if writes.is_empty() && launch.is_none() {
        return Ok(None);
    }
    // The game never writes to its cfg folder, so scripts can change while it runs.
    if own_files || launch.is_some() {
        check_closed(launch.is_some())?;
    }

    let local = steam.local_config(account.id);
    let old_local = launch.as_ref().map(|_| read(&local)).transpose()?.flatten();
    let new_local = match &launch {
        Some(options) => {
            let edited = old_local.as_ref().and_then(|text| {
                let matches = |key: &str| key.eq_ignore_ascii_case("LaunchOptions");
                vdf::edit(text, &LAUNCH_PATH, "LaunchOptions", matches, options.as_deref())
            });
            Some(edited.ok_or("Couldn't set launch options. Start CS2 once on this account, then try again.")?)
        }
        None => None,
    };

    let backup = new_backup(data, account.id)?;
    let save = |name: &str, bytes: &[u8]| {
        let path = backup.join(name);
        let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
        folder.and_then(|()| fs::write(path, bytes)).map_err(|e| format!("Couldn't make a backup, so nothing was changed: {e}"))
    };
    save("about.txt", format!("{}\n{why}\n", account.name).as_bytes())?;
    let mut created = String::new();
    let mut old: Vec<(PathBuf, Option<String>)> = Vec::new();
    for (path, name, _) in &writes {
        let text = read(path)?;
        match &text {
            Some(text) => save(name, text.as_bytes())?,
            None => created += &format!("{name}\n"),
        }
        old.push((path.clone(), text));
    }
    if !created.is_empty() {
        save(CREATED, created.as_bytes())?;
    }
    if launch.is_some() {
        save(LAUNCH_BACKUP, steam.launch_options(account.id).unwrap_or_default().as_bytes())?;
        old.push((local.clone(), old_local));
    }

    let all = writes
        .iter()
        .map(|(path, _, text)| (path, text.as_deref()))
        .chain(new_local.iter().map(|text| (&local, Some(text.as_str()))));
    for (path, text) in all {
        if let Err(error) = put(path, text) {
            for (path, text) in &old {
                let _ = put(path, text.as_deref());
            }
            return Err(format!("{error}. The files were put back as they were."));
        }
    }
    Ok(Some(backup))
}

/// Saves edited settings and binds to the files they came from. A bind of `None` clears the key.
pub fn save_edits(
    steam: &Steam,
    data: &Path,
    account: &Account,
    config: &Config,
    edits: &BTreeMap<String, String>,
    binds: &BTreeMap<String, Option<String>>,
) -> Result<bool> {
    let mut files: BTreeMap<&'static str, String> = BTreeMap::new();
    for (name, value) in edits {
        // New crosshair names are the only ones safe to add; others can need a `$n` suffix.
        let home = match config.homes.get(name) {
            Some(home) => *home,
            None if name.starts_with("cl_crosshair") => USER,
            None => return Err(format!("{name} isn't saved for this account yet. Start CS2 once first.")),
        };
        let text = match files.remove(home) {
            Some(text) => text,
            None => read(&account.dir.join(home))?.ok_or(format!("{home} is missing. Start CS2 once first."))?,
        };
        let same = |key: &str| convar_name(key) == *name;
        let parsed = vdf::parse(&text);
        let old = parsed.path(block(home)).and_then(|b| b.pairs().find(|(k, _)| same(k)).map(|(_, v)| v));
        // Switches keep the style the file already uses.
        let value = match (old, value.as_str()) {
            (Some("true" | "false"), "1") => "true",
            (Some("true" | "false"), "0") => "false",
            (_, value) => value,
        };
        let edited = vdf::edit(&text, block(home), name, same, Some(value))
            .ok_or(format!("{home} is damaged, so it wasn't changed."))?;
        files.insert(home, edited);
    }
    let mut plan = Plan::default();
    if !binds.is_empty() {
        let mut text = read(&account.dir.join(KEYS))?.ok_or("This account has no saved binds yet. Start CS2 on it once first.")?;
        let mut scripts = match &steam.game_cfg {
            Some(dir) => Scripts::load(|path| read(&dir.join(path)))?,
            None => Scripts::default(),
        };
        for (key, command) in binds {
            let command = command.as_deref().map(str::trim).filter(|command| !command.is_empty());
            if command.is_some_and(|c| c.contains(['"', '\n', '\r'])) {
                return Err(format!("The command on {} can't contain quotation marks.", keys::label(key)));
            }
            // CS2 marks a cleared key this way. Without it, the default bind would come back.
            let value = command.unwrap_or(UNBOUND);
            text = vdf::edit(&text, block(KEYS), &keys::file_name(key), |k| keys::same(k, key), Some(value))
                .ok_or(format!("{KEYS} is damaged, so it wasn't changed."))?;
            scripts.set_bind(key, command);
        }
        files.insert(KEYS, text);
        plan.scripts.extend(scripts.files);
    }
    plan.files = files.into_iter().map(|(name, text)| (name, Some(text))).collect();
    Ok(apply(steam, data, account, plan, "Before saving edits")?.is_some())
}

/// Saves a script edited as text. `before` is what was on screen when editing began.
pub fn save_script(steam: &Steam, data: &Path, account: &Account, path: &Path, before: &str, text: String) -> Result<bool> {
    let name = steam.game_cfg.as_ref().and_then(|dir| path.strip_prefix(dir).ok()).ok_or("That file can't be edited here.")?;
    if read(path)?.as_deref() != Some(before) {
        return Err(format!("{} was changed by another program. Discard your changes to load it.", name.display()));
    }
    let plan = Plan { scripts: vec![(name.to_owned(), text)], ..Default::default() };
    Ok(apply(steam, data, account, plan, &format!("Before editing {}", name.display()))?.is_some())
}

/// Reads a file only if saving it again would keep every character.
pub fn read_exact(path: &Path) -> Option<String> {
    read(path).ok().flatten()
}

/// Makes one account match the main account. Returns whether anything changed.
pub fn sync(steam: &Steam, data: &Path, main: &Account, to: &Account, launch_options: bool) -> Result<bool> {
    if main.id == to.id {
        return Ok(false);
    }
    let mut plan = Plan::default();
    for name in [VIDEO, MACHINE, USER, KEYS] {
        let Some(mut text) = read(&main.dir.join(name))? else { continue };
        if vdf::parse(&text).path(block(name)).is_none_or(|b| b.entries().is_empty()) {
            return Err(format!("The main account's {name} is empty or damaged, so nothing was copied."));
        }
        if [MACHINE, USER].contains(&name) {
            let theirs = read(&to.dir.join(name))?.map(|text| vdf::parse(&text));
            for own in OWN {
                let value = theirs.as_ref().and_then(|v| v.path(block(name))?.get(own)?.text());
                let has = vdf::parse(&text).path(block(name)).is_some_and(|b| b.get(own).is_some());
                if value.is_some() || has {
                    let matches = |key: &str| key.eq_ignore_ascii_case(own);
                    text = vdf::edit(&text, block(name), own, matches, value)
                        .ok_or(format!("The main account's {name} is damaged, so nothing was copied."))?;
                }
            }
        }
        plan.files.push((name, Some(text)));
    }
    if plan.files.is_empty() {
        return Err("The main account has no CS2 settings to copy.".into());
    }
    if launch_options {
        plan.launch_options = Some(steam.launch_options(main.id));
    }
    Ok(apply(steam, data, to, plan, &format!("Before syncing from {}", main.name))?.is_some())
}

#[derive(Debug, Clone)]
pub struct Backup {
    pub dir: PathBuf,
    pub id: u32,
    pub time: u64,
    pub account: String,
    pub why: String,
}

fn new_backup(data: &Path, id: u32) -> Result<PathBuf> {
    let failed = |e: io::Error| format!("Couldn't make a backup, so nothing was changed: {e}");
    let all = data.join("backups");
    fs::create_dir_all(&all).map_err(failed)?;
    let mut time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    loop {
        // Two changes in the same millisecond must not share a folder.
        let dir = all.join(format!("{time}-{id}"));
        match fs::create_dir(&dir) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => time += 1,
            result => return result.map(|()| dir).map_err(failed),
        }
    }
}

/// Newest first.
pub fn backups(data: &Path) -> Vec<Backup> {
    let mut all: Vec<Backup> = fs::read_dir(data.join("backups"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (time, id) = name.split_once('-')?;
            let about = fs::read_to_string(entry.path().join("about.txt")).ok()?;
            let mut lines = about.lines();
            Some(Backup {
                dir: entry.path(),
                id: id.parse().ok()?,
                time: time.parse().ok()?,
                account: lines.next()?.to_owned(),
                why: lines.next().unwrap_or_default().to_owned(),
            })
        })
        .collect();
    all.sort_by_key(|backup| std::cmp::Reverse(backup.time));
    all
}

/// Puts a backup's files back. The current files are backed up first, so this can be undone.
pub fn restore(steam: &Steam, data: &Path, backup: &Backup) -> Result<()> {
    let account = steam
        .accounts
        .iter()
        .find(|a| a.id == backup.id)
        .ok_or("That account is no longer on this PC.")?;
    let mut plan = Plan::default();
    let created = read(&backup.dir.join(CREATED))?.unwrap_or_default();
    for name in [VIDEO, MACHINE, USER, KEYS] {
        match read(&backup.dir.join(name))? {
            Some(text) => plan.files.push((name, Some(text))),
            None if created.lines().any(|line| line == name) => plan.files.push((name, None)),
            None => {}
        }
    }
    if let Some(options) = read(&backup.dir.join(LAUNCH_BACKUP))? {
        plan.launch_options = Some((!options.is_empty()).then_some(options));
    }
    let folder = backup.dir.join(SCRIPTS);
    let mut waiting = vec![folder.clone()];
    while let Some(dir) = waiting.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                waiting.push(path);
            } else if let (Some(text), Ok(name)) = (read(&path)?, path.strip_prefix(&folder)) {
                plan.scripts.push((name.to_owned(), text));
            }
        }
    }
    apply(steam, data, account, plan, "Before restoring a backup").map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steam::tests::sample_root;

    /// A private copy of the sample Steam folder, removed when dropped.
    struct Sandbox(PathBuf);

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            let dir = std::env::temp_dir().join(format!("configcenter-{name}-{}", std::process::id()));
            copy(&sample_root(), &dir.join("steam"));
            Sandbox(dir)
        }
        fn steam(&self) -> Steam {
            Steam::open(&self.0.join("steam"))
        }
        fn data(&self) -> PathBuf {
            self.0.join("data")
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap().flatten() {
            let to = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &to);
            } else {
                fs::copy(entry.path(), to).unwrap();
            }
        }
    }

    fn account(steam: &Steam, id: u32) -> Account {
        steam.accounts.iter().find(|a| a.id == id).unwrap().clone()
    }

    #[test]
    fn sync_copies_everything_but_the_players_own_values() {
        let sandbox = Sandbox::new("sync");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let (main, other) = (account(&steam, 1001), account(&steam, 1002));
        assert!(!differences(&steam.load(&main), &steam.load(&other), true).is_empty());
        assert!(sync(&steam, &data, &main, &other, true).unwrap());

        let (a, b) = (steam.load(&main), steam.load(&other));
        assert_eq!(differences(&a, &b, true), vec![]);
        assert_eq!(b.settings["name"], "Second");
        assert_eq!(b.launch_options, a.launch_options);
        for name in [VIDEO, MACHINE, KEYS] {
            assert_eq!(fs::read(main.dir.join(name)).unwrap(), fs::read(other.dir.join(name)).unwrap());
        }
        let user = fs::read(other.dir.join(USER)).unwrap();
        assert_eq!(user, fs::read(other.dir.join(format!("{USER}_lastclouded"))).unwrap());
        // Steam's other settings for the account are untouched.
        assert!(fs::read_to_string(steam.local_config(1002)).unwrap().contains("\"Playtime\"\t\t\"42\""));

        assert!(!sync(&steam, &data, &main, &other, true).unwrap());
        assert_eq!(backups(&data).len(), 1);
    }

    #[test]
    fn restore_brings_back_the_old_settings() {
        let sandbox = Sandbox::new("restore");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let (main, other) = (account(&steam, 1001), account(&steam, 1002));
        let before = fs::read(other.dir.join(USER)).unwrap();
        sync(&steam, &data, &main, &other, true).unwrap();
        restore(&steam, &data, &backups(&data)[0]).unwrap();
        assert_eq!(fs::read(other.dir.join(USER)).unwrap(), before);
        assert!(!other.dir.join(VIDEO).exists());
        assert_eq!(steam.launch_options(1002), None);
        assert_eq!(backups(&data).len(), 2);
    }

    #[test]
    fn edits_change_one_line_and_its_cloud_copy() {
        let sandbox = Sandbox::new("edit");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let main = account(&steam, 1001);
        let before = fs::read_to_string(main.dir.join(USER)).unwrap();
        let edits = [("cl_crosshairdot", "1"), ("cl_crosshair_gap", "-2"), ("fps_max_ui", "144")];
        let edits = edits.map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        assert!(save_edits(&steam, &data, &main, &steam.load(&main), &edits, &BTreeMap::new()).unwrap());
        let after = fs::read_to_string(main.dir.join(USER)).unwrap();
        let changed: Vec<_> = before.lines().zip(after.lines()).filter(|(a, b)| a != b).map(|(_, b)| b.trim()).collect();
        assert_eq!(changed, ["\"cl_crosshair_gap\"\t\t\"-2\"", "\"cl_crosshairdot\"\t\t\"true\""]);
        assert_eq!(after, fs::read_to_string(main.dir.join(format!("{USER}_lastclouded"))).unwrap());
        assert!(fs::read_to_string(main.dir.join(MACHINE)).unwrap().contains("\"fps_max_ui$2\"\t\t\"144\""));

        let unknown = [("made_up".to_owned(), "1".to_owned())].into();
        assert!(save_edits(&steam, &data, &main, &steam.load(&main), &unknown, &BTreeMap::new()).is_err());
    }

    #[test]
    fn a_failed_write_puts_everything_back() {
        let sandbox = Sandbox::new("rollback");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let (main, other) = (account(&steam, 1001), account(&steam, 1002));
        let before = fs::read(other.dir.join(USER)).unwrap();
        // A folder where the last file's temporary copy goes makes that write fail.
        fs::create_dir(other.dir.join(format!("{KEYS}_lastclouded.configcenter-tmp"))).unwrap();
        let error = sync(&steam, &data, &main, &other, false).unwrap_err();
        assert!(error.contains("put back"), "{error}");
        assert_eq!(fs::read(other.dir.join(USER)).unwrap(), before);
        assert!(!other.dir.join(VIDEO).exists());
    }

    #[test]
    fn a_damaged_main_account_is_never_copied() {
        let sandbox = Sandbox::new("damaged");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let (main, other) = (account(&steam, 1001), account(&steam, 1002));
        fs::write(main.dir.join(USER), "").unwrap();
        assert!(sync(&steam, &data, &main, &other, true).is_err());
        assert!(!other.dir.join(VIDEO).exists());
    }

    #[test]
    fn preferences_survive_a_restart() {
        let sandbox = Sandbox::new("prefs");
        let prefs = Prefs { main: Some(7), skip: [8, 9].into(), launch_options: false, ready: true };
        prefs.save(&sandbox.data()).unwrap();
        assert_eq!(Prefs::load(&sandbox.data()), prefs);
    }

    #[test]
    fn binds_change_everywhere_and_come_back() {
        let sandbox = Sandbox::new("binds");
        let (steam, data) = (sandbox.steam(), sandbox.data());
        let account = steam.accounts.iter().find(|a| a.id == 1001).unwrap().clone();
        let script = steam.game_cfg.as_ref().unwrap().join("autoexec.cfg");
        let keys_file = account.dir.join(KEYS);
        let before = (fs::read_to_string(&script).unwrap(), fs::read_to_string(&keys_file).unwrap());
        let binds = [
            ("J".to_owned(), None),
            ("F11".to_owned(), None),
            ("Q".to_owned(), Some("say hi; drop".to_owned())),
            ("KP_END".to_owned(), Some("buy ak47".to_owned())),
        ];
        let save = |binds: &BTreeMap<String, Option<String>>| {
            save_edits(&steam, &data, &account, &steam.load(&account), &BTreeMap::new(), binds)
        };
        assert!(save(&binds.into()).unwrap());

        let config = steam.load(&account);
        let find = |key: &str| config.binds.iter().find(|b| b.key == key).map(|b| b.command.as_str());
        assert_eq!(find("j"), None);
        assert_eq!(find("F11"), None);
        assert_eq!(find("q"), Some("say hi; drop"));
        assert_eq!(find("KP_END"), Some("buy ak47"));
        assert!(!fs::read_to_string(&script).unwrap().contains("switchhands"));
        let text = fs::read_to_string(&keys_file).unwrap();
        assert!(text.contains("\"F11\"\t\t\"<unbound>\""));
        assert_eq!(text, fs::read_to_string(account.dir.join(format!("{KEYS}_lastclouded"))).unwrap());

        assert!(save(&[("Q".to_owned(), Some("say \"hi\"".to_owned()))].into()).is_err());

        restore(&steam, &data, &backups(&data)[0]).unwrap();
        assert_eq!(before, (fs::read_to_string(&script).unwrap(), fs::read_to_string(&keys_file).unwrap()));

        assert!(save_script(&steam, &data, &account, &script, "old", "new".into()).is_err());
        assert!(save_script(&steam, &data, &account, &script, &before.0, "new".into()).unwrap());
        assert!(save_script(&steam, &data, &account, &keys_file, &before.1, "new".into()).is_err());
        restore(&steam, &data, &backups(&data)[0]).unwrap();
        assert_eq!(before.0, fs::read_to_string(&script).unwrap());
    }
}
