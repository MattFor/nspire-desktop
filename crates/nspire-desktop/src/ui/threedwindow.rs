//! The dialogs of the 3D Graphing view: Range Settings, Aspect Ratio, Trace Setup, a graph's Attributes and Custom
//! Plot Colors. Each is one undo step; a value TI refuses keeps the dialog open.

use std::rc::Rc;

use gtk::prelude::*;
use nspire_doc::apps::{Camera, ColourBy, Format3d, Look3d, Space, Trace3d, palette};

use super::dialogs;
use super::graphs::{field_number, number};

/// A modal dialog with one labelled control per row, OK and Cancel.
struct Form {
	dialog: gtk::Window,
	grid: gtk::Grid,
	rows: i32,
}

impl Form {
	fn new(parent: &gtk::Window, title: &str) -> Form {
		let dialog = gtk::Window::builder()
			.title(title)
			.transient_for(parent)
			.modal(true)
			.resizable(false)
			.build();
		let grid = gtk::Grid::builder().row_spacing(6).column_spacing(10).build();
		Form { dialog, grid, rows: 0 }
	}

	/// Adds `control` under its label; tests find it by the label in kebab-case.
	fn row<W: IsA<gtk::Widget>>(&mut self, label: &str, control: W) -> W {
		let name = label.trim_end_matches(':');
		let l = gtk::Label::builder().label(label).xalign(1.0).build();
		control.set_widget_name(&name.to_lowercase().replace(' ', "-"));
		self.grid.attach(&l, 0, self.rows, 1, 1);
		self.grid.attach(&control, 1, self.rows, 1, 1);
		self.rows += 1;
		control
	}

	fn entry(&mut self, label: &str, text: &str) -> gtk::Entry {
		let e = gtk::Entry::builder().text(text).activates_default(true).build();
		e.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		self.row(label, e)
	}

	fn spin(&mut self, label: &str, value: u32, low: u32, high: u32) -> gtk::SpinButton {
		let s = gtk::SpinButton::with_range(low.into(), high.into(), 1.0);
		s.set_value(value.into());
		super::wizards::activates_default(&s);
		s.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		self.row(label, s)
	}

	fn choice(&mut self, label: &str, values: &[&str], at: u32) -> gtk::DropDown {
		let d = gtk::DropDown::from_strings(values);
		d.set_selected(at);
		d.update_property(&[gtk::accessible::Property::Label(label.trim_end_matches(':'))]);
		self.row(label, d)
	}

	/// One of TI's colours by name, or the colour the graph has.
	fn colour(&mut self, label: &str, now: u32) -> (gtk::DropDown, Vec<u32>) {
		let mut colours: Vec<(&str, u32)> = palette().collect();
		if !colours.iter().any(|c| c.1 == now) {
			colours.push(("Other", now));
		}
		let at = colours.iter().position(|c| c.1 == now).unwrap_or(0) as u32;
		let (names, values): (Vec<&str>, Vec<u32>) = colours.into_iter().unzip();
		(self.choice(label, &names, at), values)
	}

	/// Shows the dialog; `apply` gives a message when the values do not fit.
	fn show(self, apply: impl Fn() -> Result<(), &'static str> + 'static) {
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
		body.append(&self.grid);
		body.append(&bar);
		self.dialog.set_child(Some(&body));
		self.dialog.set_default_widget(Some(&ok));
		ok.connect_clicked(move |b| match apply() {
			Ok(()) => dialogs::close_window(b),
			Err(message) => {
				if let Some(p) = b.root().and_downcast::<gtk::Window>() {
					dialogs::show_error(&p, message.into());
				}
			}
		});
		cancel.connect_clicked(dialogs::close_window);
		dialogs::add_escape(&self.dialog);
		self.dialog.present();
	}
}

const RANGE: &str = "Error: Invalid value(s).  Minimums must be smaller than maximums";
const INVALID: &str = "Error: Invalid value(s).";

