# plx-shot

`plx shot` saves a picture of a plx pane as a PNG: its cells, and its
program's HOTTY surfaces over them. It is a plx plugin. It reads nothing off
the screen, and needs no terminal and no other program: it draws the pane
itself.

    plx shot [<pane>] [-o file.png] [--scale S]

- `<pane>` is a pane's id or name, the one it runs in when left out.
- `-o` is the file to write, `<pane id>.png` by default. `plx shot` prints
  its name.
- `--scale` is how large, 0.5 to 4, 1 by default. A cell is 9 × 19 pixels
  at 1.

Run in a pane, it shoots what that pane can `plx read`: itself, its
sidecars and its child pods. plx refuses the rest. Run outside every pane,
it shoots any pane on this machine, by name or id.

A picture is not pixel for pixel what your terminal shows: the colours are
Ghostty's default palette, and the font is AdwaitaMono Nerd Font, which
plx-shot carries with Noto Color Emoji. Characters in neither, such as
Chinese, Japanese and Korean, are drawn in a system font when there is one.

## Install

Shot is an external plugin. It needs a plx host that supports plugin
protocol 0.6 and permission to read panes. Check for 0.6 support
before installing. Earlier development hosts that advertise 6.0
refuse this build. The official plugin catalogue does not offer
Shot yet.

To build from source you need access to the standalone
[plx Rust SDK](https://github.com/neuroplastio/plx-rust) commit in
`Cargo.toml`. Until that repository is public, see
[Develop](#develop) for the local checkout option.

plx-shot is built from source. It needs Linux (it compiles for macOS, and has
not been run there), [mise](https://mise.jdx.dev), git with a name and an
email set, and a C compiler.

1. In a checkout of this repository, build it. `scripts/deps.sh` fetches
   [hotty-blitz](https://github.com/neuroplastio/hotty-blitz), which draws the
   surfaces, and the patched libraries it builds on, into `deps/`. It is
   needed once, and again when the version it names changes.

       mise trust
       mise exec -- sh scripts/deps.sh

   Then build it. Cargo takes the SDK from
   [plx-rust](https://github.com/neuroplastio/plx-rust), at the commit
   `Cargo.toml` names.

       mise exec -- cargo build --release --locked

2. Put the binary in a directory on the `PATH` plx runs with. `plx plugins`
   then lists it as `shot`.

       mkdir -p ~/.local/bin
       install -m 755 target/release/plx-shot ~/.local/bin/plx-shot

3. Let it read panes, and have plx start it. The restart keeps your panes and
   what runs in them.

       plx plugin allow shot panes.read
       plx daemon restart

4. Check it, in a pane. This writes a picture of the pane, and prints its
   name:

       plx shot -o /tmp/shot.png

plx keeps a `plx-shot` running beside each plxd, so that a picture takes a
fraction of a second. To update plx-shot, do steps 1 and 2 again, and
`plx daemon restart`. To remove it, `plx plugin deny shot`, delete the binary
and restart.

## Without plx

    plx-shot render <frame> <cols> <rows> <out.png> [scale]

draws a file of terminal output, such as `plx pane shot --frame` writes.
`plx-shot --help` and `--version` need no plx either. Taking a picture of a
pane does: plx runs the command and the controller it asks.

## Develop

    mise exec -- cargo test --release
    mise exec -- cargo clippy --release --all-targets -- -D warnings

`Cargo.toml` names plx-rust by its public address. Until that is there, git
takes the commit from a checkout that has it, for one run and with no file
changed:

    export GIT_CONFIG_COUNT=1 CARGO_NET_GIT_FETCH_WITH_CLI=true
    export GIT_CONFIG_KEY_0=url.file:///path/to/plx-rust.insteadOf
    export GIT_CONFIG_VALUE_0=https://github.com/neuroplastio/plx-rust
    mise exec -- cargo fetch --locked

`scripts/release/` makes Shot's package for plx's plugin repository:

- `build.sh` makes an archive for each platform, on Linux, with jq and rustup.
- `check.sh` checks an archive's contents, machine and glibc. `build.sh` runs
  it on each.
- `smoke.sh` runs an archive's plx-shot on the machine it is for.
- `publish.sh --dir` signs them and writes them to a directory, with
  `plx.plugin.json`, which says what Shot is and needs. There are no other
  releases yet.

| Platform | Needs | Has run |
| --- | --- | --- |
| linux/amd64 | glibc 2.31 | yes |
| linux/arm64 | glibc 2.31 | no, only built |
| darwin/arm64 | macOS 11 | no, only built |

CI (`.github/workflows/ci.yml`) is to run each on its own platform.

## Licence

Apache-2.0 ([LICENSE](LICENSE)). The fonts it carries are OFL-1.1, and its
libraries keep their own licences, which a packaged build has in
`licenses/`.
