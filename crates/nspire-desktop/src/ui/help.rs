//! Help ▸ Nspire Desktop Help, the guide built into the program (`docs/guide.md`, so it works offline and needs no
//! file from a package), and Help ▸ Keyboard Shortcuts, read from the application's own key bindings.

use gtk::prelude::*;
use gtk::{gio, glib};

/// `docs/guide.md`.
pub const GUIDE: &str = include_str!("../../../../docs/guide.md");

/// Title of the guide window.
pub const GUIDE_TITLE: &str = "Nspire Desktop Help";
/// Title of the shortcuts window.
pub const SHORTCUTS_TITLE: &str = "Keyboard Shortcuts";

/// Keys of the Content Explorer, bound on the explorer so text fields keep theirs.
pub(super) const EXPLORER_KEYS: &[(&str, &str)] = &[
	("F2", "win.rename"),
	("<Control>c", "win.copy"),
	("<Control>v", "win.paste"),
	("Delete", "win.delete"),
	("KP_Delete", "win.delete"),
	("<Control>a", "win.select-all"),
	("F5", "win.refresh"),
];

/// Keys of the Page Sorter, bound on the sorter for the same reason.
pub(super) const SORTER_KEYS: &[(&str, &str)] = &[
	("<Control>x", "win.cut"),
	("<Control>c", "win.copy"),
	("<Control>v", "win.paste"),
	("Delete", "win.delete"),
	("KP_Delete", "win.delete"),
	("F2", "win.rename"),
];

/// Names of bound actions that no menu item names.
const UNLISTED: &[(&str, &str)] = &[
	("win.new", "New document"),
	("win.notes-math-box", "Notes: Insert Math Box"),
	("win.notes-chem-box", "Notes: Insert Chem Box"),
	("win.python-run", "Python: Run, Rerun Last Program in the Shell"),
	("win.python-check", "Python: Check Syntax & Save"),
	("win.data-capture", "Lists & Spreadsheet: Capture Data"),
	("win.select-all", "Select All"),
	("win.refresh", "Refresh"),
	("win.go-to-tools", "Go to Document Tools, or back to the page"),
];

/// One block of the guide, as Pango markup.
#[derive(Debug, PartialEq, Eq)]
pub enum Block {
	/// A heading and its level, 1 to 6.
	Heading(u8, String),
	/// A list item and its marker (`•` or `1.`).
	Item(String, String),
	/// A paragraph.
	Para(String),
}

/// The blocks of the guide's Markdown: headings, list items and paragraphs. Inline code becomes `<tt>` and
/// `<https://…>` a link; everything else is text.
pub fn blocks(md: &str) -> Vec<Block> {
	let mut out: Vec<Block> = Vec::new();
	let mut open = false;
	for line in md.lines() {
		let t = line.trim();
		if t.is_empty() {
			open = false;
			continue;
		}
		let hashes = t.bytes().take_while(|&b| b == b'#').count();
		let number = t.bytes().take_while(u8::is_ascii_digit).count();
		if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
			out.push(Block::Heading(hashes as u8, inline(t[hashes..].trim())));
			open = false;
		} else if let Some(rest) = t.strip_prefix("- ") {
			out.push(Block::Item("\u{2022}".into(), inline(rest)));
			open = true;
		} else if number > 0 && t[number..].starts_with(". ") {
			out.push(Block::Item(t[..=number].to_owned(), inline(&t[number + 2..])));
			open = true;
		} else if let (true, Some(Block::Item(_, text) | Block::Para(text))) = (open, out.last_mut()) {
			text.push(' ');
			text.push_str(&inline(t));
		} else {
			out.push(Block::Para(inline(t)));
			open = true;
		}
	}
	out
}

fn inline(text: &str) -> String {
	let mut out = String::new();
	for (i, part) in text.split('`').enumerate() {
		if i % 2 == 1 {
			out.push_str(&format!("<tt>{}</tt>", glib::markup_escape_text(part)));
			continue;
		}
		let mut rest = part;
		while let Some(at) = rest.find("<http") {
			let Some(end) = rest[at..].find('>') else { break };
			out.push_str(&glib::markup_escape_text(&rest[..at]));
			let url = glib::markup_escape_text(&rest[at + 1..at + end]);
			out.push_str(&format!("<a href=\"{url}\">{url}</a>"));
			rest = &rest[at + end + 1..];
		}
		out.push_str(&glib::markup_escape_text(rest));
	}
	out
}

fn text_label(markup: &str, role: gtk::AccessibleRole) -> gtk::Label {
	gtk::Label::builder()
		.accessible_role(role)
		.label(markup)
		.use_markup(true)
		.wrap(true)
		.wrap_mode(gtk::pango::WrapMode::WordChar)
		.xalign(0.0)
		.max_width_chars(90)
		.selectable(true)
		.hexpand(true)
		.build()
}

