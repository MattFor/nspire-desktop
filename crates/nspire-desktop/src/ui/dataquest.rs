//! Vernier DataQuest on recorded runs (TI 6.3, ui-reference 12.26). The left column holds Start Collection, the
//! details of the view (collection settings for Meter, the runs for Graph and Table) and the three view
//! buttons; the rest of the page shows the view. Collection needs a sensor on the handheld, so every item that
//! records data is shown insensitive with TI's wording.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_doc::apps::{DataColumn, DataWorld, GRAPH, METER, TABLE, Vernier, VernierEdit};
use nspire_doc::{Edit, PaneId};

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use crate::model::calcmenu::Item::{self, Insert, Off, Separator, Sub};

/// TI's DataQuest menu **[TI]** (`phoenix.dll`). Views and Statistics work; the rest needs a sensor or is not
/// built yet.
pub const MENU: &[Item] = &[
	Sub(
		"Experiment",
		&[
			Off("New Experiment"),
			Off("Start Collection"),
			Off("Store Data Set"),
			Off("Keep Current Reading"),
			Off("Extend Collection"),
			Sub(
				"Replay",
				&[
					Off("Start Playback"),
					Off("Pause/Resume"),
					Off("Advance One"),
					Off("Playback Rate..."),
					Off("Advanced Settings..."),
				],
			),
			Sub(
				"Collection Mode",
				&[
					Off("Time Based"),
					Off("Events With Entry"),
					Off("Selected Events"),
					Off("Photogate Timing"),
					Off("Drop Counting"),
				],
			),
			Off("Collection Setup"),
			Off("Set Up Sensors"),
			Sub(
				"Advanced Setup",
				&[
					Sub("Triggering", &[Off("Set Up..."), Off("Enabled"), Off("Disabled")]),
					Off("Configure Sensor"),
				],
			),
			Off("Calibrate"),
		],
	),
	Sub(
		"Data",
		&[
			Off("Column Options"),
			Off("New Manual Column..."),
			Off("New Calculated Column..."),
			Off("New Data Set"),
			Sub(
				"Strike Data",
				&[Off("In Selected Region"), Off("Outside Selected Region")],
			),
			Sub(
				"Restore Data",
				&[
					Off("In Selected Region"),
					Off("Outside Selected Region"),
					Off("All Data"),
				],
			),
		],
	),
	Sub(
		"Graph",
		&[
			Sub("Show Graph", &[Off("Graph 1"), Off("Graph 2"), Off("Both")]),
			Off("Graph Title"),
			Off("Select X-axis Variable"),
			Off("Select Y-axis Variables"),
			Off("Select Data Set"),
			Off("Window Settings..."),
			Off("Autoscale Now"),
			Off("Zoom In"),
			Off("Zoom Out"),
		],
	),
	Sub(
		"Analyze",
		&[
			Off("Interpolate"),
			Off("Tangent"),
			Off("Examine Settings..."),
			Insert("Integral", "integral"),
			Insert("Statistics", "statistics"),
			Sub(
				"Curve Fit",
				&[
					Insert("Linear", "fit-linear"),
					Insert("Quadratic", "fit-quadratic"),
					Insert("Cubic", "fit-cubic"),
					Insert("Quartic", "fit-quartic"),
					Insert("Power (ax^b)", "fit-power"),
					Insert("Exponential (ab^x)", "fit-exponential"),
					Insert("Logarithmic", "fit-logarithmic"),
					Off("Sinusoidal"),
					Off("Logistic (d ≠ 0)"),
					Insert("Natural Exponential", "fit-natural"),
					Off("Proportional"),
				],
			),
			Off("Model"),
			Sub("Remove", &[Insert("Remove All", "remove-all")]),
			Sub("Draw Prediction", &[Off("Draw"), Off("Clear")]),
			Sub(
				"Motion Match",
				&[
					Off("Remove Match"),
					Off("New Position Match"),
					Off("New Velocity Match"),
				],
			),
		],
	),
	Sub(
		"View",
		&[
			Insert("Meter", "meter"),
			Insert("Graph", "graph"),
			Insert("Table", "table"),
		],
	),
	Sub(
		"Options",
		&[
			Off("Point Options..."),
			Off("Autoscale Settings..."),
			Off("Derivative Settings..."),
			Sub(
				"Print All Settings...",
				&[
					Off("Print Current View"),
					Off("Print All Views"),
					Separator,
					Off("More..."),
				],
			),
			Off("Show/Hide Meters..."),
			Off("Hide Details"),
			Off("Hide Tick Labels"),
		],
	),
	Sub(
		"Send To",
		&[Off("Lists & Spreadsheet"), Off("Data & Statistics"), Off("Graphs")],
	),
];

/// The tooltip of the collection buttons.
pub const NEEDS_SENSOR: &str = "Collection needs a sensor on the handheld.";

/// A number as TI shows it in details and ranges: no trailing zeros.
fn plain(v: f64) -> String {
	let s = format!("{v:.6}");
	let s = s.trim_end_matches('0').trim_end_matches('.');
	if s == "-0" { "0".into() } else { s.into() }
}

