//! Cases of the `qa` review: defects found by walking the screens in a dark theme with a user gtk.css.

use super::*;

/// TI's math-font characters (U+F000 to U+F0FF) have no glyph in ordinary fonts; a symbol font draws them as
/// arrows or icons.
fn ti_private(s: &str) -> bool {
	s.chars().any(|c| ('\u{F000}'..='\u{F0FF}').contains(&c))
}

/// The Catalog, Math Operators, Document Tools and the keypad's popups show ℯ, 𝒊, ᴇ and TI's other characters
/// in Unicode; a Notes result sits level with its input; a Python snippet's empty fields stay readable.
pub fn ti_characters(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::Calculator);
	c.wait("Calculator", || t.calc_view().is_some())?;
	let root = w.win.upcast_ref::<gtk::Widget>();
	for title in ["Catalog", "Unit Conversions", "Math Operators"] {
		section(c, title)?;
		let raw: Vec<String> = texts(root).into_iter().filter(|s| ti_private(s)).collect();
		check(raw.is_empty(), || {
			format!("{title} labels with TI's private characters: {raw:?}")
		})?;
	}
	c.h.shot("qa-01-math-operators.png")?;

	w.activate("show-keypad");
	c.wait("keypad tab", || w.toolbox_page().as_deref() == Some("keypad"))?;
	let kp = &w.keypad;
	kp.key("pipopup").ok_or("key π▸")?.emit_clicked();
	let (items, _) = kp.popup_items().ok_or("π popup")?;
	let shown: Vec<String> = (0..items.len())
		.filter_map(|i| kp.popup_entry(i))
		.flat_map(|e| texts(&e))
		.collect();
	check(
		shown.len() == items.len() && !shown.iter().any(|s| ti_private(s)),
		|| format!("π popup shows {shown:?}"),
	)?;
	c.h.shot("qa-02-keypad-pi.png")?;
	c.h.xdotool(&["key", "Escape"])?;
	// The prompt opens with its default button focused, not with its message selected.
	w.activate("close-document");
	let (prompt, _) = c.h.dialog("Save Document", 20)?;
	let focus = gtk::prelude::GtkWindowExt::focus(&prompt);
	check(focus.is_some_and(|f| f.is::<gtk::Button>()), || {
		"the prompt's focus is not a button".into()
	})?;
	c.h.shot("qa-02b-save-prompt.png")?;
	drop(prompt);
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	let t = w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	let v = t.notes_view().ok_or("notes")?;
	w.activate("notes-math-box");
	let m = v.math_boxes().pop().ok_or("no math box")?;
	m.set_text("2/3+1");
	text_behind(&v);
	focus_main(c)?;
	c.h.xdotool(&["key", "Return"])?;
	c.wait("result", || !v.results().is_empty())?;
	c.h.pump(200);
	let m = v.math_boxes().into_iter().next().ok_or("no math box")?;
	let parent = m.parent().ok_or("math box frame")?;
	let result = m.next_sibling().ok_or("result area")?;
	let mid = |w: &gtk::Widget| w.compute_bounds(&parent).map(|b| b.y() + b.height() / 2.0);
	let (a, b) = (
		mid(m.upcast_ref()).ok_or("input bounds")?,
		mid(&result).ok_or("result bounds")?,
	);
	check((a - b).abs() <= 2.0, || format!("input centre {a}, result centre {b}"))?;
	c.h.shot("qa-03-notes-result.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;

	let t = w.new_document();
	t.insert_app(NewApp::PythonEditor {
		name: "fields".into(),
		source: String::new(),
	});
	let p = t.python_view().ok_or("python")?;
	activate_with(c, "python-menu", "for \u{E008} in range(\u{E003}):\r@\u{E001}")?;
	check(p.source().contains('\u{E008}'), || format!("{:?}", p.source()))?;
	c.h.pump(200);
	c.h.shot("qa-04-python-fields.png")?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

#[path = "../../../nspire-doc/tests/mutate/mod.rs"]
mod mutate;

/// Damaged documents (their XML broken on purpose, also inside a Notes page's math) open with TI's error or show
/// every page; the app never panics on them.
pub fn hostile_documents(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let seed = mutate::seed();
	let dir = c.h.home.join("hostile");
	std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
	// xorshift: the same documents every run.
	let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
	let mut next = move || {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		x as usize
	};
	let refused = || c.h.window("Error").is_some();
	let (mut shown, mut errors) = (0, 0);
	for n in 0..48 {
		let ops: Vec<(u8, usize, usize)> = (0..1 + next() % 4).map(|_| (next() as u8, next(), next())).collect();
		let Some(data) = mutate::damaged(&seed, next(), &ops) else {
			continue;
		};
		let path = dir.join(format!("hostile-{n}.tns"));
		std::fs::write(&path, &data).map_err(|e| e.to_string())?;
		w.open_computer_document(path);
		c.wait("opened or refused", || w.document_titles().len() > open || refused())?;
		if refused() {
			errors += 1;
			c.h.answer("Error", "OK")?;
			continue;
		}
		shown += 1;
		for _ in 0..8 {
			w.activate("next-page");
			c.h.pump(20);
		}
		w.activate("close-document");
		c.h.pump(50);
		// Views do not edit; a prompt here is a defect of its own.
		check(c.h.window("Save Document").is_none(), || {
			format!("hostile-{n} asks to save")
		})?;
		c.wait("closed", || w.document_titles().len() == open)?;
	}
	check(shown >= 20 && errors >= 1, || {
		format!("{shown} shown, {errors} refused")
	})?;
	// A file larger than any document is refused without reading it whole (sparse: no disk used).
	let huge = dir.join("huge.tns");
	std::fs::File::create(&huge)
		.and_then(|f| f.set_len(1 << 32))
		.map_err(|e| e.to_string())?;
	w.open_computer_document(huge);
	let said = c.h.answer("Error", "OK")?;
	check(said.contains("larger than any"), || format!("the error says {said:?}"))
}

/// The Shell takes a block line by line, as a Python REPL: a line ending in `:` opens it, `...` prompts for the
/// next line with its indent, an empty line runs it. A snippet of several lines puts each line on its own prompt.
pub fn shell_blocks(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let t = w.new_document();
	t.insert_app(NewApp::PythonShell);
	c.wait("Shell page", || !t.shell_views().is_empty())?;
	let shell = t.shell_views().first().cloned().ok_or("shell")?;
	let state = |text: &str, sel: Option<(i32, i32)>, prompt: &str| {
		check(
			shell.entry.text() == text
				&& (sel.is_none() || shell.entry.selection_bounds() == sel)
				&& shell.prompt.text() == prompt,
			|| {
				format!(
					"{:?} {:?} {:?}, want {text:?} {sel:?} {prompt:?}",
					shell.entry.text(),
					shell.entry.selection_bounds(),
					shell.prompt.text()
				)
			},
		)
	};
	let enter = |text: &str| {
		shell.entry.set_text(text);
		shell.entry.emit_activate();
	};
	// Built-ins ▸ Control ▸ if..else..: one line at a time, each line's first field selected.
	activate_with(c, "python-menu", "if \u{E000}:\r@\u{E001}\relse:\r@\u{E001}")?;
	state("if \u{E000}:", Some((3, 4)), ">>>")?;
	enter("if 0:");
	state("  \u{E001}", Some((2, 3)), "...")?;
	enter("  a = 1");
	state("else:", None, "...")?;
	enter("else:");
	state("  \u{E001}", Some((2, 3)), "...")?;
	enter("  a = 6 * 7");
	state("  ", None, "...")?;
	enter("");
	state("", None, ">>>")?;
	c.h.wait("block ran", 20, || !t.python.running() && t.python.globals() == ["a"])?;
	enter("a");
	c.h.wait("a", 20, || {
		!t.python.running() && t.python.transcript().ends_with(">>>a\n42\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	check(
		t.python
			.transcript()
			.starts_with(">>>if 0:\n...  a = 1\n...else:\n...  a = 6 * 7\n...\n"),
		|| t.python.transcript(),
	)?;
	// Typed by hand, a for loop, and a string over several lines (an empty line inside it does not run it).
	enter("for i in range(2):");
	state("  ", None, "...")?;
	enter("  print(i * 5)");
	c.h.pump(100);
	c.h.shot("qa-05-shell-block.png")?;
	enter("");
	c.h.wait("loop ran", 20, || {
		!t.python.running() && t.python.transcript().ends_with("...\n0\n5\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	enter("s = \"\"\"x");
	enter("");
	enter("y\"\"\"");
	enter("");
	c.h.wait("string block ran", 20, || {
		!t.python.running() && t.python.globals().iter().any(|g| g == "s")
	})?;
	enter("len(s)");
	c.h.wait("len", 20, || {
		!t.python.running() && t.python.transcript().ends_with("4\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	// ti_system.eval_function takes a function name only, not an expression to splice in.
	enter("from ti_system import *");
	c.h.wait("import", 20, || !t.python.running())?;
	enter("print(eval_function('abs', -3))");
	c.h.wait("eval_function", 20, || {
		!t.python.running() && t.python.transcript().ends_with("3.0\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	for line in [
		"try:",
		"  eval_function('abs(-3)+abs', -3)",
		"except Exception:",
		"  print('refused')",
		"",
	] {
		enter(line);
	}
	c.h.wait("expression refused", 20, || {
		t.python.transcript().ends_with("refused\n")
	})
	.map_err(|e| format!("{e}: {:?}", t.python.transcript()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}

/// Every application's page fits the smallest window GTK allows, and that window fits a 1366×768 laptop screen
/// less its panel. At 4K, run with `NSPIRE_GUI_SCREEN=3840x2160 GDK_SCALE=2`. Shots: qa-06-small-*, qa-06-large-*.
pub fn window_sizes(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let before = (w.win.default_width(), w.win.default_height());
	let screen = WidgetExt::display(&w.win)
		.monitors()
		.item(0)
		.and_downcast::<gtk::gdk::Monitor>()
		.map(|m| m.geometry())
		.ok_or("monitor")?;
	let t = w.new_document();
	let apps = [
		("calculator", NewApp::Calculator),
		("notes", NewApp::Notes),
		("graphs", NewApp::Graphs),
		("lists", NewApp::Lists),
		(
			"python",
			NewApp::PythonEditor {
				name: "sizes.py".into(),
				source: "print(1)\n".into(),
			},
		),
	];
	for (name, app) in apps {
		t.insert_app(app);
		w.win.set_default_size(1, 1);
		c.h.pump(400);
		let (mw, mh) = (w.win.width(), w.win.height());
		eprintln!("qa_window_sizes: smallest window with {name}: {mw}×{mh}");
		c.h.shot(&format!("qa-06-small-{name}.png"))?;
		check(mw <= 1366 && mh <= 720, || {
			format!("{name}: the smallest window is {mw}×{mh}")
		})?;
		w.win.set_default_size(screen.width(), screen.height());
		c.h.pump(400);
		c.h.shot(&format!("qa-06-large-{name}.png"))?;
	}
	w.win.set_default_size(before.0, before.1);
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