/// A window of `title` that Escape closes, shown again instead of opened twice.
fn reuse_or_new(parent: &gtk::Window, title: &str, build: impl FnOnce() -> gtk::Widget) {
	let open = gtk::Window::list_toplevels()
		.into_iter()
		.filter_map(|w| w.downcast::<gtk::Window>().ok())
		.find(|w| w.transient_for().as_ref() == Some(parent) && w.title().as_deref() == Some(title));
	if let Some(w) = open {
		w.present();
		return;
	}
	let scroll = gtk::ScrolledWindow::builder()
		.focusable(true)
		.hscrollbar_policy(gtk::PolicyType::Never)
		.child(&build())
		.build();
	let win = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.default_width(640)
		.default_height(600)
		.child(&scroll)
		.build();
	let keys = gtk::ShortcutController::new();
	keys.add_shortcut(gtk::Shortcut::new(
		gtk::ShortcutTrigger::parse_string("Escape"),
		Some(gtk::NamedAction::new("window.close")),
	));
	win.add_controller(keys);
	// The page scrolls with the arrow keys; a focused first label would show all its text selected.
	GtkWindowExt::set_focus(&win, Some(&scroll));
	win.present();
}

/// Help ▸ Nspire Desktop Help.
pub fn show_guide(parent: &gtk::Window) {
	reuse_or_new(parent, GUIDE_TITLE, || {
		let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
		for m in ["top", "bottom", "start", "end"] {
			body.set_property(&format!("margin-{m}"), 18);
		}
		for b in blocks(GUIDE) {
			match b {
				Block::Heading(level, text) => {
					let l = text_label(&text, gtk::AccessibleRole::Heading);
					l.add_css_class(if level == 1 { "title-1" } else { "title-3" });
					l.update_property(&[gtk::accessible::Property::Level(i32::from(level))]);
					l.set_margin_top(if level == 1 { 0 } else { 8 });
					body.append(&l);
				}
				Block::Item(marker, text) => {
					let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
					let m = gtk::Label::builder()
						.label(&marker)
						.yalign(0.0)
						.width_chars(2)
						.xalign(1.0)
						.build();
					row.append(&m);
					row.append(&text_label(&text, gtk::AccessibleRole::Label));
					body.append(&row);
				}
				Block::Para(text) => body.append(&text_label(&text, gtk::AccessibleRole::Label)),
			}
		}
		body.upcast()
	});
}

/// Every menu item with an action: detailed action name → the item's path, such as `File ▸ Save Document`.
fn menu_paths(m: &gio::MenuModel, path: &str, out: &mut Vec<(String, String)>) {
	let text = |i, key| {
		m.item_attribute_value(i, key, Some(glib::VariantTy::STRING))
			.and_then(|v| v.get::<String>())
	};
	for i in 0..m.n_items() {
		let label = text(i, gio::MENU_ATTRIBUTE_LABEL).unwrap_or_default().replace('_', "");
		let here = match (path.is_empty(), label.is_empty()) {
			(_, true) => path.to_owned(),
			(true, false) => label.clone(),
			(false, false) => format!("{path} \u{25b8} {label}"),
		};
		if let Some(action) = text(i, gio::MENU_ATTRIBUTE_ACTION) {
			let target = m.item_attribute_value(i, gio::MENU_ATTRIBUTE_TARGET, None);
			out.push((
				gio::Action::print_detailed_name(&action, target.as_ref()).to_string(),
				here.clone(),
			));
		}
		for link in [gio::MENU_LINK_SECTION, gio::MENU_LINK_SUBMENU] {
			if let Some(sub) = m.item_link(i, link) {
				menu_paths(&sub, &here, out);
			}
		}
	}
}

/// What a bound action is called: its menu path, else its name from [`UNLISTED`], else the action itself.
fn action_label(paths: &[(String, String)], action: &str) -> String {
	paths
		.iter()
		.find(|(a, _)| a == action)
		.map(|(_, p)| p.clone())
		.or_else(|| {
			UNLISTED
				.iter()
				.find(|(a, _)| *a == action)
				.map(|(_, l)| (*l).to_owned())
		})
		.unwrap_or_else(|| action.to_owned())
}

/// `<Control>s` as the desktop writes it (`Ctrl+S`).
pub fn key_label(accel: &str) -> String {
	gtk::accelerator_parse(accel)
		.map(|(key, mods)| gtk::accelerator_get_label(key, mods).to_string())
		.unwrap_or_else(|| accel.to_owned())
}

