//! Graphs ▸ Window / Zoom ▸ Window Settings... (TI's six fields), Trace ▸ Trace Step... and the table's Edit Table
//! Settings...; each is one undo step.

use gtk::prelude::*;
use nspire_doc::apps::{Window, ti_number};

use super::graphs::{GraphsView, number};

/// Show the dialog for `view`'s window.
pub fn show(view: &GraphsView, parent: &gtk::Window) {
	let w = view.window();
	let dlg = gtk::Window::builder()
		.title("Window Settings")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let field = |row: i32, label: &str, v: f64| {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let e = gtk::Entry::builder().text(ti_number(v)).activates_default(true).build();
		e.set_widget_name(&label.trim_end_matches(':').to_lowercase());
		e.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		grid.attach(&l, 0, row, 1, 1);
		grid.attach(&e, 1, row, 1, 1);
		e
	};
	// The scales are always Auto here: the tick step follows the window.
	let scale = |row: i32, label: &str| {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let d = gtk::DropDown::from_strings(&["Auto"]);
		d.set_sensitive(false);
		grid.attach(&l, 0, row, 1, 1);
		grid.attach(&d, 1, row, 1, 1);
	};
	let fields = [
		field(0, "XMin:", w.xmin),
		field(1, "XMax:", w.xmax),
		field(3, "YMin:", w.ymin),
		field(4, "YMax:", w.ymax),
	];
	scale(2, "XScale:");
	scale(5, "YScale:");
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&grid);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let view = view.clone();
	ok.connect_clicked(move |b| {
		let v: Vec<Option<f64>> = fields.iter().map(|e| number(&e.text())).collect();
		let win = match v[..] {
			[Some(xmin), Some(xmax), Some(ymin), Some(ymax)] => Some(Window { xmin, xmax, ymin, ymax }),
			_ => None,
		};
		match win.filter(Window::is_valid) {
			Some(win) => {
				view.set_window(win);
				super::dialogs::close_window(b);
			}
			// The dialog stays open for a correction.
			None => {
				if let Some(p) = b.root().and_downcast::<gtk::Window>() {
					super::dialogs::show_error(
						&p,
						"Error: Invalid value(s).  Minimums must be smaller than maximums".into(),
					);
				}
			}
		}
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

/// Actions ▸ Attributes for graph `name` (Graphs and Geometry): line weight and style, given together to `set`.
// ponytail: TI changes them in a picker beside the graph (round 4, d11); a dialog is simpler. Label style and the
// fourth row are not offered.
pub fn attributes(parent: &gtk::Window, name: String, now: (u8, u8), set: impl Fn(u8, u8) + 'static) {
	let dlg = gtk::Window::builder()
		.title("Attributes")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let row = |r: i32, label: &str, values: &[&str], at: u8| {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let d = gtk::DropDown::from_strings(values);
		d.set_selected(u32::from(at));
		d.set_widget_name(&label.trim_end_matches(':').to_lowercase().replace(' ', "-"));
		d.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		grid.attach(&l, 0, r, 1, 1);
		grid.attach(&d, 1, r, 1, 1);
		d
	};
	let weight = row(0, "Line weight:", &["Thin", "Medium", "Thick"], now.0);
	let style = row(1, "Line style:", &["Continuous", "Dotted", "Dashed"], now.1);
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&gtk::Label::builder().label(&name).xalign(0.0).build());
	body.append(&grid);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	ok.connect_clicked(move |b| {
		let pick = |d: &gtk::DropDown| u8::try_from(d.selected()).unwrap_or(0).min(2);
		let chosen = (pick(&weight), pick(&style));
		if chosen != now {
			set(chosen.0, chosen.1);
		}
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

/// Trace ▸ Trace Step...: `Automatic` or a positive step in x, as in TI.
// ponytail: TI's field has a drop-down that offers Automatic; here it is typed (or the field left empty).
pub fn trace_step(view: &GraphsView, parent: &gtk::Window) {
	let dlg = gtk::Window::builder()
		.title("Trace Step")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let text = view.trace_step().map_or_else(|| "Automatic".to_owned(), ti_number);
	let entry = gtk::Entry::builder().text(text).activates_default(true).build();
	entry.set_widget_name("trace-step");
	entry.update_property(&[gtk::accessible::Property::Label("Trace Step")]);
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
	row.append(&gtk::Label::new(Some("Trace Step:")));
	row.append(&entry);
	let ok = gtk::Button::with_label("OK");
	let cancel = gtk::Button::with_label("Cancel");
	let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
	bar.set_homogeneous(true);
	bar.set_halign(gtk::Align::End);
	bar.append(&ok);
	bar.append(&cancel);
	let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&row);
	body.append(&bar);
	dlg.set_child(Some(&body));
	dlg.set_default_widget(Some(&ok));
	let view = view.clone();
	ok.connect_clicked(move |b| {
		let t = entry.text();
		let step = if t.trim().is_empty() || t.trim().eq_ignore_ascii_case("automatic") {
			Some(None)
		} else {
			number(&t).filter(|s| s.is_finite() && *s > 0.0).map(Some)
		};
		match step {
			Some(step) => {
				view.set_trace_step(step);
				super::dialogs::close_window(b);
			}
			// TI's message (facts/graphs.md, Trace Step); the dialog stays for a correction.
			None => {
				if let Some(p) = b.root().and_downcast::<gtk::Window>() {
					super::dialogs::show_error(&p, "Trace step must be positive".into());
				}
			}
		}
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}
