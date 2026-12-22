//! Graphs ▸ Window / Zoom ▸ Window Settings... (TI's six fields), Trace ▸ Trace Step... and the table's Edit Table
//! Settings...; each is one undo step.

use gtk::prelude::*;
use nspire_doc::apps::{DiffEqSettings, Window, ti_number};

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
	let fields = [
		field(0, "XMin:", w.xmin),
		field(1, "XMax:", w.xmax),
		field(3, "YMin:", w.ymin),
		field(4, "YMax:", w.ymax),
	];
	// Auto, or left empty: the marks follow the window.
	let [x, y] = view.scales().map(|s| s.map_or_else(|| "Auto".to_owned(), |s| s.0));
	let scales = [field(2, "XScale:", 1.0), field(5, "YScale:", 1.0)];
	scales[0].set_text(&x);
	scales[1].set_text(&y);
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
		// TI refuses 0.01 in a window of 20: here a step takes one pixel of the handheld's page at least.
		let scale = |e: &gtk::Entry, pixels: f64, span: f64| {
			let typed = e.text().trim().to_owned();
			if typed.is_empty() || typed.eq_ignore_ascii_case("auto") {
				return Some(None);
			}
			let step = number(&typed).filter(|s| *s > 0.0 && span / s <= pixels)?;
			Some(Some((typed, step)))
		};
		let win = win.filter(Window::is_valid);
		let own = win.and_then(|w| {
			let x = scale(&scales[0], 318.0, w.xmax - w.xmin)?;
			Some([x, scale(&scales[1], 212.0, w.ymax - w.ymin)?])
		});
		// The dialog stays open for a correction.
		let error = match (win, own) {
			(Some(win), Some(own)) => {
				view.set_window_scales(win, own);
				super::dialogs::close_window(b);
				return;
			}
			(Some(_), None) => "Error: Invalid value(s)",
			(None, _) => "Error: Invalid value(s).  Minimums must be smaller than maximums",
		};
		if let Some(p) = b.root().and_downcast::<gtk::Window>() {
			super::dialogs::show_error(&p, error.into());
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

/// The `Differential Equation` dialog for a system of `unknowns` equations; `set` takes the new settings.
pub fn diff_eq(parent: &gtk::Window, now: &DiffEqSettings, unknowns: usize, set: impl Fn(DiffEqSettings) + 'static) {
	let dlg = gtk::Window::builder()
		.title("Differential Equation")
		.transient_for(parent)
		.modal(true)
		.resizable(false)
		.build();
	let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
	let attach = |row: i32, label: &str, w: &gtk::Widget| {
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		let name = label.trim_end_matches([':', '=']);
		w.set_widget_name(&name.to_lowercase().replace(' ', "-"));
		w.update_property(&[gtk::accessible::Property::Label(name)]);
		grid.attach(&l, 0, row, 1, 1);
		grid.attach(w, 1, row, 1, 1);
		l
	};
	let list = |row: i32, label: &str, values: &[&str], at: u32| {
		let d = gtk::DropDown::from_strings(values);
		d.set_selected(at);
		(attach(row, label, d.upcast_ref()), d)
	};
	let entry = |row: i32, label: &str, v: f64| {
		let e = gtk::Entry::builder().text(ti_number(v)).activates_default(true).build();
		(attach(row, label, e.upcast_ref()), e)
	};
	let (_, method) = list(
		0,
		"Solution Method:",
		&["Euler", "Runge-Kutta"],
		u32::from(now.runge_kutta),
	);
	let iterations = entry(1, "Iterations Between Plot Step:", f64::from(now.iterations));
	let tolerance = entry(2, "Error Tolerance:", now.tolerance);
	let (_, field) = list(3, "Field:", &["None", "Slope", "Direction"], u32::from(now.field));
	let (_, axes) = list(
		4,
		"Axes:",
		&["Default (x and y)", "Custom"],
		u32::from(now.axes.is_some()),
	);
	let names: Vec<String> = std::iter::once("x".to_owned())
		.chain((1..=unknowns).map(|i| format!("y{i}")))
		.collect();
	let shown: Vec<&str> = names.iter().map(String::as_str).collect();
	let [ax, ay] = now.axes.clone().unwrap_or(["x".into(), "y1".into()]);
	let at = |n: &str| names.iter().position(|m| m == n).unwrap_or(0) as u32;
	let x_axis = list(5, "x←", &shown, at(&ax));
	let y_axis = list(6, "y←", &shown, at(&ay));
	let (_, start) = entry(7, "Plot Start:", now.range[0]);
	let (_, end) = entry(8, "Plot End:", now.range[1]);
	let (_, step) = entry(9, "Plot Step:", now.range[2]);
	let (_, resolution) = entry(10, "Field Resolution:", f64::from(now.resolution));
	let direction = entry(11, "Direction Field at x=", now.at);
	axes.set_sensitive(unknowns > 1);
	// As in TI's dialog: only the rows of the chosen method and field show, and the axes are grey unless custom.
	let follow = {
		let (method, field, axes) = (method.clone(), field.clone(), axes.clone());
		let (iterations, tolerance, direction) = (iterations.clone(), tolerance.clone(), direction.clone());
		let (x_axis, y_axis) = (x_axis.clone(), y_axis.clone());
		move || {
			let row = |l: &gtk::Label, w: &gtk::Widget, on: bool| {
				l.set_visible(on);
				w.set_visible(on);
			};
			let runge_kutta = method.selected() == 1;
			row(&iterations.0, iterations.1.upcast_ref(), !runge_kutta);
			row(&tolerance.0, tolerance.1.upcast_ref(), runge_kutta);
			let custom = axes.selected() == 1;
			for w in [&x_axis.1, &y_axis.1] {
				w.set_sensitive(custom);
			}
			row(&direction.0, direction.1.upcast_ref(), field.selected() == 2);
		}
	};
	follow();
	for d in [&method, &axes, &field] {
		let follow = follow.clone();
		d.connect_selected_notify(move |_| follow());
	}
	// Custom starts with y1 and y2; Default is x and y1.
	let (xs, ys) = (x_axis.1.clone(), y_axis.1.clone());
	axes.connect_selected_notify(move |a| {
		xs.set_selected(a.selected());
		ys.set_selected(a.selected() + 1);
	});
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
	let before = now.clone();
	ok.connect_clicked(move |b| {
		let value = |e: &gtk::Entry| number(&e.text()).unwrap_or(f64::NAN);
		let whole = |e: &gtk::Entry| {
			let v = value(e);
			if v.fract() == 0.0 && (0.0..1e6).contains(&v) {
				v as u32
			} else {
				0
			}
		};
		let axis = |d: &gtk::DropDown| names.get(d.selected() as usize).cloned().unwrap_or_default();
		// A hidden row keeps its value, whatever was typed there.
		let shown = |e: &gtk::Entry| WidgetExt::is_visible(e);
		let seen = |e: &gtk::Entry, or: f64| if shown(e) { value(e) } else { or };
		let settings = DiffEqSettings {
			runge_kutta: method.selected() == 1,
			field: u8::try_from(field.selected()).unwrap_or(1).min(2),
			axes: (axes.selected() == 1).then(|| [axis(&x_axis.1), axis(&y_axis.1)]),
			range: [value(&start), value(&end), value(&step)],
			resolution: whole(&resolution),
			iterations: if shown(&iterations.1) {
				whole(&iterations.1)
			} else {
				before.iterations
			},
			tolerance: seen(&tolerance.1, before.tolerance),
			at: seen(&direction.1, before.at),
		};
		match settings.check() {
			Ok(()) => {
				set(settings);
				super::dialogs::close_window(b);
			}
			Err(message) => {
				if let Some(p) = b.root().and_downcast::<gtk::Window>() {
					super::dialogs::show_error(&p, message.into());
				}
			}
		}
	});
	cancel.connect_clicked(super::dialogs::close_window);
	super::dialogs::add_escape(&dlg);
	dlg.present();
}
