//! Graphs ▸ Window / Zoom ▸ Window Settings...: TI's six fields; the window is one undo step.

use gtk::prelude::*;
use nspire_doc::apps::{Window, ti_number};

use super::graphs::GraphsView;

/// A field's text as a number: any expression without variables (`2*π`, `-10`).
fn value(text: &str) -> Option<f64> {
	let e = nspire_math::parse(text).ok()?;
	let f = nspire_math::eval::compile(
		&e,
		"x",
		&nspire_math::eval::NoEnvironment,
		nspire_math::format::AngleMode::Radian,
	)
	.ok()?;
	Some(f.eval(0.0)).filter(|v| v.is_finite())
}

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
		let v: Vec<Option<f64>> = fields.iter().map(|e| value(&e.text())).collect();
		let win = match v[..] {
			[Some(xmin), Some(xmax), Some(ymin), Some(ymax)] => Some(Window { xmin, xmax, ymin, ymax }),
			_ => None,
		};
		match win.filter(Window::is_valid) {
			Some(win) => {
				view.set_window(win);
				super::dialogs::close_window(b);
			}
			None => {
				if let Some(p) = b.root().and_downcast::<gtk::Window>() {
					super::dialogs::show_error(&p, "Invalid value(s).  Minimums must be smaller than maximums".into());
				}
			}
		}
		super::dialogs::close_window(b);
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}