/// Analyze ▸ Statistics on `y` against `x` over `range` of x **[TI]**: the lines of TI's box. Dev is the
/// sample standard deviation (n − 1), as TI's figure for Getting Started 5.7 shows.
pub fn statistics(run: &str, x: &DataColumn, y: &DataColumn, range: (f64, f64)) -> Option<Vec<String>> {
	let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
	let ys: Vec<f64> = x
		.values
		.iter()
		.zip(&y.values)
		.filter_map(|(x, y)| Some((x.as_ref()?, y.as_ref()?)))
		.filter(|(x, _)| (lo..=hi).contains(*x))
		.map(|(_, y)| *y)
		.collect();
	if ys.is_empty() {
		return None;
	}
	let n = ys.len() as f64;
	let mean = ys.iter().sum::<f64>() / n;
	let min = ys.iter().copied().fold(f64::INFINITY, f64::min);
	let max = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
	let dev = if ys.len() > 1 {
		(ys.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
	} else {
		0.0
	};
	Some(vec![
		format!("Stats: on {run}.{}", y.name),
		format!("Range: [{}, {}]", plain(lo), plain(hi)),
		format!("Mean: {}", nine(mean)),
		format!("Min: {}", nine(min)),
		format!("Max: {}", nine(max)),
		format!("Dev: {}", nine(dev)),
	])
}

/// Analyze ▸ Integral on `y` against `x` over `range` of x **[TI]**: the lines of TI's box, the trapezoid area
/// under the samples in the range.
pub fn integral(run: &str, x: &DataColumn, y: &DataColumn, range: (f64, f64)) -> Option<Vec<String>> {
	let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
	let mut pts: Vec<(f64, f64)> = x
		.values
		.iter()
		.zip(&y.values)
		.filter_map(|(x, y)| Some((*x.as_ref()?, *y.as_ref()?)))
		.filter(|(x, _)| (lo..=hi).contains(x))
		.collect();
	if pts.is_empty() {
		return None;
	}
	pts.sort_by(|a, b| a.0.total_cmp(&b.0));
	let area: f64 = pts
		.windows(2)
		.map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0)
		.sum();
	Some(vec![
		format!("Integral: on {run}.{}", y.name),
		format!("Range: [{}, {}]", plain(lo), plain(hi)),
		format!("Samples: {}", pts.len()),
		format!("Area: {}", nine(area)),
	])
}

/// A number in TI's boxes: 9 decimals, U+2212 for minus.
fn nine(v: f64) -> String {
	// ponytail: TI's text for an undefined figure (r of a constant run) was not observed; "undef" is its CAS word.
	if !v.is_finite() {
		return "undef".into();
	}
	format!("{v:.9}").replace('-', "\u{2212}")
}

/// Analyze ▸ Curve Fit kinds built so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitKind {
	/// `mx + b`.
	Linear,
	/// `ax² + bx + c`.
	Quadratic,
	/// `ax³ + bx² + cx + d`.
	Cubic,
	/// `ax⁴ + bx³ + cx² + dx + e`.
	Quartic,
	/// `ax^b`, fitted to ln y against ln x.
	Power,
	/// `ab^x`, fitted to ln y.
	Exponential,
	/// `a + b*ln(x)`.
	Logarithmic,
	/// `a * e ^ (−c * x)`, fitted to ln y.
	NaturalExponential,
}

impl FitKind {
	/// The kind for a menu command (`fit-linear` …).
	pub fn from_command(command: &str) -> Option<FitKind> {
		Some(match command.strip_prefix("fit-")? {
			"linear" => FitKind::Linear,
			"quadratic" => FitKind::Quadratic,
			"cubic" => FitKind::Cubic,
			"quartic" => FitKind::Quartic,
			"power" => FitKind::Power,
			"exponential" => FitKind::Exponential,
			"logarithmic" => FitKind::Logarithmic,
			"natural" => FitKind::NaturalExponential,
			_ => return None,
		})
	}
}

/// A fitted curve: its kind and coefficients (`m, b`; `a, b, c`; `a, b`).
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
	/// The kind.
	pub kind: FitKind,
	/// The coefficients in the order TI lists them.
	pub coef: Vec<f64>,
}

impl Fit {
	/// The fitted value at `x`.
	pub fn at(&self, x: f64) -> f64 {
		match (self.kind, &self.coef[..]) {
			(FitKind::Linear | FitKind::Quadratic | FitKind::Cubic | FitKind::Quartic, c) => {
				c.iter().fold(0.0, |acc, k| acc * x + k)
			}
			(FitKind::Power, [a, b]) => a * x.powf(*b),
			(FitKind::Exponential, [a, b]) => a * b.powf(x),
			(FitKind::Logarithmic, [a, b]) => a + b * x.ln(),
			(FitKind::NaturalExponential, [a, c]) => a * (-c * x).exp(),
			_ => f64::NAN,
		}
	}

	/// TI's name of the kind.
	pub fn name(&self) -> &'static str {
		match self.kind {
			FitKind::Linear => "Linear",
			FitKind::Quadratic => "Quadratic",
			FitKind::Cubic => "Cubic",
			FitKind::Quartic => "Quartic",
			FitKind::Power => "Power (ax^b)",
			FitKind::Exponential => "Exponential (ab^x)",
			FitKind::Logarithmic => "Logarithmic",
			FitKind::NaturalExponential => "Natural Exponential",
		}
	}
}

fn pearson(p: &[(f64, f64)]) -> f64 {
	let n = p.len() as f64;
	let (mx, my) = (
		p.iter().map(|q| q.0).sum::<f64>() / n,
		p.iter().map(|q| q.1).sum::<f64>() / n,
	);
	let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
	let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
	let syy: f64 = p.iter().map(|q| (q.1 - my).powi(2)).sum();
	sxy / (sxx * syy).sqrt()
}

fn line(p: &[(f64, f64)]) -> Option<(f64, f64)> {
	let n = p.len() as f64;
	let (mx, my) = (
		p.iter().map(|q| q.0).sum::<f64>() / n,
		p.iter().map(|q| q.1).sum::<f64>() / n,
	);
	let sxx: f64 = p.iter().map(|q| (q.0 - mx).powi(2)).sum();
	let sxy: f64 = p.iter().map(|q| (q.0 - mx) * (q.1 - my)).sum();
	(sxx > 0.0).then(|| (sxy / sxx, my - sxy / sxx * mx))
}