/// Range/Zoom ▸ Range Settings...
pub fn range(parent: &gtk::Window, space: Space, camera: Camera, set: impl Fn(Space, Camera) -> bool + 'static) {
	let mut f = Form::new(parent, "3D Range Settings");
	let mut fields = Vec::new();
	for (k, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
		let min = f.entry(&format!("{axis}Min:"), &field_number(space.min[k]));
		let max = f.entry(&format!("{axis}Max:"), &field_number(space.max[k]));
		let auto = space.step[k] == space.auto_step(k);
		let step = if auto {
			"Auto".to_owned()
		} else {
			field_number(space.step[k])
		};
		fields.push([min, max, f.entry(&format!("{axis}Scale:"), &step)]);
	}
	let degrees = |v: f64| nspire_plot::number(v.to_degrees().rem_euclid(360.0), 0);
	let theta = f.entry("eye θ°:", &degrees(camera.theta));
	let phi = f.entry("eye Φ°:", &degrees(camera.phi));
	let distance = f.entry("eye distance:", &field_number(camera.distance));
	f.show(move || {
		let mut new = space;
		for (k, [min, max, _]) in fields.iter().enumerate() {
			new.min[k] = number(&min.text()).ok_or(RANGE)?;
			new.max[k] = number(&max.text()).ok_or(RANGE)?;
		}
		if !new.is_valid() {
			return Err(RANGE);
		}
		for (k, [.., step]) in fields.iter().enumerate() {
			let text = step.text();
			new.step[k] = if text.trim().is_empty() || text.trim().eq_ignore_ascii_case("auto") {
				new.auto_step(k)
			} else {
				number(&text).filter(|s| *s > 0.0).ok_or(INVALID)?
			};
		}
		let angle = |e: &gtk::Entry, now: f64| {
			// An angle that was not touched keeps its decimals.
			if e.text() == degrees(now) {
				return Ok(now);
			}
			let v = number(&e.text()).filter(|v| (0.0..=360.0).contains(v));
			v.map(f64::to_radians)
				.ok_or("Error: Invalid value.  Pick a value between 0 and 360.")
		};
		let camera = Camera {
			theta: angle(&theta, camera.theta)?,
			phi: angle(&phi, camera.phi)?,
			distance: number(&distance.text())
				.filter(|d| (1.0..=100.0).contains(d))
				.ok_or("Error: Invalid value.  Pick a value between 1 and 100.")?,
			..camera
		};
		set(new, camera).then_some(()).ok_or(RANGE)
	});
}

/// Edit Parameters... of a parametric graph, and the button in its entry line.
pub fn parameters(parent: &gtk::Window, now: [[f64; 2]; 2], set: impl Fn([[f64; 2]; 2]) -> bool + 'static) {
	let mut f = Form::new(parent, "3D Plot Parameters");
	let fields = [["tmin:", "tmax:"], ["umin:", "umax:"]];
	let text = |v: f64| nspire_plot::number(v, 6);
	let entries: Vec<Vec<gtk::Entry>> = fields
		.iter()
		.zip(now)
		.map(|(labels, values)| labels.iter().zip(values).map(|(l, v)| f.entry(l, &text(v))).collect())
		.collect();
	f.show(move || {
		let mut new = now;
		for (value, e) in new.iter_mut().flatten().zip(entries.iter().flatten()) {
			// A value that was not touched keeps its decimals.
			if e.text() != text(*value) {
				*value = number(&e.text()).ok_or(INVALID)?;
			}
		}
		let order = ["tmin must be less than tmax", "umin must be less than umax"];
		if let Some((_, message)) = new.iter().zip(order).find(|([a, b], _)| a >= b) {
			return Err(message);
		}
		(new == now || set(new)).then_some(()).ok_or(INVALID)
	});
}

/// Range/Zoom ▸ Aspect Ratio...
pub fn aspect(parent: &gtk::Window, now: [f64; 3], set: impl Fn([f64; 3]) -> bool + 'static) {
	let mut f = Form::new(parent, "Aspect Ratio");
	let fields = [("x:", now[0]), ("y:", now[1]), ("z:", now[2])].map(|(l, v)| f.entry(l, &field_number(v)));
	f.show(move || {
		let mut new = now;
		for (v, e) in new.iter_mut().zip(&fields) {
			*v = number(&e.text()).filter(|v| *v > 0.0).ok_or(INVALID)?;
		}
		set(new).then_some(()).ok_or(INVALID)
	});
}

