//! Compiles `data/resources.gresource.xml` (our icons) with `glib-compile-resources`, which comes with GLib's
//! development files like the GTK headers this crate needs anyway.

use std::process::Command;

fn main() {
	let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
	println!("cargo::rerun-if-changed=data");
	let status = Command::new("glib-compile-resources")
		.args(["--sourcedir", "data", "--target"])
		.arg(format!("{out}/resources.gresource"))
		.arg("data/resources.gresource.xml")
		.status()
		.expect("glib-compile-resources (GLib development tools) must be installed");
	assert!(status.success(), "glib-compile-resources failed");
}