/// Least squares polynomial of `degree`, highest power first. x is centred and scaled first so that the normal
/// equations stay well conditioned; TI's Quadratic, Cubic and Quartic figures come out to the last digit.
fn poly(p: &[(f64, f64)], degree: usize) -> Option<Vec<f64>> {
	let k = degree + 1;
	// Fewer distinct x than coefficients leave the fit open: any curve through them would do.
	let mut xs: Vec<f64> = p.iter().map(|q| q.0).collect();
	xs.sort_by(f64::total_cmp);
	xs.dedup();
	if xs.len() < k {
		return None;
	}
	let c = p.iter().map(|q| q.0).sum::<f64>() / p.len() as f64;
	let s = p.iter().map(|q| (q.0 - c).abs()).fold(0.0, f64::max);
	if s <= 0.0 {
		return None;
	}
	// The augmented normal equations in u = (x − c) / s.
	let mut a = vec![vec![0.0; k + 1]; k];
	for &(x, y) in p {
		let u = (x - c) / s;
		let pw: Vec<f64> = (0..2 * k).map(|i| u.powi(i as i32)).collect();
		for (i, row) in a.iter_mut().enumerate() {
			for (j, v) in row[..k].iter_mut().enumerate() {
				*v += pw[i + j];
			}
			row[k] += pw[i] * y;
		}
	}
	for col in 0..k {
		let piv = (col..k).max_by(|&r, &t| a[r][col].abs().total_cmp(&a[t][col].abs()))?;
		a.swap(col, piv);
		if a[col][col].abs() < 1e-300 {
			return None;
		}
		let top = a[col].clone();
		for row in &mut a[col + 1..] {
			let f = row[col] / top[col];
			for (v, t) in row[col..].iter_mut().zip(&top[col..]) {
				*v -= f * t;
			}
		}
	}
	let mut q = vec![0.0; k];
	for i in (0..k).rev() {
		let known: f64 = (i + 1..k).map(|j| a[i][j] * q[j]).sum();
		q[i] = (a[i][k] - known) / a[i][i];
	}
	// Back to powers of x: Σ q_i ((x − c) / s)^i, expanded with binomial coefficients.
	let mut out = vec![0.0; k];
	for (i, qi) in q.iter().enumerate() {
		let mut binom = 1.0;
		for (j, o) in out.iter_mut().enumerate().take(i + 1) {
			if j > 0 {
				binom = binom * (i - j + 1) as f64 / j as f64;
			}
			*o += qi * binom * (-c).powi((i - j) as i32) / s.powi(i as i32);
		}
	}
	out.reverse();
	Some(out)
}

/// The points with ln taken of x and or y; `None` when one of those is not positive.
fn logs(p: &[(f64, f64)], ln_x: bool, ln_y: bool) -> Option<Vec<(f64, f64)>> {
	let ln = |v: f64, on: bool| {
		if !on {
			Some(v)
		} else if v > 0.0 {
			Some(v.ln())
		} else {
			None
		}
	};
	p.iter().map(|&(x, y)| Some((ln(x, ln_x)?, ln(y, ln_y)?))).collect()
}

/// Analyze ▸ Curve Fit on `y` against `x` over `range` **[TI]**: the fit and the lines of TI's box. `number` is the
/// fit's place on the graph (1 is unnumbered, then `Fit2`, `Fit3`).
pub fn curve_fit(
	kind: FitKind,
	number: usize,
	run: &str,
	x: &DataColumn,
	y: &DataColumn,
	range: (f64, f64),
) -> Option<(Fit, Vec<String>)> {
	let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
	let pts: Vec<(f64, f64)> = x
		.values
		.iter()
		.zip(&y.values)
		.filter_map(|(x, y)| Some((*x.as_ref()?, *y.as_ref()?)))
		.filter(|(x, _)| (lo..=hi).contains(x))
		.collect();
	let n = if number > 1 { number.to_string() } else { String::new() };
	let mut lines = vec![
		format!("Curve Fit{n} on {run}.{}", y.name),
		String::new(),
		format!("Range: [{}, {}]", plain(lo), plain(hi)),
		format!("Samples: {}", pts.len()),
	];
	let fit = match kind {
		FitKind::Linear => {
			let (m, b) = line(&pts)?;
			let r = pearson(&pts);
			lines.extend(["mx + b".into(), format!("m: {}", nine(m)), format!("b: {}", nine(b))]);
			lines.extend([format!("r: {}", nine(r)), format!("r²: {}", nine(r * r))]);
			Fit { kind, coef: vec![m, b] }
		}
		FitKind::Quadratic | FitKind::Cubic | FitKind::Quartic => {
			let (degree, form) = match kind {
				FitKind::Quadratic => (2, "ax² + bx + c"),
				FitKind::Cubic => (3, "ax³ + bx² + cx + d"),
				_ => (4, "ax⁴ + bx³ + cx² + dx + e"),
			};
			let coef = poly(&pts, degree)?;
			lines.push(form.into());
			lines.extend(coef.iter().zip('a'..).map(|(v, l)| format!("{l}: {}", nine(*v))));
			let fit = Fit { kind, coef };
			// r² is 1 − SSE/SST here, as TI gives it.
			let my = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
			let sse: f64 = pts.iter().map(|&(x, y)| (y - fit.at(x)).powi(2)).sum();
			let sst: f64 = pts.iter().map(|&(_, y)| (y - my).powi(2)).sum();
			lines.push(format!("r²: {}", nine(1.0 - sse / sst)));
			fit
		}
		FitKind::Power | FitKind::Exponential | FitKind::Logarithmic | FitKind::NaturalExponential => {
			let (ln_x, ln_y) = match kind {
				FitKind::Power => (true, true),
				FitKind::Logarithmic => (true, false),
				_ => (false, true),
			};
			let t = logs(&pts, ln_x, ln_y)?;
			let (slope, icpt) = line(&t)?;
			let (form, names, coef) = match kind {
				FitKind::Power => ("ax^b", ["a", "b"], vec![icpt.exp(), slope]),
				FitKind::Logarithmic => ("a + b*ln(x)", ["a", "b"], vec![icpt, slope]),
				FitKind::Exponential => ("ab^x", ["a", "b"], vec![icpt.exp(), slope.exp()]),
				_ => ("a * e ^ (\u{2212}c * x)", ["a", "c"], vec![icpt.exp(), -slope]),
			};
			lines.push(form.into());
			lines.extend(names.iter().zip(&coef).map(|(l, v)| format!("{l}: {}", nine(*v))));
			let r = pearson(&t);
			lines.extend([format!("r: {}", nine(r)), format!("r²: {}", nine(r * r))]);
			Fit { kind, coef }
		}
	};
	lines[1] = fit.name().into();
	Some((fit, lines))
}

