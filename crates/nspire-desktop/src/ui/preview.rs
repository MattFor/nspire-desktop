//! Read-only views of the applications the editor cannot edit yet (Lists & Spreadsheet, Program Editor, Lua,
//! Question), from `nspire-tns`'s preview model.

use gtk::prelude::*;
use gtk::{glib, pango};
use nspire_tns::{PageContent, RichText, RunStyle};

fn mono(text: &str) -> gtk::Widget {
	let buf = gtk::TextBuffer::new(None);
	buf.set_text(text);
	gtk::TextView::builder()
		.buffer(&buf)
		.editable(false)
		.monospace(true)
		.wrap_mode(gtk::WrapMode::None)
		.top_margin(6)
		.left_margin(6)
		.build()
		.upcast()
}

fn label(text: &str) -> gtk::Label {
	gtk::Label::builder()
		.label(text)
		.xalign(0.0)
		.wrap(true)
		.wrap_mode(pango::WrapMode::WordChar)
		.selectable(true)
		.build()
}

/// Notes and questions as Pango markup: titles and subheads bold, math boxes monospace.
pub fn rich_markup(t: &RichText) -> String {
	t.paragraphs
		.iter()
		.map(|p| {
			p.runs
				.iter()
				.map(|r| {
					let text = glib::markup_escape_text(&r.text);
					match r.style {
						RunStyle::Title => format!("<span size='x-large' weight='bold'>{text}</span>"),
						RunStyle::Subhead => format!("<span size='large' weight='bold'>{text}</span>"),
						RunStyle::Keyword => format!("<b>{text}</b>"),
						RunStyle::Math => format!("<tt>{text}</tt>"),
						RunStyle::Image => format!("<i>[image {text}]</i>"),
						_ => text.to_string(),
					}
				})
				.collect::<String>()
		})
		.collect::<Vec<_>>()
		.join("\n")
}

/// Calculator entries and spreadsheet rows a read-only view or thumbnail builds, each of some labels.
const PREVIEW_ROWS: usize = 50;

/// The read-only view of a pane the editor cannot edit yet.
pub fn pane_content(content: &PageContent) -> gtk::Widget {
	match content {
		PageContent::Notes(t) | PageContent::Question(t) => {
			let l = label("");
			l.set_markup(&rich_markup(t));
			l.upcast()
		}
		PageContent::Calculator(entries) => {
			let g = gtk::Grid::builder().column_spacing(24).row_spacing(6).build();
			// A page shows about a screenful; a document can hold any number of entries.
			for (row, e) in (0i32..).zip(entries.iter().take(PREVIEW_ROWS)) {
				let input = label(&e.input);
				input.add_css_class("monospace");
				let result = label(&e.result);
				result.add_css_class("monospace");
				result.set_xalign(1.0);
				result.set_hexpand(true);
				g.attach(&input, 0, row, 1, 1);
				g.attach(&result, 1, row, 1, 1);
			}
			g.upcast()
		}
		PageContent::Python { name, source, dirty } => {
			let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
			let head = if *dirty {
				format!("{name} (unsaved changes)")
			} else {
				name.clone()
			};
			b.append(&label(&head));
			b.append(&mono(source.as_deref().unwrap_or("")));
			b.upcast()
		}
		PageContent::Program {
			name,
			kind,
			visibility,
			source,
		} => {
			let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
			let head = [visibility.as_str(), kind.as_str(), name.as_str()]
				.iter()
				.filter(|s| !s.is_empty())
				.copied()
				.collect::<Vec<_>>()
				.join(" ");
			b.append(&label(&head));
			b.append(&mono(source));
			b.upcast()
		}
		PageContent::Lua { title, source, .. } => {
			let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
			if let Some(t) = title {
				b.append(&label(t));
			}
			b.append(&mono(source));
			b.upcast()
		}
		PageContent::Spreadsheet(columns) => spreadsheet(columns),
		_ => {
			let l = label("No preview is available for this application yet.");
			l.add_css_class("dim-label");
			l.upcast()
		}
	}
}

/// Column letters `A`, `B`, ..., `Z`, `AA`.
pub fn column_letter(mut i: usize) -> String {
	let mut s = String::new();
	loop {
		s.insert(0, char::from(b'A' + (i % 26) as u8));
		if i < 26 {
			return s;
		}
		i = i / 26 - 1;
	}
}

fn spreadsheet(columns: &[nspire_tns::Column]) -> gtk::Widget {
	let g = gtk::Grid::builder().column_spacing(16).row_spacing(4).build();
	for (c, col) in (1i32..).zip(columns) {
		let idx = usize::try_from(c - 1).unwrap_or(0);
		let head = match &col.name {
			Some(n) => format!("{} {n}", column_letter(idx)),
			None => column_letter(idx),
		};
		let h = label(&head);
		h.add_css_class("heading");
		g.attach(&h, c, 0, 1, 1);
		for cell in col.cells.iter().filter(|c| c.row as usize <= PREVIEW_ROWS) {
			let text = cell.value.clone().or_else(|| cell.formula.clone()).unwrap_or_default();
			let row = i32::try_from(cell.row).unwrap_or(i32::MAX);
			g.attach(&label(&text), c, row, 1, 1);
		}
	}
	let cells = columns.iter().flat_map(|c| &c.cells);
	let max_row = cells.map(|c| c.row).max().unwrap_or(0).min(PREVIEW_ROWS as u32);
	for r in 1..=max_row {
		// Not `label`: it wraps, and a narrow picture breaks 10 into two lines.
		let l = gtk::Label::new(Some(&r.to_string()));
		l.set_xalign(0.0);
		l.add_css_class("dim-label");
		g.attach(&l, 0, i32::try_from(r).unwrap_or(i32::MAX), 1, 1);
	}
	g.upcast()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn columns() {
		assert_eq!(column_letter(0), "A");
		assert_eq!(column_letter(25), "Z");
		assert_eq!(column_letter(26), "AA");
		assert_eq!(column_letter(27), "AB");
		assert_eq!(column_letter(701), "ZZ");
		assert_eq!(column_letter(702), "AAA");
	}

	#[test]
	fn labels_and_markup() {
		let notes = nspire_tns::notes("Title", "Body <b>&").unwrap();
		let doc = nspire_tns::Document::read(&notes).unwrap();
		let PageContent::Notes(t) = &doc.problems[0].pages[0].panes[0].content else {
			panic!("notes")
		};
		let m = rich_markup(t);
		assert!(m.contains("Body &lt;b&gt;&amp;"), "{m}");
	}
}
