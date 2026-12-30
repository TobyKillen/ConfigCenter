# ConfigCenter

A small Windows app to view, edit and sync Counter-Strike 2 configs across your Steam accounts. One `.exe` of about 4 MB, with nothing to install.

**[Download ConfigCenter.zip](https://github.com/TobyKillen/ConfigCenter/releases/latest/download/ConfigCenter.zip)** or see [all versions](https://github.com/TobyKillen/ConfigCenter/releases).

![Overview page with the crosshair editor](docs/overview.png)

## What it does

- **Syncs accounts.** Pick a main account, press Sync, and your other accounts get the same video settings, crosshair, sensitivity, binds and launch options.
- **Edits your crosshair** with a live preview at real size and enlarged. It can also copy it as console commands.
- **Shows your settings in plain words**, next to the game's defaults, and lets you change them. "Useful" lists settings worth knowing about.
- **Edits your binds.** Unbind a key, change its command or add a new one. "Custom" shows only your own commands. Binds set in `autoexec.cfg`, or in a cfg file it runs, are changed there too, so they don't come back.
- **Edits your own cfg files** as text, including `autoexec.cfg` and practice configs. It also shows your launch options and CS2's other config files.

It works offline and never touches the running game.

| Binds | Sync accounts | Settings |
|---|---|---|
| [![Binds page](docs/binds.png)](docs/binds.png) | [![Sync accounts page](docs/sync.png)](docs/sync.png) | [![Settings page](docs/settings.png)](docs/settings.png) |

## Change your config

1. Close CS2, because it overwrites its settings when it closes.
2. Change your crosshair, settings, binds or cfg files. Nothing is written yet.
3. Press **Save**. On your main account, **Save and sync** also copies the result to your other accounts once you've synced for the first time.

## Sync your accounts

1. Close CS2. To copy launch options too, exit Steam as well.
2. Open **Sync accounts** and choose your main account.
3. Untick any account you want left alone, and check what will change.
4. Press **Sync**. After the first time, the Sync button on the left does it in one click.

An account appears once CS2 has been started on it. Each account keeps its own player name. `autoexec.cfg` isn't copied because every account already shares it.

## Backups

Every save, sync and restore first backs up what it replaces. Restore from **Sync accounts > Backups**. The files are in `%APPDATA%\ConfigCenter\backups`. If a write fails partway, that account's files are put back.

## Run it

Unzip the download and run `ConfigCenter.exe`. It finds Steam by itself. To open another Steam folder, pass it as an argument:

```
ConfigCenter.exe "D:\Steam"
```

Windows may warn you because the app isn't code-signed.

## Known limits

- When adding a bind, pick numpad keys from the list. Pressing one is read as the normal number key.
- Commands in a bind can't contain quotation marks.
- Steam Cloud could bring back an account's old settings the next time it starts CS2. ConfigCenter updates the copy CS2 compares against to prevent this. If it still happens, sync again.
- CS2 saves its settings when it closes, so changes from the current session appear after you quit the game and press Refresh.
- Circle, square and quadrant crosshairs are drawn approximately, because their exact shapes aren't documented.
- Crosshairs saved before the September 2026 update are estimates, because the old sizes depended on the resolution.
- Defaults come from CS2 build 1.42.0.2 (16 December 2026) and can change with game updates.

## Where the files are

| What | Where |
|---|---|
| Video, crosshair, settings, binds | `Steam\userdata\<account id>\730\local\cfg` |
| `autoexec.cfg` and other scripts | `<Steam library>\steamapps\common\Counter-Strike Global Offensive\game\csgo\cfg` |
| Launch options | `Steam\userdata\<account id>\config\localconfig.vdf` |

## Build

Install [Rust](https://rustup.rs), then:

```
cargo test
cargo build --release
```

To try it without CS2, run `cargo run -- tests/fixtures/steam`.

GitHub Actions tests and builds every change. To publish a new version, raise `version` in `Cargo.toml`, push to `main`, then press **Run workflow** on the Build page under Actions.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), the [Code of Conduct](CODE_OF_CONDUCT.md) and the [security policy](SECURITY.md).

## Licence

MIT. See [THIRD_PARTY.md](THIRD_PARTY.md) for work this builds on. Not affiliated with Valve.
