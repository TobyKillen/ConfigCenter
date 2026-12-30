# Contributing

Bug reports, ideas, documentation fixes and code are all welcome. Search the
existing issues first, and open one before starting a large change.

## Set up

ConfigCenter is a Windows app written in Rust. Install [Rust](https://rustup.rs),
then try it without Counter-Strike 2 by using the test files:

```sh
git clone https://github.com/TobyKillen/ConfigCenter.git
cd ConfigCenter
cargo run -- tests/fixtures/steam
```

## Check your change

```sh
cargo test
cargo build --release
```

## Pull requests

1. Branch from `main`.
2. Keep each change small, and explain what it does and how you tested it.
3. Update the README when behaviour changes.
4. Add a test for any change to how config files are read or written.
5. Remove Steam account IDs and names from logs, screenshots and test files.

By contributing, you agree that your work is released under the
[MIT Licence](LICENSE) and that you will follow the
[Code of Conduct](CODE_OF_CONDUCT.md). Report security problems privately, as
described in the [security policy](SECURITY.md).
