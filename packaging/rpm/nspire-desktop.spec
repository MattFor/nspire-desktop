# RPM spec of Nspire Desktop for Fedora and openSUSE. Builds from the release tarballs of nspire-desktop and of
# nspire-driver, whose crates the desktop builds by path until they come from crates.io. cargo fetches the crates.
#   rpmbuild -bb packaging/rpm/nspire-desktop.spec   (sources in %_sourcedir: spectool -g, or the files below)
%global driver_version 1.0.0
%global micropython_version 1.29.0

Name:           nspire-desktop
Version:        1.0.1
Release:        1%{?dist}
Summary:        Software for TI-Nspire calculators
License:        MIT
URL:            https://github.com/MattFor/nspire-desktop
Source0:        %{url}/archive/refs/tags/v%{version}/nspire-desktop-%{version}.tar.gz
Source1:        https://github.com/MattFor/nspire-driver/archive/refs/tags/v%{driver_version}/nspire-driver-%{driver_version}.tar.gz
Source2:        https://github.com/micropython/micropython/archive/refs/tags/v%{micropython_version}/micropython-%{micropython_version}.tar.gz

BuildRequires:  cargo >= 1.92
BuildRequires:  gcc
BuildRequires:  make
BuildRequires:  patch
BuildRequires:  python3
BuildRequires:  pkgconfig(gtk4) >= 4.12
BuildRequires:  /usr/bin/glib-compile-resources
# gdk-pixbuf saves JPEG captures through glycin; openSUSE's gdk-pixbuf does not pull the loaders in.
Requires:       glycin-loaders
Recommends:     giac
Recommends:     nspire-driver

%description
Open-source desktop software for TI-Nspire calculators on Linux, modelled on TI-Nspire Student Software:
documents with Calculator, Notes, Graphs, Geometry, Lists & Spreadsheet, Data & Statistics, Program Editor,
Python and Lua pages, and file transfers, screen captures and OS updates for connected handhelds.

TI-Nspire is a trademark of Texas Instruments. This project is not affiliated with or endorsed by TI.

%prep
%setup -q -c -a 1
mv nspire-desktop-%{version} nspire-desktop
mv nspire-driver-%{driver_version} nspire-driver
install -Dm644 %{SOURCE2} nspire-desktop/crates/nspire-python/micropython/dl/micropython-%{micropython_version}.tar.gz

%build
cd nspire-desktop
cargo build --release --locked -p nspire-desktop -p nspire-lua
JOBS=%{?_smp_build_ncpus}%{!?_smp_build_ncpus:4} crates/nspire-python/micropython/build.sh --offline --install "${CARGO_TARGET_DIR:-target}/release"

%install
cd nspire-desktop
./install --destdir %{buildroot} --prefix %{_prefix} --bin-dir "${CARGO_TARGET_DIR:-target}/release"
# ./install added the crates to the list; %license below takes the file from here.
cp %{buildroot}%{_datadir}/licenses/nspire-desktop/LICENSE-THIRD-PARTY .

%files
%license nspire-desktop/LICENSE nspire-desktop/LICENSE-THIRD-PARTY
%doc nspire-desktop/README.md
%{_bindir}/nspire-desktop
%{_libexecdir}/nspire-desktop/
%{_datadir}/applications/com.mattfor.NspireDesktop.desktop
%{_datadir}/metainfo/com.mattfor.NspireDesktop.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/com.mattfor.NspireDesktop.svg
%{_datadir}/mime/packages/com.mattfor.NspireDesktop.xml
