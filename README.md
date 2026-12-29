# ConfigCenter

A small Windows app that shows the Counter-Strike 2 configs on your PC. One `.exe` of about 4 MB, with nothing to install.

![Overview](docs/overview.png)

## What it shows

- **Every Steam account** on the PC that has CS2 settings.
- **Your crosshair**, at real size and enlarged, with a button to copy it as console commands.
- **Your settings in plain words**, next to the game's defaults. "Useful" lists settings worth knowing about, even ones you have never changed.
- **Your binds**, including those set by `autoexec.cfg`.
- **Your launch options.**
- **Every config file**, including `autoexec.cfg` and practice configs, with a built-in reader.

It is read-only. It never changes your files, touches the running game or uses the internet.

## Use it

Run `ConfigCenter.exe`. It finds Steam by itself. To open another Steam folder, pass it as an argument:

```
ConfigCenter.exe "D:\Steam"
```

Windows may warn you because the app isn't code-signed.

## Known limits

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

## Licence

MIT. See [THIRD_PARTY.md](THIRD_PARTY.md) for work this builds on. Not affiliated with Valve.
