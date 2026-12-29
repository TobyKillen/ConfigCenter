//! Finds Steam, its accounts and every CS2 config file. Nothing here writes to disk; see `store`.

use crate::vdf;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

const STEAM64_BASE: u64 = 76_561_197_960_265_728;
const MAX_FILE: u64 = 4 << 20;
/// The files CS2 keeps for each account.
pub const VIDEO: &str = "cs2_video.txt";
pub const MACHINE: &str = "cs2_machine_convars.vcfg";
pub const USER: &str = "cs2_user_convars_0_slot0.vcfg";
pub const KEYS: &str = "cs2_user_keys_0_slot0.vcfg";
pub const LAUNCH_PATH: [&str; 6] = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps", "730"];
const GAME_CFG: &str = "steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg";

#[derive(Debug, Clone)]
pub struct Account {
    pub id: u32,
    pub name: String,
    pub modified: SystemTime,
    pub dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Steam {
    pub root: PathBuf,
    pub game_cfg: Option<PathBuf>,
    pub accounts: Vec<Account>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    Account,
    Player,
    Valve,
}

#[derive(Debug, Clone)]
pub struct ConfigFile {
    pub path: PathBuf,
    /// Path relative to the folder it was found in, for display.
    pub label: String,
    pub size: u64,
    pub origin: Origin,
}

/// Everything read for one account. Setting names have no `$n` suffix.
#[derive(Debug, Default, Clone)]
pub struct Config {
    pub settings: BTreeMap<String, String>,
    /// The file each setting was read from.
    pub homes: BTreeMap<String, &'static str>,
    pub binds: Vec<Bind>,
    pub autoexec: BTreeMap<String, String>,
    pub launch_options: Option<String>,
    pub files: Vec<ConfigFile>,
    pub problems: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub key: String,
    pub command: String,
    pub autoexec: bool,
}

pub fn default_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::*};
        [
            (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        ]
        .into_iter()
        .filter_map(|(hive, key, value)| {
            let key = RegKey::predef(hive).open_subkey(key).ok()?;
            key.get_value::<String, _>(value).ok()
        })
        // The registry uses forward slashes; collecting components makes it a normal path.
        .map(|path| PathBuf::from(path).components().collect::<PathBuf>())
        .chain([PathBuf::from(r"C:\Program Files (x86)\Steam")])
        .find(|path| path.is_dir())
    }
    #[cfg(not(windows))]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        [".local/share/Steam", ".steam/steam", "Library/Application Support/Steam"]
            .iter()
            .map(|path| home.join(path))
            .find(|path| path.is_dir())
    }
}

pub fn read_text(path: &Path) -> io::Result<String> {
    if fs::metadata(path)?.len() > MAX_FILE {
        return Err(io::Error::other("the file is larger than 4 MB"));
    }
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}

fn read_vdf(path: &Path) -> Option<vdf::Value> {
    read_text(path).ok().map(|text| vdf::parse(&text))
}

