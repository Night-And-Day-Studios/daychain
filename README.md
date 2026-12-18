# Daychain

Daychain is an [Roblox](www.roblox.com) ˡⁱᵍʰᵗʷᵉⁱᵍʰᵗ toolchain manager.

## Get started

Make sure you have a stable rust install.

```sh
cargo install daychain
```

In your Roblox project, create a manifest and install your first tools.

```sh
daychain init
daychain add rojo-rbx/rojo
daychain add UpliftGames/wally@v0.3.2
rojo --version
wally install
```

Already using Daychain 0.1? Run `daychain install` once in each existing project
after upgrading. Daychain creates launchers alongside `daychain` in Cargo's
bin directory. Keep that directory first on your PATH if another manager
provides the same commands.

Each launcher uses the nearest project's pin and passes arguments directly
to the installed tool. If that project has no matching pin, the launcher
looks for another executable on PATH. Removing a pin leaves the shared
launcher available for other projects. You can still use `daychain run rojo`
to select Daychain explicitly.

## Configuration

```toml
[tools]
rojo = "rojo-rbx/rojo@v7.8.0"
wally = "UpliftGames/wally@v0.3.2"
```

You can edit the file directly and run `daychain install`. See the
[larger example](examples/daychain.toml) for Lune, StyLua and Selene.
Daychain looks for the nearest manifest starting in the working directory
and walking up through parent directories. Tools run in your current directory.

| Commands | Effect |
| --- | --- |
| `daychain init` | Create an empty manifest without overwriting an existing one |
| `daychain add owner/repo` | Install GitHub's latest stable release and save its tag |
| `daychain add owner/repo@tag --name alias` | Pin or replace a tool under a custom name |
| `daychain install [name]` | Restore one or all configured tools. Add `--force` to download again |
| `daychain update [name]` | Replace one or all pins with GitHub's latest stable tags |
| `daychain list` | Show pins and check local binaries offline |
| `daychain which rojo` | Print the installed path for editor settings |
| `daychain remove rojo` | Delete the managed executable, local receipt and manifest entry |

Use `remove` to clean up a tool before deleting its entry manually.
Updates are saved one tool at a time. Review the manifest diff before committing.
For tags beginning with a digit, Daychain tries the exact tag first and then
a leading `v` if GitHub returns 404.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```
