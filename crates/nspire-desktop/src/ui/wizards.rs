//! TI's statistics dialogs (`model::wizards`) as modal windows: the stages first when a dialog has any, then its
//! fields. [`ask`] knows nothing of the Calculator, so other applications open the same dialogs and use the command.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::model::wizards::{Choice, Dialog, Kind, Role, choice_value, free_function};

/// TI's message for an empty field that may not stay empty.
pub const EMPTY: &str = "Required field is empty!";

/// The names a dialog offers in its fields' `▸` lists.
#[derive(Debug, Default, Clone)]
pub struct Vars {
	/// Number variables.
	pub numbers: Vec<String>,
	/// List variables.
	pub lists: Vec<String>,
	/// Matrix variables.
	pub matrices: Vec<String>,
	/// Function names for `Save RegEqn to:`.
	pub functions: Vec<String>,
}

impl Vars {
	/// The variables of `tab`'s problem `problem`, by kind, sorted.
	pub fn of(tab: &super::editor::DocTab, problem: usize) -> Self {
		use nspire_doc::sym::VarKind;
		let mut out = Vars::default();
		let vars = tab
			.doc
			.borrow()
			.problem(problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		for v in vars.into_iter().filter(|v| !v.is_hidden()) {
			match v.kind {
				VarKind::Number => out.numbers.push(v.name),
				VarKind::List => out.lists.push(v.name),
				VarKind::Matrix => out.matrices.push(v.name),
				VarKind::Function => out.functions.push(v.name),
				_ => {}
			}
		}
		for names in [&mut out.numbers, &mut out.lists, &mut out.matrices, &mut out.functions] {
			names.sort_by_key(|n| n.to_lowercase());
		}
		out
	}
}

/// Ask TI's dialog `d` over `parent`: its stages, then its fields. Resolves to the command TI enters
/// (`normCdf(-∞,1.96,0,1)`), or `None` when it is cancelled.
pub async fn ask(parent: &gtk::Window, d: &'static Dialog, vars: &Vars) -> Option<String> {
	ask_in(parent, d, vars, None, None).await.map(|(command, _)| command)
}

/// The dialog with Lists & Spreadsheet's `Draw:` row and its unchecked box `draw` (`Plot pdf`, `Shade area`).
/// Resolves to the command and whether the box was checked.
pub async fn ask_draw(parent: &gtk::Window, d: &'static Dialog, vars: &Vars, draw: &str) -> Option<(String, bool)> {
	let (command, rest) = ask_in(parent, d, vars, None, Some(draw)).await?;
	Some((command, rest.first().is_some_and(|v| v == CHECKED)))
}

/// A checked box's value.
pub(super) const CHECKED: &str = "1";

/// The dialog as Lists & Spreadsheet shows it: the data list fields start on the selected `columns` in order
/// (`a[]`, `b[]`) and a last field, `1st Result Column:`, on `result` (`c[]`). Resolves to the command and that
/// field's text.
pub async fn ask_lists(
	parent: &gtk::Window,
	d: &'static Dialog,
	vars: &Vars,
	columns: &[String],
	result: &str,
	draw: Option<&str>,
) -> Option<(String, String, bool)> {
	let (command, rest) = ask_in(parent, d, vars, Some((columns, result)), draw).await?;
	let checked = draw.is_some() && rest.get(1).is_some_and(|v| v == CHECKED);
	Some((command, rest.into_iter().next().unwrap_or_default(), checked))
}

/// The command and the values of the rows after the fields (`1st Result Column:`, `Draw:`).
async fn ask_in(
	parent: &gtk::Window,
	d: &'static Dialog,
	vars: &Vars,
	lists: Option<(&[String], &str)>,
	draw: Option<&str>,
) -> Option<(String, Vec<String>)> {
	let stages = if d.stages.is_empty() {
		Vec::new()
	} else {
		let rows = d
			.stages
			.iter()
			.map(|s| {
				let input = match s.role {
					// TI asks for a count in a spin field, for a method in a choice.
					Role::Count(min, max) => Input::Spin(gtk::SpinButton::with_range(min.into(), max.into(), 1.0)),
					Role::Method(_) => {
						let (labels, values) = s.role.choices().into_iter().unzip();
						Input::Pick(choice(labels, 0), values)
					}
				};
				(s.label.to_owned(), input)
			})
			.collect();
		let values = form(parent, d.title, rows, |_| Ok(())).await?;
		values.iter().map(|v| v.parse().unwrap_or(0)).collect()
	};
	let taken: Vec<String> = [&vars.numbers, &vars.lists, &vars.matrices, &vars.functions]
		.into_iter()
		.flatten()
		.cloned()
		.collect();
	let mut columns = lists.into_iter().flat_map(|l| l.0);
	let mut rows: Vec<(String, Input)> = d
		.shown(&stages)
		.into_iter()
		.map(|f| {
			let input = match f.kind {
				Kind::Choice(c) => {
					// TI starts on the two-sided hypothesis (value 0) where there is one.
					let start = c.iter().position(|x| x.1 == 0).unwrap_or(0);
					let (labels, values) = c.iter().map(|&(l, v): &Choice| (l.to_owned(), v)).unzip();
					Input::Pick(choice(labels, start), values)
				}
				Kind::Note => Input::Note,
				Kind::Value => Input::Text(entry(f.default), vars.numbers.clone()),
				// Frequency and category lists keep their defaults.
				Kind::List => {
					let column = (!f.optional && f.default.is_empty()).then(|| columns.next()).flatten();
					Input::Text(entry(column.map_or(f.default, String::as_str)), vars.lists.clone())
				}
				Kind::Matrix => Input::Text(entry(f.default), vars.matrices.clone()),
				// TI offers the next function name not taken: f1, then f2, …
				Kind::RegEqn => Input::Text(entry(&free_function(&taken)), vars.functions.clone()),
			};
			if let (Input::Text(e, _), true) = (&input, f.hint) {
				e.set_placeholder_text(Some("(optional)"));
			}
			(f.label, input)
		})
		.collect();
	let fields = rows.len();
	if let Some((_, result)) = lists {
		rows.push(("1st Result Column:".into(), Input::Plain(entry(result))));
	}
	if let Some(draw) = draw {
		// TI's box starts unchecked each time (run 8).
		rows.push(("Draw:".into(), Input::Check(gtk::CheckButton::with_label(draw))));
	}
	let check = {
		let stages = stages.clone();
		move |v: &[String]| {
			d.command(&stages, &v[..fields.min(v.len())])
				.map(|_| ())
				.map_err(|field| ("Input Error", format!("{EMPTY}\n{field}")))
		}
	};
	let values = form(parent, d.title, rows, check).await?;
	let command = d.command(&stages, &values[..fields.min(values.len())]).ok()?;
	Some((command, values.get(fields..).unwrap_or_default().to_vec()))
}

/// A field's widget and how to read it.
pub(super) enum Input {
	/// Typed text, with the names its `▸` button offers.
	Text(gtk::Entry, Vec<String>),
	/// Typed text without the button (Lists & Spreadsheet's Sequence, the math wizards' names and values).
	Plain(gtk::Entry),
	/// A count.
	Spin(gtk::SpinButton),
	/// A choice and the values of its items.
	Pick(gtk::DropDown, Vec<i32>),
	/// A line of text without a value.
	Note,
	/// A value shown as text (Sort's `Range:`).
	Shown(gtk::Label),
	/// A check box.
	Check(gtk::CheckButton),
}

impl Input {
	fn value(&self) -> String {
		match self {
			Input::Text(e, _) | Input::Plain(e) => e.text().to_string(),
			Input::Spin(s) => s.value_as_int().to_string(),
			Input::Pick(d, values) => choice_value(values.get(d.selected() as usize).copied().unwrap_or_default()),
			Input::Note => String::new(),
			Input::Shown(l) => l.text().to_string(),
			Input::Check(c) => if c.is_active() { CHECKED } else { "" }.to_owned(),
		}
	}
}

pub(super) fn entry(text: &str) -> gtk::Entry {
	gtk::Entry::builder()
		.text(text)
		.width_chars(16)
		.activates_default(true)
		.build()
}

/// Enter in a number field takes the typed number and presses OK. The field's own property for it needs GTK 4.14.
pub(super) fn activates_default(spin: &gtk::SpinButton) {
	if let Some(text) = spin.delegate().and_downcast::<gtk::Text>() {
		text.set_activates_default(true);
	}
}

pub(super) fn choice(labels: Vec<String>, selected: usize) -> gtk::DropDown {
	let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
	let d = gtk::DropDown::from_strings(&refs);
	d.set_selected(selected as u32);
	d
}

/// An entry with a `▸` button listing `names`; choosing one fills the entry.
pub(super) fn named(entry: &gtk::Entry, names: Vec<String>) -> gtk::Widget {
	// Linked, so the button sits at the field's right edge as TI's does.
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
	row.add_css_class("linked");
	entry.set_hexpand(true);
	row.append(entry);
	let list = gtk::ListBox::new();
	for n in &names {
		list.append(&gtk::Label::builder().label(n).xalign(0.0).build());
	}
	let pop = gtk::Popover::builder().child(&list).build();
	let button = gtk::MenuButton::builder()
		.child(&gtk::Label::new(Some("▸")))
		.popover(&pop)
		.sensitive(!names.is_empty())
		.build();
	let e = entry.downgrade();
	// As in TI, Tab goes from field to field; Alt+Down in the field opens the list.
	if let Some(b) = button.first_child() {
		b.set_focusable(false);
	}
	let keys = super::keypad::controller();
	let b = button.downgrade();
	keys.connect_key_pressed(move |_, key, _, state| match (key, b.upgrade()) {
		(gdk::Key::Down | gdk::Key::KP_Down, Some(b)) if state.contains(gdk::ModifierType::ALT_MASK) => {
			b.popup();
			glib::Propagation::Stop
		}
		_ => glib::Propagation::Proceed,
	});
	entry.add_controller(keys);
	let field = entry.downgrade();
	pop.connect_closed(move |_| {
		if let Some(e) = field.upgrade() {
			e.grab_focus();
		}
	});
	list.connect_row_activated(move |l, r| {
		if let (Some(e), Some(n)) = (e.upgrade(), usize::try_from(r.index()).ok().and_then(|i| names.get(i))) {
			e.set_text(n);
		}
		if let Some(p) = l.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>() {
			p.popdown();
		}
	});
	row.append(&button);
	row.upcast()
}

/// TI's keys on a closed choice or a check box: Enter presses OK, a letter picks the next item that starts with it.
fn form_keys(w: &impl IsA<gtk::Widget>) {
	let keys = super::keypad::controller();
	keys.set_propagation_phase(gtk::PropagationPhase::Capture);
	keys.connect_key_pressed(|keys, key, _, state| {
		if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
			return glib::Propagation::Proceed;
		}
		let Some(w) = keys.widget() else {
			return glib::Propagation::Proceed;
		};
		let choice = w.downcast_ref::<gtk::DropDown>();
		if choice
			.and_then(|d| d.first_child().and_downcast::<gtk::ToggleButton>())
			.is_some_and(|b| b.is_active())
		{
			return glib::Propagation::Proceed;
		}
		if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) {
			// Not `default.activate`: it prefers the focused widget.
			let ok = w.root().and_downcast::<gtk::Window>().and_then(|w| w.default_widget());
			return ok.map_or(glib::Propagation::Proceed, |ok| {
				ok.activate();
				glib::Propagation::Stop
			});
		}
		let letter = key.to_unicode().filter(|c| c.is_alphanumeric());
		let (Some(d), Some(letter)) = (choice, letter) else {
			return glib::Propagation::Proceed;
		};
		let Some(items) = d.model() else {
			return glib::Propagation::Proceed;
		};
		let (n, at) = (items.n_items(), d.selected());
		let next = (1..=n).map(|i| (at + i) % n).find(|&i| {
			let item = items.item(i).and_downcast::<gtk::StringObject>();
			item.and_then(|s| s.string().chars().next())
				.is_some_and(|c| c.to_lowercase().eq(letter.to_lowercase()))
		});
		if let Some(i) = next {
			d.set_selected(i);
		}
		glib::Propagation::Stop
	});
	w.add_controller(keys);
}