/// The title of a fit's box and details: `Fit: Linear`, then `Fit2: Quadratic`.
fn fit_title(number: usize, fit: &Fit) -> String {
	let n = if number > 1 { number.to_string() } else { String::new() };
	format!("Fit{n}: {}", fit.name())
}

/// A DataQuest pane. Clones share it.
#[derive(Clone)]
pub struct DataQuestView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// Meter, Graph and Table.
	pub stack: gtk::Stack,
	/// The view buttons, in that order.
	pub buttons: [gtk::ToggleButton; 3],
	/// The details of the view shown.
	details: gtk::Box,
	/// The graph.
	pub area: gtk::DrawingArea,
	/// The table.
	pub table: gtk::ColumnView,
	page: Vernier,
	world: DataWorld,
	tab: WeakTab,
	pane: PaneId,
	quiet: Cell<bool>,
	/// Analyze ▸ Integral shades the area under the run.
	shaded: Cell<bool>,
	/// Analyze ▸ Curve Fit: the fits drawn, with the lines of their boxes.
	fits: RefCell<Vec<(Fit, Vec<String>)>>,
}

impl std::ops::Deref for DataQuestView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gdk::Display::default() {
		let p = gtk::CssProvider::new();
		p.load_from_string(
			".dataquest-side { border-right: 1px solid alpha(currentColor, 0.2); }\n\
			 .dataquest-side button { padding: 2px 4px; min-width: 0; min-height: 0; font-size: 0.9em; }\n\
			 .dataquest-detail-head { font-weight: bold; }\n\
			 .dataquest-meter-unit { font-size: 1.6em; }\n\
			 .dataquest-run { font-weight: bold; background: alpha(currentColor, 0.12); padding: 2px 6px; }",
		);
		gtk::style_context_add_provider_for_display(&display, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

fn label(text: &str, class: &str) -> gtk::Label {
	let l = gtk::Label::new(Some(text));
	l.set_xalign(0.0);
	if !class.is_empty() {
		l.add_css_class(class);
	}
	l
}

impl DataQuestView {
	/// The view of the DataQuest page on `pane`; `world` is its problem's recorded data.
	pub fn new(tab: &DocTab, pane: PaneId, page: &Vernier, world: DataWorld) -> DataQuestView {
		add_css();
		let side = gtk::Box::new(gtk::Orientation::Vertical, 6);
		side.add_css_class("dataquest-side");
		side.set_size_request(140, -1);
		side.set_hexpand(false);
		let start = gtk::Button::with_label("Start Collection");
		start.set_sensitive(false);
		start.set_tooltip_text(Some(NEEDS_SENSOR));
		start.set_margin_top(6);
		start.set_margin_start(6);
		start.set_margin_end(6);
		side.append(&start);
		let details = gtk::Box::new(gtk::Orientation::Vertical, 4);
		details.set_vexpand(true);
		details.set_margin_start(6);
		details.set_margin_end(6);
		side.append(&details);
		let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		bar.add_css_class("linked");
		bar.set_margin_start(6);
		bar.set_margin_end(6);
		bar.set_margin_bottom(6);
		let buttons = ["Meter", "Graph", "Table"].map(gtk::ToggleButton::with_label);
		for b in &buttons {
			b.set_hexpand(true);
			if b != &buttons[0] {
				b.set_group(Some(&buttons[0]));
			}
			bar.append(b);
		}
		side.append(&bar);

		let stack = gtk::Stack::new();
		stack.set_hexpand(true);
		stack.set_vexpand(true);
		stack.add_named(&meter(&world), Some("meter"));
		let area = gtk::DrawingArea::new();
		area.update_property(&[gtk::accessible::Property::Label("Graph")]);
		stack.add_named(&area, Some("graph"));
		let table = table(&world);
		let scroll = gtk::ScrolledWindow::builder().child(&table).build();
		stack.add_named(&scroll, Some("table"));

		let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		root.append(&side);
		root.append(&stack);
		root.update_property(&[gtk::accessible::Property::Label("Vernier DataQuest")]);
		for b in &buttons {
			b.set_sensitive(!tab.is_read_only());
		}
		let v = DataQuestView(Rc::new(Inner {
			root,
			stack,
			buttons,
			details,
			area,
			table,
			page: page.clone(),
			world,
			tab: tab.downgrade(),
			pane,
			quiet: Cell::new(true),
			shaded: Cell::new(false),
			fits: RefCell::default(),
		}));
		let weak = Rc::downgrade(&v.0);
		v.area.set_draw_func(move |_, cr, w, h| {
			if let Some(v) = weak.upgrade() {
				DataQuestView(v).draw(cr, f64::from(w), f64::from(h));
			}
		});
		let shown = match page.view.as_deref().and_then(|s| s.trim().parse::<u8>().ok()) {
			Some(TABLE) => TABLE,
			Some(GRAPH) => GRAPH,
			_ => METER,
		};
		v.show(shown);
		for (b, view) in v.buttons.iter().zip([METER, GRAPH, TABLE]) {
			let weak = Rc::downgrade(&v.0);
			b.connect_toggled(move |b| {
				if let Some(v) = weak.upgrade().map(DataQuestView)
					&& b.is_active()
					&& !v.quiet.get()
				{
					v.set_view(view);
				}
			});
		}
		v.quiet.set(false);
		v
	}

	/// The view shown: [`METER`], [`GRAPH`] or [`TABLE`].
	pub fn view(&self) -> u8 {
		match self.stack.visible_child_name().as_deref() {
			Some("graph") => GRAPH,
			Some("table") => TABLE,
			_ => METER,
		}
	}

	fn show(&self, view: u8) {
		let (name, i) = match view {
			GRAPH => ("graph", 1),
			TABLE => ("table", 2),
			_ => ("meter", 0),
		};
		self.stack.set_visible_child_name(name);
		self.quiet.set(true);
		self.buttons[i].set_active(true);
		self.quiet.set(false);
		while let Some(c) = self.details.first_child() {
			self.details.remove(&c);
		}
		if view == METER {
			let mode = match self.world.mode {
				Some(1) => "Time Based".to_owned(),
				Some(m) => m.to_string(),
				None => String::new(),
			};
			let rate = self
				.world
				.interval
				.filter(|i| *i > 0.0)
				.map(|i| format!("{} samples/s", plain(1.0 / i)));
			let duration = self.world.duration.map(|d| format!("{} s", plain(d)));
			for (head, value) in [("Mode", Some(mode)), ("Rate", rate), ("Duration", duration)] {
				self.details.append(&label(head, "dataquest-detail-head"));
				self.details.append(&label(&value.unwrap_or_default(), ""));
			}
		} else {
			for r in &self.world.runs {
				self.details.append(&label(&r.name, "dataquest-run"));
			}
			if let Some(area) = self
				.integral()
				.filter(|_| self.shaded.get())
				.and_then(|l| l.last().cloned())
			{
				self.details.append(&label("Integral:", "dataquest-detail-head"));
				self.details.append(&label(&area, ""));
			}
			for (i, (fit, lines)) in self.fits.borrow().iter().enumerate() {
				self.details
					.append(&label(&fit_title(i + 1, fit), "dataquest-detail-head"));
				for l in lines.iter().skip(4) {
					self.details.append(&label(l, ""));
				}
			}
		}
	}

	/// View ▸ Meter, Graph or Table: shows it and stores it in the page, as TI does.
	pub fn set_view(&self, view: u8) {
		self.show(view);
		if let Some(tab) = self.tab.upgrade() {
			tab.apply_from(
				Edit::Vernier {
					pane: self.pane,
					edit: VernierEdit::SetView(view),
				},
				Some(self.pane),
			);
		}
	}

	/// The run and columns the graph shows: Graph 1's trace against the page's base column, else the first
	/// run's first two columns.
	pub fn plotted(&self) -> Option<(&str, &DataColumn, &DataColumn)> {
		let traced = self
			.page
			.graphs
			.first()
			.and_then(|g| g.trace)
			.and_then(|id| self.world.column(id));
		if let Some((run, y)) = traced {
			let x = self
				.page
				.base
				.and_then(|b| run.columns.iter().find(|c| c.id == Some(b)))
				.or_else(|| run.columns.first())?;
			return Some((&run.name, x, y));
		}
		let run = self.world.runs.iter().find(|r| r.columns.len() > 1)?;
		Some((&run.name, &run.columns[0], &run.columns[1]))
	}

	fn ranges(&self) -> Option<((f64, f64), (f64, f64))> {
		let (_, x, y) = self.plotted()?;
		let span = |c: &DataColumn| {
			let (lo, hi) = c
				.values
				.iter()
				.flatten()
				.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
			(lo.is_finite() && hi > lo).then_some((lo, hi))
		};
		let xr = self.page.x_axis.as_ref().and_then(|a| a.range).or_else(|| span(x))?;
		let yr = self
			.page
			.graphs
			.first()
			.and_then(|g| g.y_axis.range)
			.or_else(|| span(y))?;
		(xr.1 > xr.0 && yr.1 > yr.0).then_some((xr, yr))
	}

	fn draw(&self, cr: &gtk::cairo::Context, w: f64, h: f64) {
		let fg = self.area.color();
		let set = |a: f64| cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), a);
		let Some((_, x, y)) = self.plotted() else { return };
		let Some(((x0, x1), (y0, y1))) = self.ranges() else {
			return;
		};
		let (left, right, top, bottom) = (70.0, w - 16.0, 14.0, h - 52.0);
		if right <= left || bottom <= top {
			return;
		}
		let px = |v: f64| left + (v - x0) / (x1 - x0) * (right - left);
		let py = |v: f64| bottom - (v - y0) / (y1 - y0) * (bottom - top);
		cr.set_font_size(12.0);
		let ticks = |axis: Option<&nspire_doc::apps::VernierAxis>, lo: f64, hi: f64| {
			axis.map(|a| a.ticks.clone())
				.filter(|t| !t.is_empty())
				.unwrap_or_else(|| nspire_plot::ticks(lo, hi, nspire_plot::tick_step(hi - lo, 300.0)))
		};
		// Grid and tick labels, with the digits of each axis's column.
		set(0.25);
		cr.set_line_width(1.0);
		let xticks = ticks(self.page.x_axis.as_ref(), x0, x1);
		let yticks = ticks(self.page.graphs.first().map(|g| &g.y_axis), y0, y1);
		for &t in xticks.iter().filter(|t| (x0..=x1).contains(*t)) {
			cr.move_to(px(t), top);
			cr.line_to(px(t), bottom);
		}
		for &t in yticks.iter().filter(|t| (y0..=y1).contains(*t)) {
			cr.move_to(left, py(t));
			cr.line_to(right, py(t));
		}
		let _ = cr.stroke();
		set(1.0);
		cr.rectangle(left, top, right - left, bottom - top);
		let _ = cr.stroke();
		let text = |s: &str, x: f64, y: f64, centre: bool| {
			let e = cr.text_extents(s).ok();
			let width = e.map_or(0.0, |e| e.width());
			cr.move_to(if centre { x - width / 2.0 } else { x - width }, y);
			let _ = cr.show_text(s);
		};
		for &t in xticks.iter().filter(|t| (x0..=x1).contains(*t)) {
			text(&format!("{t:.*}", x.precision.min(6)), px(t), bottom + 16.0, true);
		}
		for &t in yticks.iter().filter(|t| (y0..=y1).contains(*t)) {
			text(&format!("{t:.*}", y.precision.min(6)), left - 6.0, py(t) + 4.0, false);
		}
		let xlabel = self
			.page
			.x_axis
			.as_ref()
			.map(|a| a.label.clone())
			.filter(|l| !l.is_empty());
		text(
			&xlabel.unwrap_or_else(|| x.heading()),
			(left + right) / 2.0,
			h - 14.0,
			true,
		);
		let ylabel = self
			.page
			.graphs
			.first()
			.map(|g| g.y_axis.label.clone())
			.filter(|l| !l.is_empty());
		let _ = cr.save();
		cr.translate(16.0, (top + bottom) / 2.0);
		cr.rotate(-std::f64::consts::FRAC_PI_2);
		text(&ylabel.unwrap_or_else(|| y.heading()), 0.0, 0.0, true);
		let _ = cr.restore();
		// The run: a line, and a pentagon on every eighth of its points as TI marks run 1.
		cr.rectangle(left, top, right - left, bottom - top);
		cr.clip();
		let points: Vec<(f64, f64)> = x
			.values
			.iter()
			.zip(&y.values)
			.filter_map(|(a, b)| Some((px((*a)?), py((*b)?))))
			.collect();
		if self.shaded.get()
			&& let (Some(first), Some(last)) = (points.first(), points.last())
		{
			cr.move_to(first.0, py(0.0));
			for &(a, b) in &points {
				cr.line_to(a, b);
			}
			cr.line_to(last.0, py(0.0));
			cr.close_path();
			cr.set_source_rgba(0.1, 0.25, 0.95, 0.3);
			let _ = cr.fill();
		}
		// Fits in the text colour, as TI draws them in black.
		set(1.0);
		cr.set_line_width(1.2);
		for (fit, _) in self.fits.borrow().iter() {
			for i in 0..=200 {
				let xv = x0 + (x1 - x0) * f64::from(i) / 200.0;
				let yv = fit.at(xv);
				if !yv.is_finite() {
					continue;
				}
				if i == 0 {
					cr.move_to(px(xv), py(yv))
				} else {
					cr.line_to(px(xv), py(yv))
				}
			}
			let _ = cr.stroke();
		}
		cr.set_source_rgb(0.1, 0.25, 0.95);
		cr.set_line_width(1.5);
		for (i, &(a, b)) in points.iter().enumerate() {
			if i == 0 { cr.move_to(a, b) } else { cr.line_to(a, b) }
		}
		let _ = cr.stroke();
		let step = (points.len() / 8).max(1);
		for &(a, b) in points.iter().step_by(step) {
			for k in 0..5 {
				let t = -std::f64::consts::FRAC_PI_2 + f64::from(k) * 2.0 * std::f64::consts::PI / 5.0;
				let (dx, dy) = (5.0 * t.cos(), 5.0 * t.sin());
				if k == 0 {
					cr.move_to(a + dx, b + dy)
				} else {
					cr.line_to(a + dx, b + dy)
				}
			}
			cr.close_path();
			let _ = cr.stroke();
		}
	}

