# Nspire Desktop

[![CI](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/MattFor/nspire-desktop/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/MattFor/nspire-desktop)](https://github.com/MattFor/nspire-desktop/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Open-source desktop software for TI-Nspire calculators on Linux, modelled on TI-Nspire Student Software.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.gif">
  <img src="docs/images/hero-light.gif" alt="A Calculator page gives exact answers, then a slider changes the graph next to it">
</picture>

## Features

- Exact answers for algebra and calculus, computed by Giac and shown in TI's forms.
- Graphs with sliders, 3D surfaces, geometry, spreadsheets, statistics, notes and TI-Basic, with TI's menus and
  dialogs.
- Python programs that calculate and draw, in a sandboxed MicroPython. Lua pages and widgets, with TI's `physics`
  library, in a confined Lua 5.1.
- Files, screen captures and OS installation for connected handhelds, with checks before an OS is sent.
- Question pages that can be answered, and DataQuest pages with recorded, typed or live data.
- Lossless saving: parts of a document without edits are written back byte for byte.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/pages-dark.png">
  <img src="docs/images/pages-light.png" alt="A 3D surface, a Python drawing, and pendulum data with a power regression">
</picture>

TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by TI, and uses none
of TI's artwork, fonts or prose.

### What does not work yet

Nspire Desktop covers about 99 % of TI-Nspire CX CAS Student Software 6.3, counted over TI's menu items and
weighted by use. The largest gaps:

- TI-Innovator Hub commands run as in TI's software with no hub: the app does not talk to one.
- DataQuest reads Vernier's Go! sensors only. This is [experimental](docs/install.md#live-sensors): no real sensor was
  tested yet.
- Handheld transfers are tested against nspire-driver's simulator; only a CX II-T CAS was used on hardware.

The [parity table](crates/nspire-desktop/README.md#parity-with-ti-nspire-cx-cas-student-software-63) counts each
application and lists every difference.

## Requirements

Linux with Flatpak, or with GTK 4.12 or newer for the native packages. A handheld also needs the udev rule of
[nspire-driver](https://github.com/MattFor/nspire-driver).

## Install

On any distribution, as a Flatpak:

```sh
curl -LO https://github.com/MattFor/nspire-desktop/releases/latest/download/nspire-desktop-x86_64.flatpak
flatpak install --user nspire-desktop-x86_64.flatpak
```

Packages for Debian, Ubuntu, Fedora, openSUSE, Arch, Void, Alpine and Nix, and the calculator setup:
[docs/install.md](docs/install.md).

## Usage

Open Nspire Desktop from the applications menu. Documents open without a handheld. A handheld that is plugged in
shows up under Connected Handhelds: drag files between the lists to copy them. More in the [guide](docs/guide.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/explorer-dark.png">
  <img src="docs/images/explorer-light.png" alt="The Content Explorer lists the documents on the computer and on a connected handheld">
</picture>

## Building

```sh
git clone https://github.com/MattFor/nspire-driver
git clone https://github.com/MattFor/nspire-desktop
cd nspire-desktop
./install    # builds and installs into ~/.local
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the build requirements and the tests.

## Removal

`flatpak uninstall com.mattfor.NspireDesktop`, or `./install --uninstall` for a build from source.

## Contributing

Bug reports and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT, see [LICENSE](LICENSE). By [MattFor](https://github.com/MattFor). Bundled code: [LICENSE-THIRD-PARTY](LICENSE-THIRD-PARTY).
