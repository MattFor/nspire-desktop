//! Notes pages whose text holds its formats on the words, as older versions of TI's software saved it.

use super::*;

/// A page of an older version: `Red` bold and red, ` plain`, a triangle with an italic `T` and a math box.
fn old_page() -> Result<Vec<u8>, String> {
	let word = |name: &str, tc: u32, fst: u8, text: &str| {
		format!(
			"<leaf name=\"{name}\" fi=\"1\" np=\"1\" tc0=\"{tc}\" fc0=\"268435199\" fn0=\"\" fs0=\"0\" fst0=\"{fst}\" \
			 pp0=\"{}\">{text}</leaf>",
			text.len()
		)
	};
	let line = |s: &str| format!("<node name=\"1para\"><node name=\"1rtline\">{s}</node></node>");
	let math = "<node name=\"0el\" flags=\"8\" fi=\"1\" tc=\"254\" fs=\"11\"><mbox><attr iomode=\"1\" active=\"true\" comp=\"1\"/>\
	            <out><err>0</err></out></mbox><node name=\"0el\" fi=\"1\" tc=\"254\" fs=\"11\"><leaf name=\"0text\">x</leaf>\
	            </node></node>";
	let text = format!(
		"<r2dtotree><node name=\"1doc\">{}{}</node></r2dtotree>",
		line(&format!(
			"{}{}",
			word("1word", 16_711_680, 1, "Red "),
			word("1word", 0, 0, "plain")
		)),
		line(&format!("{}{math}", word("1tri", 0, 2, "T"))),
	);
	let mut pkg = nspire_tns::Package::read(&nspire_tns::notes("", "x").map_err(|e| e.to_string())?)
		.map_err(|e| e.to_string())?;
	let e = pkg
		.entries
		.iter_mut()
		.find(|e| e.name == "Problem1.xml")
		.ok_or("Problem1.xml")?;
	let xml = e.xml().map_err(|e| e.to_string())?;
	let start = xml.find("<np:fmtxt>").ok_or("no text")? + "<np:fmtxt>".len();
	let end = xml.find("</np:fmtxt>").ok_or("no text end")?;
	let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
	let xml = format!("{}{escaped}{}", &xml[..start], &xml[end..]);
	let header = e.cipher_header();
	e.set_xml(&xml, header).map_err(|e| e.to_string())?;
	pkg.write().map_err(|e| e.to_string())
}

/// The words and shapes of a page with their looks, a line break as `¶`, a math box in brackets.
fn looks(t: &DocTab) -> Result<Vec<(String, TextFormat)>, String> {
	let n = stored_notes(t)?;
	let mut out = Vec::new();
	for p in &n.paragraphs {
		for i in &p.items {
			match i {
				Inline::Text(r) => out.push((r.text.clone(), n.format_of(r.format))),
				Inline::Math(m) => out.push((format!("[{}]", m.text()), TextFormat::default())),
				Inline::Other(e) => {
					let (_, runs) = shape_runs(e).ok_or("no shape")?;
					out.extend(runs.into_iter().map(|(f, s)| (format!("△{s}"), n.format_of(f))));
				}
				Inline::Image(_) => return Err("an image".into()),
			}
		}
		out.push(("¶".into(), TextFormat::default()));
	}
	Ok(out)
}

/// `Problem1.xml` as a save writes it.
fn saved_xml(t: &DocTab) -> Result<String, String> {
	let bytes = t.doc.borrow().save().map_err(|e| e.to_string())?;
	let pkg = nspire_tns::Package::read(&bytes).map_err(|e| e.to_string())?;
	let e = pkg.entries.iter().find(|e| e.name == "Problem1.xml");
	e.ok_or("Problem1.xml")?.xml().map_err(|e| e.to_string())
}

/// Typing keeps the look of each word and shape, in the stored page and after a reopen; Undo gives the file's own
/// bytes back; what goes to a new page and back looks the same there.
pub(super) fn editor_notes_older_text(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let bytes = old_page()?;
	let path = c.docs.join("older-text.tns");
	std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	let d = TextFormat::default();
	let red = TextFormat {
		bold: true,
		color: 16_711_680,
		..d
	};
	let word = |s: &str, f: TextFormat| (s.to_owned(), f);
	let line2 = [
		word("△T", TextFormat { italic: true, ..d }),
		word("[x]", d),
		word("¶", d),
	];
	let page = |first: &[(String, TextFormat)]| [first, &[word("¶", d)], &line2].concat();
	let before = page(&[word("Red ", red), word("plain", d)]);
	check(looks(&t)? == before, || format!("read: {:?}", looks(&t)))?;
	c.h.pump(200);
	c.h.shot("notes-older-text.png")?;
	focus_main(c)?;
	v.view.grab_focus();
	let b = v.buffer();
	b.place_cursor(&b.iter_at_offset(3));
	c.h.xdotool(&["type", "dish"])?;
	v.flush();
	let typed = page(&[word("Reddish ", red), word("plain", d)]);
	c.wait("typed in red", || looks(&t).is_ok_and(|l| l == typed))
		.map_err(|e| format!("{e}: {:?}", looks(&t)))?;
	let xml = saved_xml(&t)?;
	check(!xml.contains(" fi=") && xml.contains("formatManager"), || {
		format!("the edited page mixes two forms: {xml}")
	})?;
	while t.doc.borrow().can_undo() {
		w.activate("undo");
		c.h.pump(50);
	}
	check(t.doc.borrow().save().is_ok_and(|s| s == bytes), || {
		"Undo does not give the file back".into()
	})?;
	// To a new page, whose own second format is another one, and back.
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	let b = v.buffer();
	b.select_range(&b.start_iter(), &b.end_iter());
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.h.pump(100);
	let other = w.new_document();
	other.insert_app(NewApp::Notes);
	c.wait("second Notes page", || other.notes_view().is_some())?;
	let n = other.notes_view().ok_or("notes")?;
	n.view.grab_focus();
	n.toggle("strike");
	c.h.xdotool(&["type", "own"])?;
	c.h.xdotool(&["key", "Return"])?;
	c.h.xdotool(&["key", "ctrl+v"])?;
	let own = word("own", TextFormat { strike: true, ..d });
	let pasted = [&[own, word("¶", d)], &before[..]].concat();
	c.wait("pasted on a new page", || looks(&other).is_ok_and(|l| l == pasted))
		.map_err(|e| format!("{e}: {:?}", looks(&other)))?;
	// The box names no format of the page it came from.
	let xml = saved_xml(&other)?;
	check(
		!xml.contains("fi=") && xml.contains("name=&quot;0el&quot; flags=&quot;8&quot;&gt;"),
		|| xml.clone(),
	)?;
	let b = n.buffer();
	b.select_range(&b.iter_at_offset(0), &b.iter_at_offset(3));
	n.view.grab_focus();
	c.h.xdotool(&["key", "ctrl+c"])?;
	c.h.pump(100);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open + 1)?;
	let v = t.notes_view().ok_or("notes")?;
	v.view.grab_focus();
	let b = v.buffer();
	b.place_cursor(&b.iter_at_offset(9));
	c.h.xdotool(&["key", "ctrl+v"])?;
	let back = page(&[
		word("Red ", red),
		word("plain", d),
		word("own", TextFormat { strike: true, ..d }),
	]);
	c.wait("pasted on the old page", || looks(&t).is_ok_and(|l| l == back))
		.map_err(|e| format!("{e}: {:?}", looks(&t)))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
