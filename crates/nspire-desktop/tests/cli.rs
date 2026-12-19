//! The command line answers `--version` and `--help` without a display.

use std::process::Command;

#[test]
fn version_and_help() {
	let run = |arg: &str| {
		let out = Command::new(env!("CARGO_BIN_EXE_nspire-desktop"))
			.arg(arg)
			.env_remove("DISPLAY")
			.env_remove("WAYLAND_DISPLAY")
			// The help text must read the same in any locale, the C locale too.
			.env_remove("LANG")
			.env_remove("LC_ALL")
			.env_remove("LC_CTYPE")
			.env_remove("LC_MESSAGES")
			.output()
			.unwrap();
		assert!(out.status.success(), "{arg}: {out:?}");
		String::from_utf8(out.stdout).unwrap()
	};
	assert_eq!(
		run("--version").trim(),
		format!("nspire-desktop {}", env!("CARGO_PKG_VERSION"))
	);
	let help = run("--help");
	assert!(help.contains("[FILE.tns...]") && help.contains("--version"), "{help}");
}
