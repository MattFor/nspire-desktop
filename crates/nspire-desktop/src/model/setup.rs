//! What the user is told when a part the app needs is missing on this computer, and how to add it on this
//! distribution.

/// The Calculator's note when Giac is missing (the history keeps TI's "Error: Internal error").
pub const NO_GIAC: &str = "Symbolic results such as solve() and factor() need Giac, which is not installed. Numeric \
                           results work without it.";

/// The handheld pane and Handheld page when no handheld can be found at all.
pub const NO_USB: &str = "Nspire Desktop cannot list the USB devices of this computer, and nspired is not running. \
                          Start nspired, or give the app access to USB devices. For the Flatpak, run:";

/// The command that gives the Flatpak access to USB devices.
pub const FLATPAK_USB: &str = "flatpak override --user --device=all com.mattfor.NspireDesktop";

/// The command that installs Giac on the distribution that `os_release` (the text of `/etc/os-release`) names, or
/// `None` when its package is not known. Package names from the distributions' indexes (2026-12): Debian and
/// Ubuntu ship `giac` in `xcas`.
pub fn giac_command(os_release: &str) -> Option<&'static str> {
	let field = |key: &str| {
		os_release
			.lines()
			.find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
			.map(|v| v.trim().trim_matches('"').to_ascii_lowercase())
			.unwrap_or_default()
	};
	let (id, like) = (field("ID"), field("ID_LIKE"));
	for name in std::iter::once(id.as_str()).chain(like.split_whitespace()) {
		match name {
			"debian" | "ubuntu" => return Some("sudo apt install xcas"),
			"fedora" => return Some("sudo dnf install giac"),
			"arch" => return Some("sudo pacman -S giac"),
			"void" => return Some("sudo xbps-install giac"),
			// RHEL and its rebuilds name fedora in ID_LIKE but do not ship Giac.
			"rhel" | "centos" => return None,
			_ => {}
		}
	}
	None
}

/// The command for this computer, read from `/etc/os-release` (or `/usr/lib/os-release`).
pub fn giac_command_here() -> Option<&'static str> {
	["/etc/os-release", "/usr/lib/os-release"]
		.iter()
		.find_map(|p| std::fs::read_to_string(p).ok())
		.and_then(|t| giac_command(&t))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn giac_package_by_distribution() {
		for (release, want) in [
			("ID=debian\n", Some("sudo apt install xcas")),
			(
				"NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n",
				Some("sudo apt install xcas"),
			),
			("ID=fedora\n", Some("sudo dnf install giac")),
			("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n", None),
			("ID=manjaro\nID_LIKE=arch\n", Some("sudo pacman -S giac")),
			("ID=\"void\"\n", Some("sudo xbps-install giac")),
			("ID=opensuse-tumbleweed\nID_LIKE=\"opensuse suse\"\n", None),
			("", None),
		] {
			assert_eq!(giac_command(release), want, "{release}");
		}
	}
}