	/// The lines Analyze ▸ Integral shows for the graph's run over the horizontal axis's range.
	pub fn integral(&self) -> Option<Vec<String>> {
		let (run, x, y) = self.plotted()?;
		let (range, _) = self.ranges()?;
		integral(run, x, y, range)
	}

	/// The lines Analyze ▸ Statistics shows for the graph's run over the horizontal axis's range.
	pub fn statistics(&self) -> Option<Vec<String>> {
		let (run, x, y) = self.plotted()?;
		let (range, _) = self.ranges()?;
		statistics(run, x, y, range)
	}

	/// Runs a menu command.
	pub fn menu(&self, command: &str) {
		match command {
			"meter" => self.set_view(METER),
			"graph" => self.set_view(GRAPH),
			"table" => self.set_view(TABLE),
			"statistics" => {
				if self.view() != GRAPH {
					self.set_view(GRAPH);
				}
				let Some(win) = self.tab.upgrade().and_then(|t| t.window()) else {
					return;
				};
				let text = self
					.statistics()
					.map_or_else(|| "No data in the graph's range.".to_owned(), |l| l.join("\n"));
				let parent = win.win.clone();
				glib::spawn_future_local(async move {
					dialogs::ask(&parent, "Stats", &text, &["OK"], 0).await;
				});
			}
			_ if command.starts_with("fit-") => {
				let Some(kind) = FitKind::from_command(command) else {
					return;
				};
				if self.view() != GRAPH {
					self.set_view(GRAPH);
				}
				let Some(win) = self.tab.upgrade().and_then(|t| t.window()) else {
					return;
				};
				let number = self.fits.borrow().len() + 1;
				let fitted = self
					.plotted()
					.zip(self.ranges())
					.and_then(|((run, x, y), (range, _))| curve_fit(kind, number, run, x, y, range));
				let parent = win.win.clone();
				let weak = Rc::downgrade(&self.0);
				glib::spawn_future_local(async move {
					let Some((fit, lines)) = fitted else {
						let text = "This fit cannot be found for the data in the graph's range.";
						dialogs::ask(&parent, "Curve Fit", text, &["OK"], 0).await;
						return;
					};
					dialogs::ask(&parent, &fit_title(number, &fit), &lines.join("\n"), &["OK"], 0).await;
					if let Some(v) = weak.upgrade().map(DataQuestView) {
						v.fits.borrow_mut().push((fit, lines));
						v.show(GRAPH);
						v.area.queue_draw();
					}
				});
			}
			"remove-all" => {
				self.fits.borrow_mut().clear();
				self.shaded.set(false);
				self.show(self.view());
				self.area.queue_draw();
			}
			"integral" => {
				if self.view() != GRAPH {
					self.set_view(GRAPH);
				}
				let Some(win) = self.tab.upgrade().and_then(|t| t.window()) else {
					return;
				};
				let lines = self.integral();
				let text = lines
					.as_ref()
					.map_or_else(|| "No data in the graph's range.".to_owned(), |l| l.join("\n"));
				let parent = win.win.clone();
				let weak = Rc::downgrade(&self.0);
				glib::spawn_future_local(async move {
					dialogs::ask(&parent, "Integral", &text, &["OK"], 0).await;
					// After OK the area stays shaded and its value shows beside the graph, as in TI.
					if let Some(v) = weak.upgrade().map(DataQuestView)
						&& lines.is_some()
					{
						v.shaded.set(true);
						v.show(GRAPH);
						v.area.queue_draw();
					}
				});
			}
			_ => {}
		}
	}

