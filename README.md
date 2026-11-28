# Nspire Desktop

[![CI](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<!-- TODO(user): version badge once there is a release. -->

Open-source desktop software for TI-Nspire calculators on Linux, modelled on TI-Nspire Student Software.

## Features

- A GTK 4 window in TI's classic layout: menu bar, toolbar, Documents Toolbox and status bar. It follows the
  system theme and icon theme; there is no libadwaita.
- Content Explorer with a Computer pane and a Connected Handhelds pane: browse, copy, paste, rename, delete, new
  folder, and drag and drop between the panes and from the file manager, with TI's progress and replace prompts.
  Handhelds appear and disappear as they are plugged in.
- Handhelds come from `nspired`, nspire-driver's daemon, or straight over USB when it is not running.
- Screen capture: a capture window with thumbnails, copy to the clipboard, save as PNG or JPEG.
- OS installation, with checks before anything is sent, and Check for OS Update on the feed TI's Connect app uses.
- Handheld information: every field the driver reports.
- A document editor for Calculator, Notes and Python pages: documents with problems and pages, the Page Sorter with
  cut, copy and paste of pages, two-application page layouts, handheld and computer page sizes, undo and redo, and
  Document Settings. Math is typed in 2D with templates (fractions, roots, matrices, integrals and the rest).
  Calculator entries and Notes math boxes are evaluated by Giac behind a layer that gives TI's forms; Python runs
  in a sandboxed MicroPython at TI's language level and shows `ti_draw` and `ti_plotlib` drawings. Saving is
  lossless: what you did not edit is written back from its original bytes.
- Other applications (Graphs, Geometry, Lists & Spreadsheet, Data & Statistics and the rest) open read-only and are
  kept byte for byte.

TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by TI, and uses none
of TI's artwork, fonts or prose.

### What does not work

- Graphs, Geometry, Lists & Spreadsheet, Data & Statistics, the Program Editor, Question, Widgets and DataQuest
  cannot be edited.
- Page layouts stop at two applications: TI's three- and four-pane layouts and Custom Split are not built.
- The Calculator has no Catalog, Finance Solver or insert menus yet, and the Python editor has no snippet menus.
- Math box results are shown but not stored. Notes has no chem box, text colours, fonts or image resizing.
- Of the Notes formats, only bold is confirmed on a handheld; the others are untested there.
- A transfer cancelled during a large file finishes that file first.
- Left out on purpose: Press-to-Test and Test Mode, TI account and telemetry items, and the language and handheld
  type settings. Menu items for features that do not exist are not shown.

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
  `patch` to build, see [Building](#building).

## Usage

### Running

```sh
cargo run -p nspire-desktop
```

Settings are kept in `$XDG_CONFIG_HOME/nspire-desktop/settings.ini`. The
[app's README](crates/nspire-desktop/README.md) covers how handhelds are found, installing the launcher and icon,
and the table of what matches TI-Nspire CX CAS Student Software 6.3, what differs on purpose and which menu items
are left out. TI's interface as observed and the editor's design are in [docs/](docs):
[ui-reference.md](docs/ui-reference.md) and [editor-design.md](docs/editor-design.md).

### Crates

| Crate                                   | What it is                                                                |
| --------------------------------------- | ------------------------------------------------------------------------- |
| [nspire-desktop](crates/nspire-desktop) | the GTK 4 app                                                             |
| [nspire-doc](crates/nspire-doc)         | `.tns` document model: lossless load and save, typed views, undo and redo |
| [nspire-math](crates/nspire-math)       | expression tree, codecs, display formatter, units, evaluator, 2D layout   |
| [nspire-cas](crates/nspire-cas)         | CAS layer: Giac in a separate process, TI's own finance and statistics    |
| [nspire-python](crates/nspire-python)   | sandboxed MicroPython runner with TI's `ti_*` modules                     |

## Building

Nothing is released yet, so building from a checkout is the only way to run it.

```sh
cargo build --release --locked
cargo test --workspace
```

The tests need no handheld: they run against `nspire-sim`, the simulator in nspire-driver. The GUI suite starts a
private Xvfb display, D-Bus session and scratch home, so it never touches your screen or settings; it needs `Xvfb`,
`dbus-daemon`, `xdotool` and ImageMagick's `import`. The Python tests need the interpreter built first, and the
Calculator steps of the GUI suite need `giac`. The hardware test is skipped unless `NSPIRE_HW=1`, see
[CONTRIBUTING.md](CONTRIBUTING.md). CI checks out nspire-driver next to this repo, as the path dependencies expect.

<!-- TODO(user): while nspire-driver is private, CI needs a secret NSPIRE_DRIVER_TOKEN with read access to it. -->

### The Python interpreter

`nspire-micropython` is not part of `cargo build`:

```sh
crates/nspire-python/micropython/build.sh
```

It downloads one pinned MicroPython release, checks its SHA-256, patches it and builds it into
`crates/nspire-python/micropython/out/`. The app looks for it in `$NSPIRE_PYTHON_INTERPRETER`, then next to its own
executable, so with `cargo run` set the variable to `crates/nspire-python/micropython/out/nspire-micropython`.
[crates/nspire-python/README.md](crates/nspire-python/README.md) has the details.

## Contributing

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

<!-- TODO(user): ## Disclosure, in your own words, if you choose to add one. -->

## License

MIT, see [LICENSE](LICENSE). By [MattFor](https://github.com/MattFor).
