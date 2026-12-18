# Daychain

Daychain installs Roblox command-line tools from public GitHub releases.
Each project keeps its own versions in `daychain.toml` and executables in
`.daychain/bin`. Two projects can use different Rojo versions in the same shell.

## Get started

With a recent stable Rust toolchain, run this from the Daychain source directory.

```sh
cargo install --path . --locked
```

In your Roblox project, create a manifest and install your first tools.

```sh
daychain init
daychain add rojo-rbx/rojo
daychain add UpliftGames/wally@v0.3.2
daychain run rojo --version
daychain run wally install
```

Commit `daychain.toml` and add `.daychain/` to your project's `.gitignore`.
On another machine or in CI, run `daychain install` after checkout.

## Configuration

Each key is the local command name. Each value pins a GitHub release tag.

```toml
[tools]
rojo = "rojo-rbx/rojo@v7.8.0"
wally = "UpliftGames/wally@v0.3.2"
```

You can edit the file directly and run `daychain install`. See the
[larger example](examples/daychain.toml) for Lune, StyLua and Selene.
Daychain looks for the nearest manifest starting in the working directory
and walking up through parent directories. Tools run in your current directory.

| Command | Effect |
| --- | --- |
| `daychain init` | Create an empty manifest without overwriting an existing one |
| `daychain add owner/repo` | Install GitHub's latest stable release and save its tag |
| `daychain add owner/repo@tag --name alias` | Pin or replace a tool under a custom name |
| `daychain install [name]` | Restore one or all configured tools. Add `--force` to download again |
| `daychain update [name]` | Replace one or all pins with GitHub's latest stable tags |
| `daychain list` | Show pins and check local binaries offline |
| `daychain which rojo` | Print the installed path for editor settings |
| `daychain run rojo serve` | Forward arguments, terminal streams and the tool's exit code |
| `daychain remove rojo` | Delete the managed executable, local receipt and manifest entry |

Use `remove` to clean up a tool before deleting its entry manually.
Updates are saved one tool at a time. Review the manifest diff before committing.
For tags beginning with a digit, Daychain tries the exact tag first and then
a leading `v` if GitHub returns 404.

## Release support and trust

Daychain recognizes Windows, Linux and macOS release names, including x64
and ARM64 variants. It reads ZIP and tar.gz archives and standalone Windows
EXEs. An archive must contain a single usable executable named after the
repository, ignoring case and adding `.exe` on Windows. Only that executable
is copied. Tools requiring companion files need a different installer.

Daychain skips debug, symbols and light variants. When the platform is
ambiguous, it reports available filenames. An asset without an architecture
label is assumed compatible. Downloads are limited to 128 MiB and extracted
executables to 256 MiB.

Only use trusted projects and publishers. Daychain checks GitHub's SHA-256
digest when provided and records a local hash to detect missing or changed
binaries. A release tag can be moved by its publisher. Local receipts are
not publisher signatures. Review the manifest before installing or running tools.

For higher API rate limits, set `GITHUB_TOKEN` in the environment.
Daychain only attaches it to GitHub API requests. As with other shell commands,
tools you run inherit your environment.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```