/// Background Color...
pub fn background(parent: &gtk::Window, now: u32, set: impl Fn(u32) -> bool + 'static) {
	let mut f = Form::new(parent, "Background Color");
	let (colour, colours) = f.colour("Color:", now);
	f.show(move || {
		let new = colours.get(colour.selected() as usize).copied().unwrap_or(now);
		(new == now || set(new)).then_some(()).ok_or(INVALID)
	});
}

/// Trace ▸ Trace Setup...
pub fn trace(parent: &gtk::Window, now: Trace3d, set: impl Fn(Trace3d) -> bool + 'static) {
	let mut f = Form::new(parent, "3D Trace Setup");
	let (colour, colours) = f.colour("z Trace color:", now.colour);
	let steps = f.spin("Number of z Trace steps:", now.steps, 1, 1000);
	let resolution = f.spin("z Trace resolution:", now.resolution, 2, 200);
	let transparency = f.spin("z Trace transparency:", now.transparency.into(), 0, 100);
	f.show(move || {
		let new = Trace3d {
			colour: colours.get(colour.selected() as usize).copied().unwrap_or(now.colour),
			steps: steps.value_as_int().unsigned_abs(),
			resolution: resolution.value_as_int().unsigned_abs(),
			transparency: transparency.value_as_int().unsigned_abs() as u8,
			..now
		};
		(new == now || set(new)).then_some(()).ok_or(INVALID)
	});
}

/// Attributes of a graph.
pub fn attributes(parent: &gtk::Window, name: &str, now: Look3d, set: impl Fn(Look3d) -> bool + 'static) {
	let mut f = Form::new(parent, &format!("Attributes of {name}"));
	let formats = [Format3d::Both, Format3d::Surface, Format3d::Wire];
	let at = formats.iter().position(|f| *f == now.format).unwrap_or(0) as u32;
	let format = f.choice("Format:", &["Surface + Wire", "Surface only", "Wire only"], at);
	let x = f.spin("x Resolution:", now.resolution[0], 2, 200);
	let y = f.spin("y Resolution:", now.resolution[1], 2, 200);
	let transparency = f.spin("Transparency:", now.transparency.into(), 0, 100);
	let shading = f.spin("Shading:", now.shading.into(), 0, 100);
	f.show(move || {
		let new = Look3d {
			format: formats.get(format.selected() as usize).copied().unwrap_or(now.format),
			resolution: [&x, &y].map(|s| s.value_as_int().unsigned_abs()),
			transparency: transparency.value_as_int().unsigned_abs() as u8,
			shading: shading.value_as_int().unsigned_abs() as u8,
			..now
		};
		(new == now || set(new)).then_some(()).ok_or(INVALID)
	});
}

/// Color ▸ Custom Plot Color...
pub fn colours(parent: &gtk::Window, now: Look3d, set: impl Fn(Look3d) -> bool + 'static) {
	let mut f = Form::new(parent, "Custom Plot Colors");
	let ways = [ColourBy::Side, ColourBy::Height, ColourBy::Steepness];
	let at = ways.iter().position(|w| *w == now.colouring).unwrap_or(0) as u32;
	let labels = ["Top/bottom color", "Vary color by height", "Vary color by steepness"];
	let way = f.choice("Surface color:", &labels, at);
	let (top, colours) = f.colour("Top:", now.top);
	let (bottom, bottoms) = f.colour("Bottom:", now.bottom);
	let (wire, wires) = f.colour("Wire color:", now.wire);
	// Top and Bottom say nothing about a colour that varies.
	let sides = Rc::new([top.clone(), bottom.clone()]);
	let follow = move |way: &gtk::DropDown| sides.iter().for_each(|d| d.set_sensitive(way.selected() == 0));
	follow(&way);
	way.connect_selected_notify(follow);
	f.show(move || {
		let pick = |d: &gtk::DropDown, values: &[u32], now| values.get(d.selected() as usize).copied().unwrap_or(now);
		let new = Look3d {
			colouring: ways.get(way.selected() as usize).copied().unwrap_or(now.colouring),
			top: pick(&top, &colours, now.top),
			bottom: pick(&bottom, &bottoms, now.bottom),
			wire: pick(&wire, &wires, now.wire),
			..now
		};
		(new == now || set(new)).then_some(()).ok_or(INVALID)
	});
}
