# Nspire Desktop

[![CI](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Open-source desktop software for TI-Nspire calculators on Linux, modelled on TI-Nspire Student Software.

![A Calculator page with fractions, a solve, a definite integral, matrices and a limit in 2D, next to the Math Templates palette](docs/images/calculator.png)

## Features

- Content Explorer: browse, copy, rename and delete on the computer and on connected handhelds, with drag and drop.
- Screen capture from a handheld: copy to the clipboard, save as PNG or JPEG.
- OS installation with checks before anything is sent, and Check for OS Update on the feed TI's Connect app uses.
- Calculator pages with 2D math entry and templates, evaluated by Giac and shown in TI's forms.
- Graphs pages that draw and trace functions in TI's colours, with TI's Window and Zoom items.
- Geometry pages with points, segments, lines, rays, vectors, circles and triangles, and Data & Statistics pages
  with dot plots.
- Lists & Spreadsheet pages with TI's cell entry, named columns and formulas.
- Program Editor pages for TI-Basic programs, which the Calculator runs.
- Notes pages with formatting and math boxes; Python pages run in a sandboxed MicroPython and show `ti_draw` and
  `ti_plotlib` drawings.
- Lossless saving: what you did not edit is written back byte for byte. Other applications open read-only.
- A GTK 4 window in TI's classic layout that follows the system theme.

TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by TI, and uses none
of TI's artwork, fonts or prose.

### What does not work yet

- Graphs pages have no Analyze Graph, tables or other graph types than functions yet.
- Lists & Spreadsheet pages have no Sort, statistics, Quick Graph, table view or data capture yet.
- Geometry pages have no measurements, transformations or other shapes yet. Data & Statistics pages have no menu,
  so no box plots, histograms or other plot types.
- DataQuest, Question pages and Widgets cannot be edited.
- Most of the Catalog's wizards are not available yet.
- Utilities has no Libraries.
- Notes has no image resizing.

Every difference from TI's software and the open issues are in the [app's README](crates/nspire-desktop/README.md).

![The Content Explorer with a folder of documents on the computer and the Maths folder of a connected handheld](docs/images/content-explorer.png)

## Requirements

- Linux, GTK 4.12 or newer with its development files, and Rust 1.92 or newer.
- A checkout of [nspire-driver](https://github.com/MattFor/nspire-driver) next to this one, and its udev rule.
- Optional: `nspired` to share the handheld, `giac` for symbolic results. Full list: [docs/install.md](docs/install.md).

## Install

Nothing is released yet, so build from a checkout:

```sh
git clone https://github.com/MattFor/nspire-driver
git clone https://github.com/MattFor/nspire-desktop
cd nspire-desktop
cargo build --release --locked
crates/nspire-python/micropython/build.sh --install target/release   # for Python pages
```

## Usage

```sh
cargo run --release -p nspire-desktop
```

Plug in a handheld and it shows up under Connected Handhelds.

![A Python page drawing a damped sine wave with ti_plotlib](docs/images/python-plot.png)

## Building

```sh
cargo test --workspace
```

The tests run against nspire-driver's simulator. [CONTRIBUTING.md](CONTRIBUTING.md) has what the GUI suite needs,
the lint commands and the hardware test; [docs/install.md](docs/install.md) lists the crates.

## Contributing

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

<!-- TODO(user): ## Disclosure, in your own words, if you choose to add one. -->

## License

MIT, see [LICENSE](LICENSE). By [MattFor](https://github.com/MattFor).
