//! GUI cases for the Documents Toolbox's Utilities tab.

use gtk::prelude::*;
use nspire_doc::NewApp;

use super::{Ctx, calc_keys, check, find_button, find_label, find_named, focus_main, giac, section, texts, type_keys};

/// Math Templates: TI's grid of equal icons, 7 to a row, each field a box that reads at once.
pub fn utilities_math_templates(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	section(c, "Math Templates")?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	let cells: Vec<gtk::Widget> = (0..nspire_math::edit::palette().len())
		.map(|i| find_named(root, &format!("template-{i}")).ok_or_else(|| format!("no template {i}")))
		.collect::<Result<_, _>>()?;
	let bounds = |i: usize| {
		cells[i]
			.compute_bounds(root)
			.map(|b| (b.x().round(), b.y().round(), b.width().round(), b.height().round()))
			.ok_or_else(|| format!("template {i} not shown"))
	};
	let (_, y0, width, height) = bounds(0)?;
	check(width >= 24.0 && height >= 24.0, || format!("cell {width} x {height}"))?;
	for i in 1..cells.len() {
		let (_, _, wi, hi) = bounds(i)?;
		// The FlowBox shares the row's spare pixels out, so widths differ by one.
		check((wi - width).abs() <= 1.0 && hi == height, || {
			format!("template {i} is {wi} x {hi}, the first {width} x {height}")
		})?;
	}
	check(bounds(6)?.1 == y0 && bounds(7)?.1 > y0, || {
		format!("rows: {:?} {:?} {:?}", bounds(0), bounds(6), bounds(7))
	})?;
	c.h.shot("utilities-math-templates.png")?;
	// Cells wider than the Toolbox holds (a larger font or a narrower one elsewhere): still 7 to a row, and the
	// Toolbox widens instead of scrolling sideways.
	let wide = gtk::CssProvider::new();
	wide.load_from_string(".template-grid flowboxchild { padding: 0 20px; }");
	let display = root.display();
	// The Toolbox keeps a width it was pushed to: set it back for the cases after this one.
	let paned = cells[0]
		.ancestor(gtk::Paned::static_type())
		.and_downcast::<gtk::Paned>()
		.ok_or("no Toolbox divider")?;
	let sidebar = paned.position();
	gtk::style_context_add_provider_for_display(&display, &wide, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
	c.h.pump(300);
	let (_, y0, _, _) = bounds(0)?;
	let page = root_scroller(&cells[0])
		.and_downcast::<gtk::ScrolledWindow>()
		.ok_or("no Utilities page")?
		.hadjustment();
	let r = check(
		bounds(6)?.1 == y0 && bounds(7)?.1 > y0 && page.upper() <= page.page_size() + 0.5,
		|| {
			format!(
				"wide cells: rows {:?} {:?} {:?}, page {} of {}",
				bounds(0),
				bounds(6),
				bounds(7),
				page.page_size(),
				page.upper()
			)
		},
	);
	gtk::style_context_remove_provider_for_display(&display, &wide);
	// The divider goes back only once the narrow cells are laid out.
	c.wait("the Toolbox as wide as before", || {
		paned.set_position(sidebar);
		paned.position() == sidebar
	})?;
	r?;
	// dd°mm'ss.ss'' and subscript fill as TI copies them and give TI's results (session U1).
	let v = t.calc_view().ok_or("calculator")?;
	let cas = giac("utilities_math_templates");
	for (n, (i, keys, want, result)) in [
		(11, ["12", "30", "15.5"].as_slice(), "12°30'15.5''", "0.218241"),
		(24, ["a", "1"].as_slice(), "a\u{2081}", "a\u{2081}"),
	]
	.into_iter()
	.enumerate()
	{
		v.entry.set_text("");
		cells[i]
			.downcast_ref::<gtk::FlowBoxChild>()
			.ok_or("not a grid cell")?
			.activate();
		for (k, text) in keys.iter().enumerate() {
			if k > 0 {
				calc_keys(c, &v, &["Tab"])?;
			}
			focus_main(c)?;
			type_keys(c, text)?;
		}
		check(v.entry.text() == want, || v.entry.text())?;
		calc_keys(c, &v, &["Return"])?;
		c.wait("evaluated", || v.rows().len() == n + 1)?;
		check(v.rows()[n].0 == want && (!cas || v.rows()[n].1 == result), || {
			format!("{:?}", v.rows())
		})?;
	}
	c.h.shot("utilities-dms-subscript.png")?;
	// The keypad's template key opens the same icons.
	w.activate("show-keypad");
	let key = |id: &str| w.keypad.key(id).ok_or_else(|| format!("key {id}"));
	key("template")?.emit_clicked();
	let items = w.keypad.popup_items().ok_or("templates popup")?;
	check(items.0.len() == cells.len(), || format!("{items:?}"))?;
	c.h.shot("utilities-keypad-templates.png")?;
	key("esc")?.emit_clicked();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Catalog: TI's wand marks entries with a wizard; the selected entry's syntax shows in the box below, as does
/// the selected template's name.
pub fn utilities_catalog(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	let named = |name: &str| find_named(root, name).ok_or_else(|| format!("no {name}"));
	section(c, "Catalog")?;
	let row = |name: &str| {
		named(name)?
			.downcast::<gtk::ListBoxRow>()
			.map_err(|_| format!("{name} is no row"))
	};
	check(
		find_named(&row("catalog-ANOVA")?.upcast(), "wizard-mark").is_some(),
		|| "ANOVA has no wand".into(),
	)?;
	check(
		find_named(&row("catalog-abs(")?.upcast(), "wizard-mark").is_none(),
		|| "abs( has a wand".into(),
	)?;
	let help = named("catalog-help")?
		.downcast::<gtk::Label>()
		.map_err(|_| "help box")?;
	let list = row("catalog-abs(")?
		.parent()
		.and_downcast::<gtk::ListBox>()
		.ok_or("list")?;
	list.select_row(Some(&row("catalog-ANOVA")?));
	row("catalog-ANOVA")?.grab_focus();
	c.h.pump(200);
	check(help.text().starts_with("ANOVA List1"), || help.text().to_string())?;
	c.h.pump(200);
	// Wizards On (off at first): an entry with a wizard opens its dialog; off, it goes in as text.
	let wizards = named("catalog-wizards")?
		.downcast::<gtk::CheckButton>()
		.map_err(|_| "Wizards On")?;
	check(!wizards.is_active(), || "Wizards On starts checked".into())?;
	wizards.set_active(true);
	row("catalog-normCdf(")?.activate();
	c.h.answer("Normal Cdf", "Cancel")?;
	let v = t.calc_view().ok_or("calculator")?;
	check(v.entry.text().is_empty(), || v.entry.text())?;
	wizards.set_active(false);
	row("catalog-normCdf(")?.activate();
	c.h.pump(200);
	check(v.entry.text().starts_with("normCdf("), || v.entry.text())?;
	v.entry.set_text("");
	c.h.shot("utilities-catalog.png")?;
	// The Toolbox can scroll: its scrollbar covers the right 8 px, the 7th template stays clear of it.
	section(c, "Math Templates")?;
	let pane = root_scroller(&named("template-6")?).ok_or("Toolbox pane")?;
	let right = named("template-6")?
		.compute_bounds(&pane)
		.map(|b| f64::from(b.x() + b.width()))
		.ok_or("template 6 not shown")?;
	check(right <= f64::from(pane.width()) - 8.0, || {
		format!("template 6 ends at {right} in a {} px pane", pane.width())
	})?;
	// Wizards On is one setting for every section.
	let here = named("templates-wizards")?
		.downcast::<gtk::CheckButton>()
		.map_err(|_| "Wizards On")?;
	check(here.is_mapped() && !here.is_active(), || {
		"Wizards On starts checked".into()
	})?;
	here.set_active(true);
	check(wizards.is_active(), || "the Catalog does not follow".into())?;
	wizards.set_active(false);
	check(!here.is_active(), || "Math Templates does not follow".into())?;
	// The Math Templates box names the selected template.
	let grid = named("template-21")?
		.parent()
		.and_downcast::<gtk::FlowBox>()
		.ok_or("grid")?;
	grid.select_child(
		&named("template-21")?
			.downcast::<gtk::FlowBoxChild>()
			.map_err(|_| "cell")?,
	);
	let name = named("templates-help")?
		.downcast::<gtk::Label>()
		.map_err(|_| "templates box")?
		.text();
	check(name == "definite integral", || name.to_string())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Symbols: TI's grid of characters, 7 to a row, each drawn by a real glyph when a font has it, else named by its
/// code in a tooltip; a double-click inserts it.
pub fn utilities_symbols(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	section(c, "Symbols")?;
	let n = nspire_desktop::model::symbols::SYMBOLS.chars().count();
	let cells: Vec<gtk::FlowBoxChild> = (0..n)
		.map(|i| {
			find_named(root, &format!("symbol-{i}"))
				.and_downcast::<gtk::FlowBoxChild>()
				.ok_or_else(|| format!("no symbol {i}"))
		})
		.collect::<Result<_, _>>()?;
	for (i, cell) in cells.iter().enumerate() {
		let label = cell.child().and_downcast::<gtk::Label>().ok_or("cell label")?;
		let text = label.text();
		if label.layout().unknown_glyphs_count() == 0 {
			continue;
		}
		// The machine's fonts decide which glyphs exist; when fontconfig knows a font for it, it must be drawn.
		let font = text.chars().all(|ch| {
			std::process::Command::new("fc-list")
				.arg(format!(":charset={:x}", u32::from(ch)))
				.output()
				.is_ok_and(|o| !o.stdout.is_empty())
		});
		check(!font, || format!("symbol {i} {text:?} has a font but no glyph"))?;
		let tip = cell.tooltip_text().unwrap_or_default();
		check(
			tip.contains(&format!("U+{:04X}", u32::from(text.chars().next().unwrap_or(' ')))),
			|| format!("symbol {i} {text:?} has no glyph and no code in its tooltip: {tip:?}"),
		)?;
	}
	let y = |i: usize| cells[i].compute_bounds(root).map(|b| b.y().round());
	check(y(0) == y(6) && y(7) > y(0), || {
		format!("rows {:?} {:?} {:?}", y(0), y(6), y(7))
	})?;
	c.h.shot("utilities-symbols.png")?;
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.set_text("");
	focus_main(c)?;
	cells[0].activate();
	type_keys(c, "2")?;
	check(v.entry.text() == "π2", || v.entry.text())?;
	// What ours inserts (TI's inserts were not recorded): an opening bracket comes with its pair.
	let symbols = nspire_desktop::model::symbols::SYMBOLS;
	for (ch, want) in [('(', "()"), ('/', "/"), ('√', "√")] {
		v.entry.set_text("");
		let i = symbols.chars().position(|c| c == ch).ok_or("symbol")?;
		cells[i].activate();
		check(v.entry.text() == want, || format!("{ch} inserts {:?}", v.entry.text()))?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// The accordion: one section is open at a time and takes the height left, the bars above it stand at the top and
/// those below it at the bottom; a click on the open one's bar leaves it open. Without a document, TI's line.
pub fn utilities_accordion(c: &Ctx) -> Result<(), String> {
	const TITLES: [&str; 6] = [
		"Math Templates",
		"Symbols",
		"Catalog",
		"Math Operators",
		"Unit Conversions",
		"Libraries",
	];
	let w = &c.w;
	let open = w.document_titles().len();
	w.show_toolbox("utilities");
	let root = w.win.upcast_ref::<gtk::Widget>();
	let line = find_named(root, "utilities-none").ok_or("no line")?;
	check(texts(&line) == ["Open a document to enable this view."], || {
		format!("{:?}", texts(&line))
	})?;
	check(line.is_mapped() == (open == 0), || {
		format!("the line shows with {open} documents: {}", line.is_mapped())
	})?;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let mut bars = Vec::new();
	for title in TITLES {
		bars.push(section(c, title)?);
	}
	let pane = root_scroller(bars[0].upcast_ref()).ok_or("no pane")?;
	for (i, title) in TITLES.iter().enumerate().rev() {
		bars[i].set_expanded(true);
		c.h.pump(200);
		let states: Vec<bool> = bars.iter().map(gtk::Expander::is_expanded).collect();
		check(states.iter().enumerate().all(|(j, &e)| e == (i == j)), || {
			format!("{title} opened: {states:?}")
		})?;
		let last = bars[5].compute_bounds(&pane).ok_or("last bar not shown")?;
		let gap = f64::from(pane.height()) - f64::from(last.y() + last.height());
		check(gap.abs() <= 2.0, || {
			format!("{title} open: {gap} px between the last bar and the pane's end")
		})?;
	}
	c.h.shot("utilities-accordion.png")?;
	bars[0].set_expanded(false);
	c.h.pump(200);
	check(bars[0].is_expanded(), || "the open section closed".into())?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	c.wait("the line again", || line.is_mapped() == (open == 0))
}

/// Math Operators and Unit Conversions: TI's categories open and close, all closed at first; Unit Conversions
/// has TI's two buttons above its list.
pub fn utilities_categories(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	section(c, "Math Operators")?;
	let row = |name: &str| {
		find_named(root, name)
			.and_downcast::<gtk::ListBoxRow>()
			.ok_or_else(|| format!("no {name} row"))
	};
	let heading = |text: &str| {
		find_label(root, text)
			.and_then(|l| l.ancestor(gtk::ListBoxRow::static_type()))
			.and_downcast::<gtk::ListBoxRow>()
			.ok_or_else(|| format!("no {text} category"))
	};
	let lcm = row("math-Least Common Multiple")?;
	check(
		!lcm.is_child_visible() && !heading("Fraction Tools")?.is_child_visible(),
		|| "Number is open at first".into(),
	)?;
	// One real click opens a category, as in TI; a double-click opens it too, not open and shut.
	let click = |text: &str, n: &str| -> Result<(), String> {
		let target: gtk::Widget = heading(text)?.upcast();
		// The rows get their place, and the pane its scroll, some frames after the bars open (later under load): a
		// click at a stale place hit the Document Tools tab. Click once the heading is under its place, still for
		// 200 ms.
		let (mut at, mut last, mut since) = (None, None, std::time::Instant::now());
		c.wait(&format!("{text} on screen"), || {
			let pt = target
				.compute_point(&w.win, &gtk::graphene::Point::new(20.0, 6.0))
				.filter(|pt| {
					w.win
						.pick(f64::from(pt.x()), f64::from(pt.y()), gtk::PickFlags::DEFAULT)
						.is_some_and(|p| p == target || p.is_ancestor(&target))
				})
				.map(|pt| (pt.x().round() as i32, pt.y().round() as i32));
			if pt.is_none() {
				// Off screen in a short window (CI's, other fonts): scroll its list, then the pane, as a user would.
				let mut up = target.parent();
				while let Some(p) = up {
					if let Some(v) = p.downcast_ref::<gtk::Viewport>() {
						v.scroll_to(&target, None);
					}
					up = p.parent();
				}
			}
			if pt != last {
				(last, since) = (pt, std::time::Instant::now());
			}
			at = pt.filter(|_| since.elapsed().as_millis() >= 200);
			at.is_some()
		})?;
		let (x, y) = at.ok_or("heading position")?;
		c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string(), "click", "--repeat", n, "1"])?;
		c.h.pump(300);
		Ok(())
	};
	click("Number", "1")?;
	let fraction = heading("Fraction Tools")?;
	c.wait("one click opens Number", || {
		lcm.is_child_visible() && fraction.is_child_visible()
	})?;
	check(!row("math-Proper Fraction")?.is_child_visible(), || {
		"Fraction Tools is open".into()
	})?;
	click("Fraction Tools", "2")?;
	let proper = row("math-Proper Fraction")?;
	c.wait("a double-click opens Fraction Tools", || proper.is_child_visible())?;
	c.h.pump(300);
	check(proper.is_child_visible(), || {
		"a double-click opened Fraction Tools and shut it".into()
	})?;
	heading("Number")?.activate();
	c.h.pump(100);
	check(!lcm.is_child_visible(), || "Number did not close".into())?;
	section(c, "Unit Conversions")?;
	heading("Constants")?.activate();
	c.h.pump(100);
	check(row("_c")?.is_child_visible() && !row("_m")?.is_child_visible(), || {
		"Constants only".into()
	})?;
	let open_button = find_named(root, "units-Conversion Assistant").ok_or("Open button")?;
	let insert = find_named(root, "units-Conversion Symbol (▶)")
		.and_downcast::<gtk::Button>()
		.ok_or("Insert button")?;
	c.h.shot("utilities-categories.png")?;
	let v = t.calc_view().ok_or("calculator")?;
	v.entry.set_text("");
	focus_main(c)?;
	insert.emit_clicked();
	check(v.entry.text() == "▶", || v.entry.text())?;
	// The Conversion Assistant (TI, session u5): Length, m to µm; OK puts `Ans _m▶_µm` on an empty line.
	v.entry.set_text("");
	open_button
		.downcast::<gtk::Button>()
		.map_err(|_| "Open is no button")?
		.emit_clicked();
	let (dlg, text) = c.h.dialog("Unit Conversion Assistant", 10)?;
	check(text.contains("Category:") && text.contains("To:"), || text.clone())?;
	let pick = |name: &str| {
		find_named(dlg.upcast_ref(), name)
			.and_downcast::<gtk::DropDown>()
			.ok_or_else(|| format!("no {name}"))
	};
	let selected = |d: &gtk::DropDown| {
		d.selected_item()
			.and_downcast::<gtk::StringObject>()
			.map(|s| s.string().to_string())
			.unwrap_or_default()
	};
	let (category, to) = (pick("Category:")?, pick("To:")?);
	check(selected(&category) == "Length" && selected(&to) == "m (meter)", || {
		format!("{} / {}", selected(&category), selected(&to))
	})?;
	let names = to.model().ok_or("To list")?;
	let micron = (0..names.n_items())
		.find(|&i| {
			names
				.item(i)
				.and_downcast::<gtk::StringObject>()
				.is_some_and(|s| s.string() == "µm (micron)")
		})
		.ok_or("no µm")?;
	to.set_selected(micron);
	c.h.shot("utilities-conversion-assistant.png")?;
	find_button(dlg.upcast_ref(), "OK").ok_or("no OK")?.emit_clicked();
	c.wait("conversion inserted", || v.entry.text() == "Ans _m▶_µm")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// How much a widget draws: the sum of its pixels' alpha (its background is clear, so this is its ink).
fn ink(w: &gtk::Widget) -> Result<u64, String> {
	let paintable = gtk::WidgetPaintable::new(Some(w));
	let snapshot = gtk::Snapshot::new();
	paintable.snapshot(&snapshot, f64::from(w.width()), f64::from(w.height()));
	let node = snapshot.to_node().ok_or("nothing drawn")?;
	let renderer = w.native().and_then(|n| n.renderer()).ok_or("no renderer")?;
	let mut d = gtk::gdk::TextureDownloader::new(&renderer.render_texture(&node, None));
	d.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
	let (bytes, _) = d.download_bytes();
	Ok(bytes.iter().skip(3).step_by(4).map(|&a| u64::from(a)).sum())
}

/// The outermost scrolled pane around `w`.
fn root_scroller(w: &gtk::Widget) -> Option<gtk::Widget> {
	let mut found = None;
	let mut p = w.parent();
	while let Some(x) = p {
		if x.is::<gtk::ScrolledWindow>() {
			found = Some(x.clone());
		}
		p = x.parent();
	}
	found
}

/// The template icon in `w` (it or a descendant).
fn icon_in(w: &gtk::Widget) -> Option<gtk::Widget> {
	if w.has_css_class("template-icon") {
		return Some(w.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		if let Some(i) = icon_in(&ch) {
			return Some(i);
		}
		c = ch.next_sibling();
	}
	None
}

/// Preferences ▸ Math Templates fields switches TI's heavy boxes and the earlier faint outlines both ways, at
/// once, in the Utilities grid and in the keypad's Templates popup.
pub fn utilities_template_fields(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	section(c, "Math Templates")?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	let cell = find_named(root, "template-0")
		.and_then(|c| c.downcast::<gtk::FlowBoxChild>().ok())
		.and_then(|c| c.child())
		.ok_or("template 0")?;
	let grid_ti = ink(&cell)?;
	w.activate("preferences");
	let (prefs, _) = c.h.dialog("Preferences", 5)?;
	let fields = find_named(prefs.upcast_ref(), "template-fields")
		.and_downcast::<gtk::DropDown>()
		.ok_or("Math Templates fields setting")?;
	check(fields.selected() == 0, || "TI's boxes are not the default".into())?;
	fields.set_selected(1);
	c.h.pump(200);
	let grid_faint = ink(&cell)?;
	check(grid_faint * 4 < grid_ti * 3, || {
		format!("grid ink: TI {grid_ti}, faint {grid_faint}")
	})?;
	c.h.shot("utilities-template-fields-faint.png")?;
	// The keypad's Templates popup follows the setting while it is open.
	w.activate("show-keypad");
	let key = |id: &str| w.keypad.key(id).ok_or_else(|| format!("key {id}"));
	key("template")?.emit_clicked();
	c.h.pump(300);
	let popup = w
		.keypad
		.popup_entry(0)
		.and_then(|e| icon_in(&e))
		.ok_or("popup entry 0")?;
	let popup_faint = ink(&popup)?;
	fields.set_selected(0);
	c.h.pump(200);
	let popup_ti = ink(&popup)?;
	check(popup_faint * 4 < popup_ti * 3, || {
		format!("popup ink: TI {popup_ti}, faint {popup_faint}")
	})?;
	key("esc")?.emit_clicked();
	w.show_toolbox("utilities");
	c.h.pump(200);
	check(ink(&cell)? == grid_ti, || "TI's boxes did not come back".into())?;
	prefs.close();
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Libraries: `Refresh Libraries`, then one closed category per library in MyLib with its `LibPub` objects by name;
/// a double-click inserts `library\name()` as TI does (session u4), the box shows the object's help.
pub fn utilities_libraries(c: &Ctx) -> Result<(), String> {
	use nspire_doc::sym::{FLAG_LIB_PRIVATE, FLAG_LIB_PUBLIC, VarKind, Variable};
	use nspire_doc::{Document, Edit};
	let w = &c.w;
	let open = w.document_titles().len();
	let mut lib = Document::new(NewApp::Calculator);
	for (name, flags) in [("sq", FLAG_LIB_PUBLIC), ("hidden", FLAG_LIB_PRIVATE)] {
		let variable = Variable {
			flags,
			params: Some("x".into()),
			..Variable::new(name, VarKind::Function, "x*x")
		};
		lib.apply(Edit::SetVariable { problem: 0, variable })
			.map_err(|e| e.to_string())?;
	}
	// Only inside the harness's scratch home, never a real MyLib folder.
	let dir = nspire_desktop::libraries::folder();
	check(
		dir.starts_with(&c.h.home) && std::env::var_os("NSPIRE_GUI_CHILD").is_some(),
		|| format!("{} is outside the scratch home", dir.display()),
	)?;
	let file = dir.join("zzlibpane.tns");
	check(!file.exists(), || format!("{} exists", file.display()))?;
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	std::fs::write(&file, lib.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	// An earlier case may have left the section open: open it afresh, which reads the folder.
	section(c, "Math Templates")?;
	section(c, "Libraries")?;
	let row = |name: &str| {
		find_named(root, name)
			.and_downcast::<gtk::ListBoxRow>()
			.ok_or_else(|| format!("no row {name}"))
	};
	check(find_named(root, "libs-hidden").is_none(), || "LibPriv listed".into())?;
	// Current Problem comes first, closed; opened, TI's grey line for a problem without LibPub objects (session Y).
	let none = row("libs-No public library variables defined")?;
	check(!none.is_child_visible(), || "Current Problem open at first".into())?;
	let current = find_label(root, "Current Problem")
		.and_then(|l| l.ancestor(gtk::ListBoxRow::static_type()))
		.and_downcast::<gtk::ListBoxRow>()
		.ok_or("Current Problem row")?;
	check(current.index() == 0, || {
		format!("Current Problem at {}", current.index())
	})?;
	current.activate();
	c.h.pump(200);
	check(none.is_child_visible() && !none.is_selectable(), || {
		"no grey line".into()
	})?;
	c.h.shot("utilities-current-problem.png")?;
	let sq = row("libs-sq")?;
	check(!sq.is_child_visible(), || "library open at first".into())?;
	find_label(root, "zzlibpane")
		.and_then(|l| l.ancestor(gtk::ListBoxRow::static_type()))
		.and_downcast::<gtk::ListBoxRow>()
		.ok_or("library row")?
		.activate();
	c.h.pump(200);
	check(sq.is_child_visible(), || "library did not open".into())?;
	let list = sq.parent().and_downcast::<gtk::ListBox>().ok_or("list")?;
	list.select_row(Some(&sq));
	c.h.pump(100);
	let help = find_named(root, "libs-help")
		.and_downcast::<gtk::Label>()
		.ok_or("help box")?
		.text();
	check(help == "sq(x)", || help.to_string())?;
	c.h.shot("utilities-libraries.png")?;
	sq.activate();
	c.h.pump(200);
	let v = t.calc_view().ok_or("calculator")?;
	check(v.entry.text() == "zzlibpane\\sq()", || v.entry.text())?;
	// Refresh Libraries reads the folder again: the removed library goes.
	std::fs::remove_file(&file).map_err(|e| e.to_string())?;
	find_named(root, "libs-refresh")
		.and_downcast::<gtk::Button>()
		.ok_or("Refresh Libraries")?
		.emit_clicked();
	c.h.pump(200);
	check(find_named(root, "libs-sq").is_none(), || "library still listed".into())?;
	// A LibPub object of the problem itself is listed by name in place of the grey line.
	let variable = Variable {
		flags: FLAG_LIB_PUBLIC,
		params: Some("x".into()),
		..Variable::new("cube", VarKind::Function, "x^3")
	};
	check(t.apply(Edit::SetVariable { problem: 0, variable }), || {
		"cube not stored".into()
	})?;
	section(c, "Math Templates")?;
	section(c, "Libraries")?;
	check(row("libs-cube").is_ok(), || "cube not listed".into())?;
	check(row("libs-No public library variables defined").is_err(), || {
		"grey line beside cube".into()
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
