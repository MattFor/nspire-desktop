# Nspire Desktop

[![CI](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MattFor/nspire-desktop)](https://github.com/MattFor/nspire-desktop/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Open-source desktop software for TI-Nspire calculators on Linux, modelled on TI-Nspire Student Software.

![A Calculator page with fractions, a solve, a definite integral, matrices and a limit in 2D, next to the Math Templates palette](docs/images/calculator.png)

## Features

- Content Explorer for the computer and connected handhelds, screen capture, and OS installation with checks
  before anything is sent.
- Calculator, Notes, Graphs, Geometry, Lists & Spreadsheet, Data & Statistics and Program Editor pages with TI's
  menus and dialogs. Results come from Giac, shown in TI's forms.
- Python pages in a sandboxed MicroPython, and Lua pages and widgets in a confined Lua 5.1.
- Question pages that can be answered, and DataQuest pages on their recorded runs.
- Lossless saving: what you did not edit is written back byte for byte.
- A GTK 4 window in TI's classic layout that follows the system theme.

TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by TI, and uses none
of TI's artwork, fonts or prose.

### What does not work yet

Nspire Desktop covers about 74 % of TI-Nspire CX CAS Student Software 6.3, counted over TI's menu items and
weighted by how much each application is used. The largest gaps:

- Graphs (42 of 116 items): no sequences, differential equations or equation templates.
- Program Editor (96 of 397): the 278 TI-Innovator Hub items are left out.
- Data & Statistics (38 of 70): no window settings, residual plot or shading under a function.
- Lua widgets (13 of 54), DataQuest (14 of 71) and Question (7 of 19) are partial. DataQuest only shows recorded
  runs, and differs from TI on struck data.
- Handheld transfers are tested against nspire-driver's simulator; only a CX II-T CAS was used on hardware.

The [parity table](crates/nspire-desktop/README.md#parity-with-ti-nspire-cx-cas-student-software-63) counts each
application and lists every difference from TI's software.

![The Content Explorer with a folder of documents on the computer and the Maths folder of a connected handheld](docs/images/content-explorer.png)

## Requirements

- Linux with Flatpak, or with GTK 4.12 or newer for the native packages.
- To use a handheld: the udev rule of [nspire-driver](https://github.com/MattFor/nspire-driver). Optional: its
  `nspired` to share the handheld, and `giac` for symbolic results (the Flatpak brings Giac).

## Install

On any distribution, as a Flatpak:

```sh
curl -LO https://github.com/MattFor/nspire-desktop/releases/latest/download/nspire-desktop-x86_64.flatpak
flatpak install --user nspire-desktop-x86_64.flatpak
```

Packages for Debian, Ubuntu, Fedora, openSUSE, Arch, Void, Alpine and Nix, and the one-time setup for the
calculator: [docs/install.md](docs/install.md).

## Usage

Open Nspire Desktop from the applications menu. Plug in a handheld and it shows up under Connected Handhelds.

![A Python page drawing a damped sine wave with ti_plotlib](docs/images/python-plot.png)

## Building

```sh
git clone https://github.com/MattFor/nspire-driver
git clone https://github.com/MattFor/nspire-desktop
cd nspire-desktop
./install                # builds, installs into ~/.local and opens .tns files with the app
cargo test --workspace
```

It needs Rust 1.92 or newer and GTK 4.12 or newer; [docs/install.md](docs/install.md) lists the rest and the crates.
The tests run against nspire-driver's simulator. [CONTRIBUTING.md](CONTRIBUTING.md) has what the GUI suite needs,
the lint commands and the hardware test.

## Removal

`flatpak uninstall com.mattfor.NspireDesktop`, or `./install --uninstall` for a build from source.

## Contributing

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT, see [LICENSE](LICENSE). By [MattFor](https://github.com/MattFor).