/// The rows of the shortcuts window, by section: (what, keys).
pub fn shortcut_rows(app: &gtk::Application, menubar: &gio::MenuModel) -> Vec<(&'static str, Vec<(String, String)>)> {
	let mut paths = Vec::new();
	menu_paths(menubar, "", &mut paths);
	let mut global: Vec<(String, String)> = app
		.list_action_descriptions()
		.iter()
		.filter_map(|a| {
			let keys = app.accels_for_action(a);
			(!keys.is_empty()).then(|| {
				let keys: Vec<String> = keys.iter().map(|k| key_label(k)).collect();
				(action_label(&paths, a), keys.join(", "))
			})
		})
		.collect();
	global.sort();
	let scoped = |table: &[(&str, &str)]| {
		let mut rows: Vec<(String, String)> = Vec::new();
		for (accel, action) in table {
			let label = action_label(&paths, action);
			let key = key_label(accel);
			match rows.iter_mut().find(|(l, _)| *l == label) {
				Some((_, keys)) => {
					keys.push_str(", ");
					keys.push_str(&key);
				}
				None => rows.push((label, key)),
			}
		}
		rows
	};
	let keyboard = vec![
		("Go to the menu bar".to_owned(), key_label("F10")),
		("Next or previous control".to_owned(), "Tab, Shift+Tab".to_owned()),
		(
			"Document Tools: take an item".to_owned(),
			"The digit or letter before it".to_owned(),
		),
		("Close a dialog or this window".to_owned(), key_label("Escape")),
	];
	vec![
		("Menus and toolbar", global),
		("Content Explorer", scoped(EXPLORER_KEYS)),
		("Page Sorter", scoped(SORTER_KEYS)),
		("Keyboard", keyboard),
	]
}

/// Help ▸ Keyboard Shortcuts.
pub fn show_shortcuts(parent: &gtk::Window, app: &gtk::Application, menubar: &gio::MenuModel) {
	let rows = shortcut_rows(app, menubar);
	reuse_or_new(parent, SHORTCUTS_TITLE, move || {
		let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
		for m in ["top", "bottom", "start", "end"] {
			body.set_property(&format!("margin-{m}"), 18);
		}
		for (section, items) in rows {
			let head = gtk::Label::builder()
				.accessible_role(gtk::AccessibleRole::Heading)
				.label(section)
				.xalign(0.0)
				.margin_top(6)
				.build();
			head.add_css_class("title-4");
			body.append(&head);
			let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
			list.add_css_class("frame");
			list.update_property(&[gtk::accessible::Property::Label(section)]);
			for (what, keys) in items {
				let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
				for m in ["top", "bottom", "start", "end"] {
					row.set_property(&format!("margin-{m}"), 4);
				}
				row.append(
					&gtk::Label::builder()
						.label(&what)
						.xalign(0.0)
						.hexpand(true)
						.wrap(true)
						.build(),
				);
				row.append(&gtk::Label::builder().label(&keys).xalign(1.0).build());
				let r = gtk::ListBoxRow::builder().child(&row).activatable(false).build();
				r.update_property(&[gtk::accessible::Property::Label(&format!("{what}: {keys}"))]);
				list.append(&r);
			}
			body.append(&list);
		}
		body.upcast()
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn guide_blocks() {
		let md = "# Title\n\nOne line\nand more `a<b` & <https://x.org/a>.\n\n- item\n  goes on\n1. first\n\n## Sub";
		assert_eq!(
			blocks(md),
			vec![
				Block::Heading(1, "Title".into()),
				Block::Para(
					"One line and more <tt>a&lt;b</tt> &amp; <a href=\"https://x.org/a\">https://x.org/a</a>.".into()
				),
				Block::Item("\u{2022}".into(), "item goes on".into()),
				Block::Item("1.".into(), "first".into()),
				Block::Heading(2, "Sub".into()),
			]
		);
	}

	#[test]
	fn guide_parses_as_markup() {
		let blocks = blocks(GUIDE);
		assert!(matches!(blocks.first(), Some(Block::Heading(1, t)) if t == "Nspire Desktop Guide"));
		for b in blocks {
			let (Block::Heading(_, t) | Block::Item(_, t) | Block::Para(t)) = b;
			// GtkLabel takes <a> itself; Pango does not know it.
			let mut s = t.replace("</a>", "");
			while let Some(i) = s.find("<a href=\"") {
				let end = s[i..].find("\">").map(|j| i + j + 2).unwrap_or(s.len());
				s.replace_range(i..end, "");
			}
			gtk::pango::parse_markup(&s, '\0').unwrap_or_else(|e| panic!("{t}: {e}"));
		}
	}
}
