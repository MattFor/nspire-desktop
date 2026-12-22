//! Calculator ▸ Finance ▸ Finance Solver...: TI's in-page dialog as a modal window over the document (ui-reference
//! 12.10). Enter in `N:`, `I(%):`, `PV:`, `Pmt:` or `FV:` calculates that field and stores all eight values in the
//! problem's `tvm.*` variables as one undo step; Escape closes it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use super::editor::DocTab;
use crate::model::finance::{self, FIELDS};
use crate::model::mathwiz::NUMERIC;

/// The field widgets: five entries, two spin buttons and the END / BEGIN choice.
struct Fields {
	entries: Vec<gtk::Entry>,
	spins: [gtk::SpinButton; 2],
	pmt_at: gtk::DropDown,
	labels: Vec<gtk::Label>,
	status: gtk::Label,
	/// The last solved field: its index, full value and the shorter form shown once the focus leaves it.
	solved: RefCell<Option<(usize, String, String)>>,
	/// Set while the dialog writes a field, so the status does not switch to `Edit …`.
	filling: Cell<bool>,
}

impl Fields {
	/// The values as stored: typed text, the solved field at full precision.
	fn values(&self) -> [String; 8] {
		let mut v = finance::defaults();
		let solved = self.solved.borrow();
		for (i, e) in self.entries.iter().enumerate() {
			let text = e.text().to_string();
			v[i] = match solved.as_ref() {
				Some((s, full, short)) if *s == i && (text == *full || text == *short) => full.clone(),
				_ => text,
			};
		}
		v[5] = self.spins[0].value_as_int().to_string();
		v[6] = self.spins[1].value_as_int().to_string();
		v[7] = self.pmt_at.selected().to_string();
		v
	}

	/// Always two lines: a dialog that changes its height is moved by the window manager.
	fn say(&self, text: &str) {
		let second = if text.contains('\n') { "" } else { "\n" };
		self.status.set_label(&format!("{text}{second}"));
	}

	fn set_text(&self, entry: &gtk::Entry, text: &str) {
		self.filling.set(true);
		entry.set_text(text);
		self.filling.set(false);
	}
}

/// Say what is wrong, then give the keyboard back to `entry` with its text selected.
fn refuse(entry: &gtk::Entry, message: &'static str) {
	let Some(win) = entry.root().and_downcast::<gtk::Window>() else {
		return;
	};
	let entry = entry.downgrade();
	glib::spawn_future_local(async move {
		super::dialogs::error(&win, message).await;
		if let Some(e) = entry.upgrade() {
			e.grab_focus();
		}
	});
}