impl Steam {
    pub fn open(root: &Path) -> Steam {
        let names: BTreeMap<u32, String> = read_vdf(&root.join("config/loginusers.vdf"))
            .and_then(|v| v.get("users").cloned())
            .map(|users| {
                users
                    .entries()
                    .iter()
                    .filter_map(|(id, user)| {
                        let id = id.parse::<u64>().ok()?.checked_sub(STEAM64_BASE)?;
                        let name = user.get("PersonaName")?.text()?;
                        Some((u32::try_from(id).ok()?, name.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut accounts: Vec<Account> = fs::read_dir(root.join("userdata"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().to_str()?.parse::<u32>().ok().filter(|id| *id != 0)?;
                let dir = entry.path().join("730").join("local").join("cfg");
                let modified = fs::read_dir(&dir)
                    .ok()?
                    .flatten()
                    .filter(|f| is_config(&f.path()))
                    .filter_map(|f| f.metadata().ok()?.modified().ok())
                    .max()?;
                let name = names.get(&id).cloned().unwrap_or_else(|| format!("Account {id}"));
                Some(Account { id, name, modified, dir })
            })
            .collect();
        accounts.sort_by_key(|account| std::cmp::Reverse(account.modified));

        Steam { root: root.to_path_buf(), game_cfg: game_cfg(root), accounts }
    }

    pub fn load(&self, account: &Account) -> Config {
        let mut config = Config::default();
        let mut read = |name: &str| match read_text(&account.dir.join(name)) {
            Ok(text) => vdf::parse(&text),
            Err(error) => {
                config.problems.push(format!("{name}: {error}"));
                vdf::Value::Block(Vec::new())
            }
        };
        let video = read(VIDEO);
        let machine = read(MACHINE);
        let user = read(USER);
        let keys = read(KEYS);

        if let Some(video) = video.get("video.cfg") {
            for (name, value) in video.pairs() {
                config.homes.insert(name.to_ascii_lowercase(), VIDEO);
                config.settings.insert(name.to_ascii_lowercase(), value.to_owned());
            }
        }
        for (file, source) in [(MACHINE, &machine), (USER, &user)] {
            for (name, value) in source.path(&["config", "convars"]).into_iter().flat_map(|c| c.pairs()) {
                config.homes.insert(convar_name(name), file);
                config.settings.insert(convar_name(name), tidy(value));
            }
        }
        if let Some(bindings) = keys.path(&["config", "bindings"]) {
            config.binds = bindings
                .pairs()
                .filter(|(_, command)| !command.is_empty() && *command != "<unbound>")
                .map(|(key, command)| Bind {
                    key: key.to_owned(),
                    command: command.to_owned(),
                    autoexec: false,
                })
                .collect();
        }

        if let Some(dir) = &self.game_cfg {
            if let Ok(text) = read_text(&dir.join("autoexec.cfg")) {
                let (settings, binds) = parse_cfg(&text);
                config.autoexec = settings;
                config.binds.extend(binds);
            }
            collect(dir, dir, Origin::Player, 0, &mut config.files);
        }
        collect(&account.dir, &account.dir, Origin::Account, 0, &mut config.files);
        config.files.sort_by(|a, b| (a.origin, &a.label).cmp(&(b.origin, &b.label)));

        config.launch_options = self.launch_options(account.id);
        config
    }

    pub fn local_config(&self, id: u32) -> PathBuf {
        self.root.join("userdata").join(id.to_string()).join("config").join("localconfig.vdf")
    }

    pub fn launch_options(&self, id: u32) -> Option<String> {
        // This file holds all of the account's Steam settings, so it can be large.
        let text = String::from_utf8_lossy(&fs::read(self.local_config(id)).ok()?).into_owned();
        let parsed = vdf::parse(&text);
        let options = parsed.path(&LAUNCH_PATH)?.get("LaunchOptions")?.text()?;
        (!options.trim().is_empty()).then(|| options.to_owned())
    }
}

/// CS2's cfg folder, looked for in every Steam library.
fn game_cfg(root: &Path) -> Option<PathBuf> {
    let libraries = read_vdf(&root.join("steamapps/libraryfolders.vdf"));
    let mut roots = vec![root.to_path_buf()];
    if let Some(folders) = libraries.as_ref().and_then(|v| v.get("libraryfolders")) {
        roots.extend(folders.entries().iter().filter_map(|(_, folder)| {
            // Older files list the path directly instead of in a block.
            Some(PathBuf::from(folder.get("path").unwrap_or(folder).text()?))
        }));
    }
    roots
        .into_iter()
        .map(|root| root.join(GAME_CFG).components().collect::<PathBuf>())
        .find(|dir| dir.is_dir())
}

fn is_config(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ["cfg", "vcfg", "txt"].iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Files that ship with the game rather than being made by the player.
fn is_valve(label: &str) -> bool {
    let label = label.to_ascii_lowercase().replace('\\', "/");
    let name = label.rsplit('/').next().unwrap_or_default();
    (name.starts_with("gamemode_") && !name.ends_with("_server.cfg"))
        || name.contains("_default")
        || matches!(name, "server.cfg" | "perftest.cfg" | "boot.vcfg")
        || label.starts_with("devonly/")
}

fn collect(base: &Path, dir: &Path, origin: Origin, depth: usize, out: &mut Vec<ConfigFile>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
        if kind.is_dir() && depth < 4 {
            collect(base, &path, origin, depth + 1, out);
        } else if kind.is_file() && is_config(&path) {
            let label = path.strip_prefix(base).unwrap_or(&path).display().to_string();
            let valve = origin == Origin::Player && is_valve(&label);
            out.push(ConfigFile {
                size: entry.metadata().map(|m| m.len()).unwrap_or_default(),
                origin: if valve { Origin::Valve } else { origin },
                path,
                label,
            });
        }
    }
}

/// CS2 saves some names with a revision suffix, such as `fps_max_ui$2`.
pub fn convar_name(name: &str) -> String {
    name.split('$').next().unwrap_or(name).to_ascii_lowercase()
}

/// CS2 saves switches as true/false but the console uses 1/0.
fn tidy(value: &str) -> String {
    match value {
        "true" => "1".into(),
        "false" => "0".into(),
        other => other.into(),
    }
}

/// Splits console text into commands, honouring quotes, `;` and `//` comments.
fn commands(text: &str) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let (mut words, mut word, mut quoted, mut open) = (Vec::new(), String::new(), false, false);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => (quoted, open) = (!quoted, true),
                _ if quoted => word.push(c),
                '/' if chars.peek() == Some(&'/') => break,
                c if c == ';' || c.is_whitespace() => {
                    if open {
                        words.push(std::mem::take(&mut word));
                        open = false;
                    }
                    if c == ';' {
                        all.push(std::mem::take(&mut words));
                    }
                }
                c => {
                    word.push(c);
                    open = true;
                }
            }
        }
        if open {
            words.push(word);
        }
        all.push(words);
    }
    all.retain(|words| !words.is_empty());
    all
}

/// Reads `name value` lines and binds from a .cfg file. The last value wins, as in the game.
fn parse_cfg(text: &str) -> (BTreeMap<String, String>, Vec<Bind>) {
    let mut settings = BTreeMap::new();
    let mut binds: Vec<Bind> = Vec::new();
    for words in commands(text) {
        let name = words[0].to_ascii_lowercase();
        match (name.as_str(), &words[1..]) {
            ("unbindall", _) => binds.clear(),
            ("bind", [key, command @ ..]) if !command.is_empty() => {
                binds.retain(|bind| !bind.key.eq_ignore_ascii_case(key));
                let command = command.join(" ");
                binds.push(Bind { key: key.clone(), command, autoexec: true });
            }
            ("bind" | "unbind" | "alias" | "echo" | "exec" | "say", _) => {}
            (_, [value]) => {
                settings.insert(convar_name(&name), tidy(value));
            }
            _ => {}
        }
    }
    (settings, binds)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steam")
    }

    fn sample() -> Steam {
        Steam::open(&sample_root())
    }

    #[test]
    fn finds_accounts_and_reads_everything() {
        let steam = sample();
        assert_eq!(steam.accounts.len(), 2);
        let account = steam.accounts.iter().find(|a| a.id == 1001).unwrap();
        assert_eq!(account.name, "Demo Player");
        let config = steam.load(account);
        assert!(config.problems.is_empty(), "{:?}", config.problems);
        assert_eq!(config.settings["sensitivity"], "1.1");
        assert_eq!(config.settings["cl_crosshairdot"], "0");
        assert_eq!(config.settings["fps_max_ui"], "200");
        assert_eq!(config.settings["setting.defaultres"], "1280");
        assert_eq!(config.launch_options.as_deref(), Some("-novid +exec \"autoexec.cfg\""));
        assert_eq!(config.autoexec["fps_max"], "400");
        assert!(config.binds.iter().any(|b| b.key == "SPACE" && b.command == "+jump"));
        assert!(config.binds.iter().all(|b| b.command != "<unbound>"));
        let origin = |name: &str| config.files.iter().find(|f| f.label == name).unwrap().origin;
        assert_eq!(origin("autoexec.cfg"), Origin::Player);
        assert_eq!(origin("gamemode_competitive.cfg"), Origin::Valve);
        assert_eq!(origin("cs2_video.txt"), Origin::Account);
    }

    #[test]
    fn missing_files_are_reported_not_fatal() {
        let steam = sample();
        let account = steam.accounts.iter().find(|a| a.id == 1002).unwrap();
        assert_eq!(account.name, "Account 1002");
        let config = steam.load(account);
        assert_eq!(config.problems.len(), 3);
        assert_eq!(config.settings["cl_crosshairsize"], "2.5");
        assert!(Steam::open(Path::new("/no/such/folder")).accounts.is_empty());
    }

    #[test]
    fn reads_console_syntax() {
        let (settings, binds) = parse_cfg(
            "sensitivity 1; volume \"0.5\" // loud\nsensitivity 2\nbind x \"say a; b // c\"\nbind X drop\necho hi",
        );
        assert_eq!(settings["sensitivity"], "2");
        assert_eq!(settings["volume"], "0.5");
        assert_eq!(settings.len(), 2);
        assert_eq!(binds.len(), 1);
        assert_eq!(binds[0].command, "drop");
        assert_eq!(commands("bind x \"a; b // c\"")[0][2], "a; b // c");
    }
}
