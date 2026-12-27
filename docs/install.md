# Installing

The [Flatpak](#flatpak) installs with one command and gets updates. The other files are on the
[releases page](https://github.com/MattFor/nspire-desktop/releases): packages for the common distributions, a tarball
for the rest, and `SHA256SUMS`. The commands below use the x86_64 names; aarch64 files are next to them.

| Distribution                                                | Use                                 |
|-------------------------------------------------------------|-------------------------------------|
| Any distribution with Flatpak, also Debian 12, Ubuntu 22.04 | [Flatpak](#flatpak)                 |
| Debian 13, Ubuntu 24.04 and newer, Linux Mint 22            | [.deb](#debian-and-ubuntu)          |
| Fedora, openSUSE Tumbleweed                                 | [.rpm](#fedora-and-opensuse)        |
| Arch Linux, Manjaro, EndeavourOS                            | [.pkg.tar.zst](#arch-linux)         |
| Void Linux                                                  | [the template](#void-linux)         |
| Alpine Linux edge                                           | [.apk](#alpine-linux)               |
| NixOS and Nix                                               | [the flake](#nix)                   |
| Any other with GTK 4.12 or newer                            | [the tarball](#other-distributions) |

Then set up the calculator once: [Calculator access](#calculator-access).

## Flatpak

Open [nspire-desktop.flatpakref](https://nspire.mattfor.com/flatpak/nspire-desktop.flatpakref) with the software
centre, or:

```sh
flatpak install --user https://nspire.mattfor.com/flatpak/nspire-desktop.flatpakref
```

New versions come through the software centre or `flatpak update`. A copy from a `.flatpak` file of the releases page
gets none. Remove such a copy first; the settings stay:

```sh
flatpak uninstall --user com.mattfor.NspireDesktop
```

The app brings Giac, MicroPython and the Lua runner; the source of Giac is on the releases page. Flatpak takes the
GNOME runtime from Flathub; when Flathub is not set up yet, it asks to add it. Giac is built without PARI, NTL and
GSL, so a few number-theory and numeric commands can answer differently from a distribution's Giac.

The app reaches the calculator over USB and the `nspired` socket of the host. The sandbox cannot install the udev
rule: see [Calculator access](#calculator-access).

## Debian and Ubuntu

```sh
sudo apt install ./nspire-desktop_*_amd64.deb ./nspire-driver_*_amd64.deb
```

The second package, from [nspire-driver](https://github.com/MattFor/nspire-driver/releases), brings the udev rule
and `nspired`. apt also installs Giac (package `xcas`) as a recommended package. Giac gives symbolic results;
without it Calculator and Notes answer numerically.

## Fedora and openSUSE

```sh
sudo dnf install ./nspire-desktop-*.x86_64.rpm ./nspire-driver-*.x86_64.rpm   # Fedora
sudo zypper install --allow-unsigned-rpm ./nspire-desktop-*.x86_64.rpm ./nspire-driver-*.x86_64.rpm   # openSUSE
```

Both install Giac as a recommended package.

## Arch Linux

Install the release package; add `giac` for exact answers:

```sh
sudo pacman -U ./nspire-desktop-*-x86_64.pkg.tar.zst
```

The PKGBUILDs are in `packaging/arch/`. AUR packages (`nspire-desktop`, `nspire-desktop-bin`,
`nspire-desktop-git`, and the same for `nspire-driver`) are not up yet.

## Void Linux

The template is not in void-packages. Build it in a local checkout of void-packages:

```sh
mkdir -p srcpkgs/nspire-desktop
cp /path/to/nspire-desktop/packaging/void/template srcpkgs/nspire-desktop/
xgensum -i srcpkgs/nspire-desktop/template
./xbps-src pkg nspire-desktop
sudo xbps-install -R hostdir/binpkgs nspire-desktop nspire-driver giac
```

nspire-driver has its template in its own `packaging/void/`.

## Alpine Linux

Alpine edge has the Rust and GTK versions the app needs:

```sh
doas apk add --allow-untrusted ./nspire-desktop-*.x86_64.apk
```

The `APKBUILD` is in `packaging/alpine/`; nspire-driver has its own. Alpine has no Giac package, so results are
numeric.

## Nix

```sh
nix run github:MattFor/nspire-desktop
```

On NixOS, add the package and the udev rule of nspire-driver to the system configuration:

```nix
environment.systemPackages = [ nspire-desktop nspire-driver ];
services.udev.packages = [ nspire-driver ];
```

## Other distributions

The tarball needs GTK 4.12 or newer and glibc 2.39 or newer. It installs into `~/.local` (set `--prefix` for
another place):

```sh
tar -xzf nspire-desktop-x86_64-unknown-linux-gnu-v*.tar.gz
cd nspire-desktop-x86_64-unknown-linux-gnu-v*/
./install
```

`./install --uninstall` removes it again. With GTK older than 4.12 (Debian 12, Ubuntu 22.04), use the Flatpak.

There is no AppImage. An AppImage brings its own GTK, so it must be built on the oldest system it supports. GTK 4.12
does not exist as a package on such systems, and a GTK 4 built from source still loads the host's Mesa, GL
drivers, input methods and GSettings schemas, which break when versions differ. Flatpak brings these parts in its
runtime and GL extensions, matched to its GTK, and runs on every distribution an AppImage would.

## Calculator access

Do this once per computer. The packages of nspire-driver include this setup; the Flatpak and the tarball need it by
hand.

1. Install the udev rule, which lets the app open the calculator without root. Take `70-ti-nspire.rules` from
   [nspire-driver](https://github.com/MattFor/nspire-driver/tree/master/packaging/udev):

   ```sh
   sudo install -Dm644 70-ti-nspire.rules /etc/udev/rules.d/70-ti-nspire.rules
   sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=usb --attr-match=idVendor=0451
   ```

2. Optional: run `nspired`, which shows the calculator in the file manager and shares it between the app, the
   `nspire` CLI and TI's software. Its packages start it at login. Without it the app opens the calculator itself.

Without the rule the app shows the rule and these commands when it cannot open the calculator.

## Live sensors

DataQuest pages can read Vernier's Go!Temp, Go!Link and Go!Motion on a USB port (Linux only). This is experimental: it
is tested with a simulated sensor only, not yet with a real one. Owners of these sensors can
[report](https://github.com/MattFor/nspire-desktop/issues) how they work, good or bad.

The udev rule above covers the sensors too, from version 1.1.0 of nspire-driver. Without it,
the page says that the sensor may not be opened. After the rule is installed, plug the sensor in again.

The collection modes Photogate Timing and Drop Counting need a digital sensor on a Lab Cradle, so they stay grey.

To try live collection without a sensor, close the app and start it with simulated ones:

```sh
NSPIRE_SIM_SENSOR=temperature,motion nspire-desktop
```

The names are `temperature` (a cup that cools), `motion` (a weight on a spring) and `pressure` (a syringe). Everything
they give is named `Simulated` on the page and in the document.

## Build from source

### Requirements

- Linux.
- GTK 4.12 or newer with its development files, and GLib's `glib-compile-resources` (in the GLib development tools),
  which `build.rs` runs to compile the icons.
- A checkout of [nspire-driver](https://github.com/MattFor/nspire-driver) next to this one, so that both folders
  share a parent: the crates reach it by relative path.
- Rust 1.92 or newer.
- For Python pages: `gcc`, `make`, `curl`, `patch` and `python3`, which build `nspire-micropython`.
- Optional: `giac` on `PATH` (or `$NSPIRE_GIAC`) for symbolic results in Calculator and Notes. Without it only
  numeric entries work. Giac is GPL-3: it runs as a separate process and is never linked.

### Build and install

```sh
git clone https://github.com/MattFor/nspire-driver
git clone https://github.com/MattFor/nspire-desktop
cd nspire-desktop
./install
```

`./install` builds the app and its two runners, then installs them into `~/.local`, with the launcher, the icon, the
`.tns` file type, the AppStream data and the licences. `--prefix DIR` installs elsewhere, `--bin-dir DIR` takes programs
built before, `--destdir DIR` stages the files for a package, and `--uninstall` removes them.

To build by hand:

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
`cargo run -p nspire-desktop` alone does not build it. The app looks for both runners in `$NSPIRE_LUA_HOST` and
`$NSPIRE_PYTHON_INTERPRETER`, then next to itself, then in `../libexec/nspire-desktop/`. Without them a Lua page says
that it is not installed, and a Python page says how to build the interpreter.

Build the interpreter and the app from the same commit: the runner and the interpreter must match. Delete an
older `crates/nspire-python/micropython/build/` folder before a build of a new interpreter.

The [app's README](../crates/nspire-desktop/README.md) covers how handhelds are found, where settings are kept, and
the table of what matches TI-Nspire CX CAS Student Software, what differs on purpose and which menu items are left
out.

### Packages

`packaging/` holds the recipe of each format. `packaging/distro/run IMAGE package` builds the package of a
distribution in a container of it (podman or docker), as the release does; `packaging/flatpak/build` builds the
Flatpak bundle. `update-repo` and `copy-repo` next to it put a release into the Flatpak repository of the website, and
`test-repo` tests both.

## Tests

```sh
cargo test --workspace
packaging/distro/run fedora:latest   # the same in a container of another distribution
```

The tests need no handheld: they run against `nspire-sim`, the simulator in nspire-driver. What the GUI suite, the
Python tests and the Calculator steps need is in [CONTRIBUTING.md](../CONTRIBUTING.md).

## Crates

| Crate                                      | What it is                                                                |
|--------------------------------------------|---------------------------------------------------------------------------|
| [nspire-desktop](../crates/nspire-desktop) | the GTK 4 app                                                             |
| [nspire-doc](../crates/nspire-doc)         | `.tns` document model: lossless load and save, typed views, undo and redo |
| [nspire-math](../crates/nspire-math)       | expression tree, codecs, display formatter, units, evaluator, 2D layout   |
| [nspire-plot](../crates/nspire-plot)       | graph windows, axis ticks as TI places them, function sampling            |
| [nspire-cas](../crates/nspire-cas)         | CAS layer: Giac in a separate process, TI's own finance and statistics    |
| [nspire-python](../crates/nspire-python)   | sandboxed MicroPython runner with TI's `ti_*` modules                     |
| [nspire-lua](../crates/nspire-lua)         | sandboxed Lua 5.1 runner (`nspire-lua-host`) with TI's Lua API            |
| [nspire-physics](../crates/nspire-physics) | rigid bodies for Lua scripts: a port of Chipmunk 5.3.4                    |
| [nspire-basic](../crates/nspire-basic)     | TI-Basic parser, Check Syntax and interpreter                             |
| [nspire-geo](../crates/nspire-geo)         | geometry objects that follow their parents                                |
| [nspire-sensor](../crates/nspire-sensor)   | Vernier's Go! sensors on USB, and a simulated one (experimental)          |

TI's interface as observed and the editor's design are in [ui-reference.md](ui-reference.md) and
[editor-design.md](editor-design.md). Known faults of TI's software, and the mode that repeats them, are in
[ti-bugs.md](ti-bugs.md).
