//! The window on any desktop: its icons, its size on small screens, and the menus of the frame.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("window_icons", window_icons)];

/// The words in quotes in `text` that name a symbolic icon.
fn icon_names(text: &str) -> impl Iterator<Item = &str> {
	text.split('"').filter(|s| {
		s.ends_with("-symbolic")
			&& s.bytes()
				.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
	})
}

/// Every icon the program names draws on a desktop whose icon theme has none of them: it is in the program's own
/// resources or in GTK's.
fn window_icons(_: &Ctx) -> Result<(), String> {
	fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
		for p in files_in(dir) {
			if p.is_dir() {
				sources(&p, out);
			} else if p.extension().is_some_and(|e| e == "rs") {
				out.push(p);
			}
		}
	}
	let bare = gtk::IconTheme::new();
	bare.set_theme_name(Some("no-such-theme"));
	bare.set_search_path(&[]);
	bare.add_resource_path("/com/mattfor/NspireDesktop/icons");
	let mut files = Vec::new();
	sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
	let mut seen = 0;
	for f in &files {
		let text = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
		for name in icon_names(&text) {
			seen += 1;
			check(bare.has_icon(name), || {
				format!("{} names {name}, which only an icon theme has", f.display())
			})?;
		}
	}
	check(seen > 40, || format!("found only {seen} icon names"))
}