/// Open the Finance Solver for the active page's problem, showing the values stored there.
pub fn show(tab: &DocTab) -> Option<gtk::Window> {
	let w = tab.window()?;
	let pane = tab.active_pane();
	let stored = finance::from_variables(&tab.doc.borrow().problem(pane.problem).ok()?.variables());
	let dlg = gtk::Window::builder()
		.title("Finance Solver")
		.transient_for(&w.win)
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
	let labels: Vec<gtk::Label> = FIELDS
		.iter()
		.enumerate()
		.map(|(row, f)| {
			let l = gtk::Label::builder()
				.label(f.label)
				.xalign(1.0)
				// Room for the bold and framed look after a solve.
				.width_chars(8)
				.css_classes(["dim-label"])
				.build();
			grid.attach(&l, 0, row as i32, 1, 1);
			l
		})
		.collect();
	let entries: Vec<gtk::Entry> = (0..5)
		.map(|i| {
			let e = gtk::Entry::builder().text(&stored[i]).width_chars(18).build();
			e.set_widget_name(FIELDS[i].variable);
			grid.attach(&e, 1, i as i32, 1, 1);
			e
		})
		.collect();
	let spins = [5, 6].map(|i| {
		let s = gtk::SpinButton::with_range(1.0, 999.0, 1.0);
		s.set_value(finance::number(&stored[i]).unwrap_or(1.0));
		s.set_widget_name(FIELDS[i].variable);
		s.set_alignment(0.5);
		grid.attach(&s, 1, i as i32, 1, 1);
		s
	});
	let pmt_at = gtk::DropDown::from_strings(&["END", "BEGIN"]);
	pmt_at.set_selected(u32::from(stored[7].trim() == "1"));
	pmt_at.set_widget_name(FIELDS[7].variable);
	grid.attach(&pmt_at, 1, 7, 1, 1);
	grid.attach(&gtk::Separator::new(gtk::Orientation::Horizontal), 0, 8, 2, 1);
	let status = gtk::Label::builder()
		.justify(gtk::Justification::Center)
		.halign(gtk::Align::Center)
		.width_chars(36)
		.build();
	status.set_widget_name("finance-status");
	grid.attach(&status, 0, 9, 2, 1);
	dlg.set_child(Some(&grid));
	let f = Rc::new(Fields {
		entries,
		spins,
		pmt_at,
		labels,
		status,
		solved: RefCell::new(None),
		filling: Cell::new(false),
	});
	let widgets: Vec<gtk::Widget> = f
		.entries
		.iter()
		.map(|e| e.clone().upcast())
		.chain(f.spins.iter().map(|s| s.clone().upcast()))
		.chain(std::iter::once(f.pmt_at.clone().upcast()))
		.collect();
	for (i, widget) in widgets.iter().enumerate() {
		let focus = gtk::EventControllerFocus::new();
		// Weak: the fields hold these entries, so a strong Rc in their handlers would keep them all alive.
		let fs = Rc::downgrade(&f);
		focus.connect_enter(move |_| {
			let Some(fs) = fs.upgrade() else { return };
			let line = FIELDS[i].status;
			if i < 5 {
				fs.say(&format!("Press ENTER to calculate\n{line}"));
			} else {
				fs.say(line);
			}
		});
		let fs = Rc::downgrade(&f);
		focus.connect_leave(move |_| {
			let Some(fs) = fs.upgrade() else { return };
			// TI shows the solved value shorter once the field is left.
			if let Some((s, full, short)) = fs.solved.borrow().as_ref()
				&& *s == i
				&& fs.entries[i].text() == *full
			{
				fs.set_text(&fs.entries[i], short);
			}
			let Some(e) = fs.entries.get(i).filter(|e| finance::number(&e.text()).is_none()) else {
				return;
			};
			// Not when the dialog closes or another window gets the keyboard: the field has it still then.
			let e = e.downgrade();
			glib::idle_add_local_once(move || {
				if let Some(e) = e.upgrade()
					&& e.is_mapped()
					&& e.focus_child().is_none()
				{
					refuse(&e, NUMERIC);
				}
			});
		});
		widget.add_controller(focus);
	}
	for (i, e) in f.entries.iter().enumerate() {
		let fs = Rc::downgrade(&f);
		e.connect_changed(move |_| {
			let Some(fs) = fs.upgrade() else { return };
			if !fs.filling.get() {
				fs.say(FIELDS[i].editing);
			}
		});
		let (fs, tab) = (Rc::downgrade(&f), tab.downgrade());
		e.connect_activate(move |e| {
			let (Some(fs), Some(tab)) = (fs.upgrade(), tab.upgrade()) else {
				return;
			};
			let mut values = fs.values();
			let Some(x) = finance::solve(&values, i) else {
				let wrong = (0..5).find(|&k| k != i && finance::number(&values[k]).is_none());
				match wrong {
					Some(k) => refuse(&fs.entries[k], NUMERIC),
					None => refuse(e, finance::NO_SOLUTION),
				}
				return;
			};
			values[i].clone_from(&x);
			if !tab.transaction(
				"Finance Solver",
				finance::edits(pane.problem, &values),
				Some(pane),
				true,
			) {
				return;
			}
			let number = finance::number(&x).unwrap_or_default();
			let short = nspire_math::to_linear(&nspire_math::format::format_float(
				number,
				&tab.doc.borrow().display_settings(),
			));
			*fs.solved.borrow_mut() = Some((i, x.clone(), short));
			fs.set_text(e, &x);
			e.select_region(0, -1);
			for (k, l) in fs.labels.iter().enumerate() {
				l.remove_css_class("dim-label");
				l.add_css_class("heading");
				if k == i {
					l.add_css_class("frame");
				} else {
					l.remove_css_class("frame");
				}
			}
			fs.say(finance::STORED);
		});
	}
	super::dialogs::add_escape(&dlg);
	dlg.present();
	f.entries[0].grab_focus();
	// The dialog owns the fields (its handlers hold them weakly); they go when the dialog does.
	dlg.connect_close_request(move |_| {
		let _ = &f;
		glib::Propagation::Proceed
	});
	Some(dlg)
}
