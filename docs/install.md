# Building and running

Nothing is released yet, so building from a checkout is the only way to run Nspire Desktop.

## Requirements

- Linux.
- GTK 4.12 or newer with its development files, and GLib's `glib-compile-resources` (in the GLib development tools),
  which `build.rs` runs to compile the icons.
- A checkout of [nspire-driver](https://github.com/MattFor/nspire-driver) next to this one, so that both folders
  share a parent: the crates reach it by relative path.
- To build: Rust 1.92 or newer.
- To use a handheld: permission to open its USB device, from nspire-driver's udev rule
  (`packaging/udev/70-ti-nspire.rules`). Without it the app shows the rule and the commands that apply it.
- Optional: `nspired` from nspire-driver, to share the handheld with the file manager and the `nspire` CLI.
- Optional: `giac` on `PATH` (or `$NSPIRE_GIAC`) for symbolic results in Calculator and Notes. Without it only
  numeric entries work. Giac is GPL-3: it runs as a separate process and is never linked.
- Optional: `nspire-micropython`, this repo's MicroPython build, for Python pages. It needs `gcc`, `make`, `curl` and
  `patch` to build.

## Build and run

```sh
cargo build --release --locked
crates/nspire-python/micropython/build.sh --install target/release
cargo run --release -p nspire-desktop
```

`nspire-micropython` is not part of `cargo build`. The script downloads one pinned MicroPython release, checks its
SHA-256, patches it and builds it into `crates/nspire-python/micropython/out/`; `--install` also copies it next to
the app, where the app looks for it after `$NSPIRE_PYTHON_INTERPRETER`.
[crates/nspire-python/README.md](../crates/nspire-python/README.md) has the details.

`cargo build` in the workspace also builds `nspire-lua-host`, which runs the scripts of Lua pages and widgets.
`cargo run -p nspire-desktop` alone does not build it. The app looks for it in `$NSPIRE_LUA_HOST`, then next to
itself, then in `../libexec/nspire-desktop/`. Without it a Lua page says that it is not installed, and without
`nspire-micropython` a Python page says how to build it.

To install, copy the three programs into one folder on `PATH`:

```sh
install -Dm755 -t ~/.local/bin target/release/nspire-desktop target/release/nspire-lua-host target/release/nspire-micropython
```

Build the interpreter and the app from the same commit: the runner and the interpreter must match. Delete an
older `crates/nspire-python/micropython/build/` folder before you build a new interpreter.

The [app's README](../crates/nspire-desktop/README.md) covers how handhelds are found, installing the launcher and
icon, where settings are kept, and the table of what matches TI-Nspire CX CAS Student Software, what differs on
purpose and which menu items are left out.

## Tests

```sh
cargo test --workspace
```

The tests need no handheld: they run against `nspire-sim`, the simulator in nspire-driver. What the GUI suite, the
Python tests and the Calculator steps need is in [CONTRIBUTING.md](../CONTRIBUTING.md). CI checks out nspire-driver
next to this repo, as the path dependencies expect.

## Crates

| Crate                                      | What it is                                                                |
|--------------------------------------------|---------------------------------------------------------------------------|
| [nspire-desktop](../crates/nspire-desktop) | the GTK 4 app                                                             |
| [nspire-doc](../crates/nspire-doc)         | `.tns` document model: lossless load and save, typed views, undo and redo |
| [nspire-math](../crates/nspire-math)       | expression tree, codecs, display formatter, units, evaluator, 2D layout   |
| [nspire-plot](../crates/nspire-plot)       | graph windows, axis ticks as TI places them, function sampling            |
| [nspire-cas](../crates/nspire-cas)         | CAS layer: Giac in a separate process, TI's own finance and statistics    |
| [nspire-python](../crates/nspire-python)   | sandboxed MicroPython runner with TI's `ti_*` modules                     |
| [nspire-lua](../crates/nspire-lua)         | sandboxed Lua 5.1 runner (`nspire-lua-host`) with part of TI's Lua API    |
| [nspire-basic](../crates/nspire-basic)     | TI-Basic parser, Check Syntax and interpreter                             |
| [nspire-geo](../crates/nspire-geo)         | geometry objects that follow their parents                                |

TI's interface as observed and the editor's design are in [ui-reference.md](ui-reference.md) and
[editor-design.md](editor-design.md).