	/// Gives the keyboard to the view buttons.
	pub fn focus(&self) {
		let i = match self.view() {
			GRAPH => 1,
			TABLE => 2,
			_ => 0,
		};
		self.buttons[i].grab_focus();
	}
}

/// The Meter view: each sensor's unit and name. With no sensor attached the reading stays empty, as in TI.
fn meter(world: &DataWorld) -> gtk::Widget {
	let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
	b.set_margin_top(12);
	b.set_margin_end(16);
	b.set_margin_start(16);
	for s in &world.sensors {
		let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
		let unit = label(&s.unit, "dataquest-meter-unit");
		unit.set_xalign(1.0);
		let name = label(&s.name, "");
		name.set_xalign(1.0);
		row.append(&unit);
		row.append(&name);
		b.append(&row);
	}
	if world.sensors.is_empty() {
		b.append(&label("No sensors set up.", "dim-label"));
	}
	b.upcast()
}

/// The Table view: every run's columns side by side, headed `run` and the column name. Rows are built only
/// while they show, so long runs cost nothing.
fn table(world: &DataWorld) -> gtk::ColumnView {
	let shown = || {
		world
			.runs
			.iter()
			.flat_map(|r| r.columns.iter().map(move |c| (r, c)))
			.take(MAX_TABLE_COLUMNS)
	};
	let rows = shown().map(|(_, c)| c.values.len()).max().unwrap_or(0);
	let model = gtk::StringList::new(&[]);
	for i in 0..rows {
		model.append(&i.to_string());
	}
	let view = gtk::ColumnView::new(Some(gtk::NoSelection::new(Some(model))));
	view.set_show_column_separators(true);
	view.set_show_row_separators(true);
	view.update_property(&[gtk::accessible::Property::Label("Table")]);
	let short = |c: &DataColumn| {
		world
			.sensors
			.iter()
			.find(|s| s.column.is_some() && s.column == c.id && !s.short.is_empty())
			.map_or_else(|| c.name.clone(), |s| s.short.clone())
	};
	for (r, c) in shown() {
		let column = Rc::new(c.clone());
		let factory = gtk::SignalListItemFactory::new();
		factory.connect_setup(|_, item| {
			let l = gtk::Label::new(None);
			l.set_xalign(1.0);
			if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
				item.set_child(Some(&l));
			}
		});
		factory.connect_bind(move |_, item| {
			let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
				return;
			};
			let row = item
				.item()
				.and_downcast::<gtk::StringObject>()
				.and_then(|s| s.string().parse::<usize>().ok());
			if let (Some(row), Some(l)) = (row, item.child().and_downcast::<gtk::Label>()) {
				l.set_label(&column.cell(row));
			}
		});
		let col = gtk::ColumnViewColumn::new(Some(&format!("{}\n{}", r.name, short(c))), Some(factory));
		col.set_fixed_width(90);
		view.append_column(&col);
	}
	view
}