/// A modal window of labelled rows with OK and Cancel. OK resolves to the rows' values when `check` passes;
/// otherwise it shows the error box `check` gives (title, text). Cancel, Escape and closing resolve to `None`.
pub(super) async fn form(
	parent: &gtk::Window,
	title: &str,
	rows: Vec<(String, Input)>,
	check: impl Fn(&[String]) -> Result<(), (&'static str, String)> + 'static,
) -> Option<Vec<String>> {
	form_with(parent, title, rows, check, &["OK"]).await.map(|got| got.1)
}

/// [`form`] with other buttons than OK, the last one for Enter. Resolves to the place of the one pressed, too.
pub(super) async fn form_with(
	parent: &gtk::Window,
	title: &str,
	rows: Vec<(String, Input)>,
	check: impl Fn(&[String]) -> Result<(), (&'static str, String)> + 'static,
	accept: &[&str],
) -> Option<(usize, Vec<String>)> {
	let win = gtk::Window::builder()
		.title(title)
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder()
		.row_spacing(6)
		.column_spacing(12)
		.margin_top(18)
		.margin_bottom(12)
		.margin_start(18)
		.margin_end(18)
		.build();
	let mut inputs = Vec::new();
	let mut first: Option<gtk::Widget> = None;
	for (row, (text, input)) in rows.into_iter().enumerate() {
		let row = row as i32;
		let widget: gtk::Widget = match &input {
			Input::Note => {
				let l = gtk::Label::builder()
					.label(&text)
					.xalign(0.0)
					.css_classes(["dim-label"])
					.build();
				grid.attach(&l, 1, row, 1, 1);
				inputs.push(input);
				continue;
			}
			Input::Text(e, names) => named(e, names.clone()),
			Input::Plain(e) => e.clone().upcast(),
			Input::Spin(s) => {
				activates_default(s);
				s.clone().upcast()
			}
			Input::Pick(d, _) => {
				form_keys(d);
				d.clone().upcast()
			}
			Input::Shown(l) => l.clone().upcast(),
			Input::Check(c) => {
				form_keys(c);
				c.clone().upcast()
			}
		};
		widget.set_widget_name(&text);
		let label = gtk::Label::builder()
			.label(&text)
			.xalign(1.0)
			.css_classes(["dim-label"])
			.build();
		grid.attach(&label, 0, row, 1, 1);
		grid.attach(&widget, 1, row, 1, 1);
		first.get_or_insert(widget);
		inputs.push(input);
	}
	let (tx, rx) = async_channel::bounded::<bool>(1);
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_halign(gtk::Align::End);
	bar.set_margin_top(12);
	let cancel = gtk::Button::with_label("Cancel");
	grid.attach(&bar, 0, inputs.len() as i32, 2, 1);
	win.set_child(Some(&grid));
	let values = Rc::new(RefCell::new(None));
	let (inputs, check) = (Rc::new(inputs), Rc::new(check));
	for (i, label) in accept.iter().enumerate() {
		let ok = gtk::Button::with_label(label);
		bar.append(&ok);
		win.set_default_widget(Some(&ok));
		let (v, t, inputs, check) = (values.clone(), tx.clone(), inputs.clone(), check.clone());
		ok.connect_clicked(move |b| {
			let got: Vec<String> = inputs.iter().map(Input::value).collect();
			let Some(win) = b.root().and_downcast::<gtk::Window>() else {
				return;
			};
			match check(&got) {
				Ok(()) => {
					*v.borrow_mut() = Some((i, got));
					let _ = t.try_send(true);
					win.close();
				}
				Err((heading, message)) => {
					glib::spawn_future_local(async move {
						super::dialogs::ask(&win, heading, &message, &["OK"], 0).await;
					});
				}
			}
		});
	}
	bar.append(&cancel);
	let t = tx.clone();
	cancel.connect_clicked(move |b| {
		let _ = t.try_send(false);
		super::dialogs::close_window(b);
	});
	win.connect_close_request(move |_| {
		let _ = tx.try_send(false);
		glib::Propagation::Proceed
	});
	super::dialogs::add_escape(&win);
	win.present();
	if let Some(w) = first {
		w.grab_focus();
	}
	if rx.recv().await.unwrap_or(false) {
		values.take()
	} else {
		None
	}
}
