# Contributing

Bug reports help as much as code: the issue forms ask for what is needed. For a difference from TI's Student
Software, say what it does and what this app does instead.

## Building

Rust 1.92 or newer, GTK 4.12 or newer with its development files, `glib-compile-resources`, and a checkout of
[nspire-driver](https://github.com/MattFor/nspire-driver) next to this repo (the crates reach it by relative path).

```sh
cargo build
cargo test --workspace
```

The tests run against `nspire-sim`, the simulator in nspire-driver, so they need no handheld.

- The GUI suite (`crates/nspire-desktop/tests/gui.rs`) starts a private Xvfb display, D-Bus session and scratch home,
  so it never touches the real screen, session bus or settings. It needs `Xvfb`, `dbus-daemon`, `xdotool` and
  ImageMagick's `import`. Narrow it with `NSPIRE_GUI_ONLY=capture,preview`. A full run splits the cases into groups,
  each with its own app and display, and runs up to four side by side; `NSPIRE_GUI_JOBS=1` runs one after the other.
- The Python tests and the editor's Python steps need the interpreter:
  `crates/nspire-python/micropython/build.sh` (needs `gcc`, `make`, `curl` and `patch`; it downloads one pinned,
  checksummed tarball). Set `NSPIRE_PYTHON_INTERPRETER` to the binary when something other than the tests runs it.
- The Calculator steps need `giac`. The `nspire-cas` tests that compare against Giac say `skipped` and pass without it.
- `scripts/ci-container ubuntu:24.04 [RUST]` runs the CI test job in a container with a GitHub runner's 4 cores and
  16 GB, on the last commit of this repo and nspire-driver. It needs Docker; `-h` lists its settings.
- The fidelity suites read data kept outside the repo (`NSPIRE_CAS_GOLDEN`, `NSPIRE_CAS_ORACLE`, `NSPIRE_DOC_CORPUS`)
  and report a skip without it. See the READMEs of `nspire-cas` and `nspire-desktop`.

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
shellcheck .github/bump-version scripts/ci-container packaging/licenses packaging/flatpak/*-repo
shfmt -d -i 4 -ci -bn .github/bump-version scripts/ci-container packaging/licenses packaging/flatpak/*-repo
npx prettier@3.9.6 --check .
cargo deny check
```

Commit messages: imperative, sentence case, no full stop, under 72 characters (`Keep the replace prompt on top`).
Put formatting-only changes in their own commit and user-visible changes under `## [Unreleased]` in `CHANGELOG.md`.

## Rules for the code

- No `unsafe`: every crate sets `unsafe_code = "forbid"` in `[workspace.lints.rust]`. The Python sandbox uses safe
  crates (`landlock`, `rlimit`, `rustix`).
- Giac (GPL-3) and MicroPython run as separate processes and are never linked: no bindings to them, no GPL code in
  the crates. `deny.toml` refuses copyleft licences.
- Wording and behaviour follow [docs/ui-reference.md](docs/ui-reference.md). A deliberate difference goes in the
  parity table of [crates/nspire-desktop/README.md](crates/nspire-desktop/README.md).
- TI's behaviour and short UI strings are copied; TI's artwork, fonts, documentation text and output captured from
  TI's software stay out of the repo.

## Hardware test

`crates/nspire-desktop/tests/hardware.rs` is skipped unless `NSPIRE_HW=1`. It uses a real handheld, so take care:

```sh
NSPIRE_HW=1 NSPIRE_HW_LOCK=<lock file> cargo test -p nspire-desktop --test hardware
```

- It only reads from the handheld: it lists the files, copies one document to a scratch folder on the computer and
  captures the screen. It also runs Check for OS Update against TI's live feed (two small requests).
- It takes the lock itself (`flock` on `NSPIRE_HW_LOCK`, default `$XDG_RUNTIME_DIR/nspire-hw.lock`). Only one program
  may hold the handheld, so close the others first: a second one gets Busy.
- It never installs an OS. Do not add tests that install one or probe size and length limits on hardware: a folder
  name of about 230 characters crashed and rebooted OS 6.4. Put such cases in the simulator.
- Back up the handheld first anyway (`nspire backup` from nspire-driver).

## Releasing

To rehearse a release, run `release.yml` by hand (Actions ▸ Release ▸ Run workflow): it builds every leg and
publishes nothing.