/// Columns the Table view shows over all runs: GTK builds a cell for each column of every row it shows.
const MAX_TABLE_COLUMNS: usize = 32;

/// The Document Tools menu of a DataQuest page.
pub fn tools_menu() -> gio::Menu {
	super::editor::calc_menu(MENU, "dataquest-menu")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn statistics_as_ti_shows_them() {
		let col = |name: &str, v: &[f64]| DataColumn {
			name: name.into(),
			values: v.iter().map(|v| Some(*v)).collect(),
			..DataColumn::default()
		};
		let x = col("Time", &[1.0, 2.0, 3.0, 4.0, 5.0]);
		let y = col("Temperature", &[2.0, 4.0, 4.0, 4.0, 50.0]);
		let lines = statistics("run2", &x, &y, (0.0, 4.0)).unwrap();
		// Python: statistics.stdev([2, 4, 4, 4]) = 1.0
		assert_eq!(
			lines,
			[
				"Stats: on run2.Temperature",
				"Range: [0, 4]",
				"Mean: 3.500000000",
				"Min: 2.000000000",
				"Max: 4.000000000",
				"Dev: 1.000000000"
			]
		);
		assert_eq!(statistics("run2", &x, &y, (10.0, 20.0)), None);
		// Exact data gives the coefficients back; TI's figures on Getting Started's run2 match to the last digit.
		let xs = col("Time", &[0.0, 1.0, 2.0, 3.0, 4.0]);
		let fit = |k, f: fn(f64) -> f64| {
			let ys = col(
				"Temperature",
				&xs.values.iter().map(|v| f(v.unwrap_or(0.0))).collect::<Vec<_>>(),
			);
			curve_fit(k, 2, "run1", &xs, &ys, (0.0, 4.0)).unwrap()
		};
		let (f, lines) = fit(FitKind::Linear, |x| 2.0 * x - 1.0);
		assert_eq!(lines[..2], ["Curve Fit2 on run1.Temperature", "Linear"]);
		assert_eq!(
			lines[4..],
			[
				"mx + b",
				"m: 2.000000000",
				"b: \u{2212}1.000000000",
				"r: 1.000000000",
				"r²: 1.000000000"
			]
		);
		assert_eq!(f.at(10.0), 19.0);
		let (f, lines) = fit(FitKind::Quadratic, |x| x * x - 3.0 * x + 2.0);
		assert_eq!(
			lines[5..],
			[
				"a: 1.000000000",
				"b: \u{2212}3.000000000",
				"c: 2.000000000",
				"r²: 1.000000000"
			]
		);
		assert!((f.at(5.0) - 12.0).abs() < 1e-9);
		let (f, lines) = fit(FitKind::Exponential, |x| 3.0 * 2f64.powf(x));
		assert_eq!(
			lines[5..],
			["a: 3.000000000", "b: 2.000000000", "r: 1.000000000", "r²: 1.000000000"]
		);
		assert!((f.at(5.0) - 96.0).abs() < 1e-9);
		assert_eq!(fit_title(1, &f), "Fit: Exponential (ab^x)");
		let (f, lines) = fit(FitKind::Quartic, |x| x.powi(4) - 2.0 * x.powi(3) + 0.5 * x - 7.0);
		assert_eq!(lines[4], "ax⁴ + bx³ + cx² + dx + e");
		assert!((f.at(6.0) - (1296.0 - 432.0 + 3.0 - 7.0)).abs() < 1e-6, "{}", f.at(6.0));
		// The fits on logarithms need x or y above 0: x from 1.
		let xs = col("Time", &[1.0, 2.0, 3.0, 4.0, 5.0]);
		let fit = |k, f: fn(f64) -> f64| {
			let v: Vec<f64> = xs.values.iter().map(|v| f(v.unwrap_or(0.0))).collect();
			curve_fit(k, 1, "run1", &xs, &col("Temperature", &v), (0.0, 5.0)).unwrap()
		};
		let (f, lines) = fit(FitKind::Power, |x| 2.0 * x.powf(-0.5));
		assert_eq!(lines[4..7], ["ax^b", "a: 2.000000000", "b: \u{2212}0.500000000"]);
		assert!((f.at(16.0) - 0.5).abs() < 1e-9);
		let (f, lines) = fit(FitKind::Logarithmic, |x| 4.0 - 3.0 * x.ln());
		assert_eq!(lines[4..7], ["a + b*ln(x)", "a: 4.000000000", "b: \u{2212}3.000000000"]);
		assert!((f.at(1.0) - 4.0).abs() < 1e-9);
		let (f, lines) = fit(FitKind::NaturalExponential, |x| 5.0 * (-0.25 * x).exp());
		assert_eq!(
			lines[4..7],
			["a * e ^ (\u{2212}c * x)", "a: 5.000000000", "c: 0.250000000"]
		);
		assert!((f.at(4.0) - 5.0 / std::f64::consts::E).abs() < 1e-9);
		assert_eq!(lines[7..], ["r: \u{2212}1.000000000", "r²: 1.000000000"]);
		assert!(curve_fit(FitKind::Power, 1, "run1", &col("Time", &[0.0, 1.0]), &xs, (0.0, 5.0)).is_none());
		// Two distinct x cannot fix a parabola; a constant run has no r.
		let two = col("Time", &[1.0, 1.0, 2.0, 2.0]);
		let ys = col("Temperature", &[1.0, 2.0, 3.0, 4.0]);
		assert!(curve_fit(FitKind::Quadratic, 1, "run1", &two, &ys, (0.0, 5.0)).is_none());
		let flat = col("Temperature", &[3.0, 3.0, 3.0, 3.0, 3.0]);
		let (_, lines) = curve_fit(FitKind::Linear, 1, "run1", &xs, &flat, (0.0, 5.0)).unwrap();
		assert_eq!(lines[7..], ["r: undef", "r²: undef"]);
		// Trapezoids over x 1..4: (2+4)/2 + (4+4)/2 + (4+4)/2 = 11. TI gives 52171.265644940 on Getting Started's
		// run2, and so does this.
		assert_eq!(
			integral("run2", &x, &y, (0.0, 4.0)).unwrap(),
			[
				"Integral: on run2.Temperature",
				"Range: [0, 4]",
				"Samples: 4",
				"Area: 11.000000000"
			]
		);
		assert_eq!(
			(plain(600.0), plain(0.5), plain(-0.0)),
			("600".into(), "0.5".into(), "0".into())
		);
	}
}
