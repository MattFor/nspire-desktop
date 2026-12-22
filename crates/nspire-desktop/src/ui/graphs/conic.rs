//! Analyze Graph ▸ Analyze Conics: a click on a conic shows its centre, foci, asymptotes and the rest. They are
//! worked out from the graph, so they follow it.

use gtk::prelude::*;
use nspire_doc::Edit;
use nspire_doc::apps::{ConicMark, ConicPart, Graphs, GraphsEdit, coordinate_text, point_text, shown_colour};
use nspire_geo::{Conic, Pt};
use nspire_plot::Viewport;

use super::{GraphsView, HANDHELD, MathView, Tool, gdk, pen};
use crate::model::conic::{self, Shapes};

/// A mark as drawn.
pub(super) struct Mark {
	pub mark: ConicMark,
	/// The equation beside each line, with the text it shows.
	equations: Vec<(String, MathView)>,
	number: Option<gtk::Label>,
	/// The coordinates beside each point, or the length beside each latus rectum.
	coordinates: Vec<gtk::Label>,
}

/// The centre of `c`, or a parabola's vertex: roots stand beside its coordinates.
fn middle(c: Conic) -> Pt {
	let vertex = || c.vertices().first().copied();
	c.centre().or_else(vertex).unwrap_or(Pt::new(0.0, 0.0))
}

/// Whether TI writes the coordinates beside the points of `part`.
fn has_coordinates(part: ConicPart) -> bool {
	matches!(part, ConicPart::Center | ConicPart::Vertices | ConicPart::Foci)
}

impl GraphsView {
	/// The colour of the lines of a conic that is graph `name`: TI's software lightens the graph's own.
	fn conic_colour(&self, name: &str) -> gdk::RGBA {
		let curves = self.curves.borrow();
		let relations = self.relations.borrow();
		let mut colours =
			(curves.iter().map(|c| (&c.name, c.colour))).chain(relations.iter().map(|r| (&r.name, r.colour)));
		let own = colours.find(|c| c.0 == name).and_then(|c| c.1);
		let c = own.unwrap_or(self.area.color());
		gdk::RGBA::new(c.red().max(0.2), c.green().max(0.2), c.blue().max(0.2), 1.0)
	}

	/// The conic drawn as `name`; `None` for a graph that is none.
	fn conic_of(&self, name: &str) -> Option<Conic> {
		if let Some(f) = self.function(Some(&name.to_owned())) {
			return conic::of(|x, y| y - f.eval(x));
		}
		let relations = self.relations.borrow();
		let r = relations.iter().find(|r| r.name == name)?;
		conic::of(|x, y| r.value(x, y))
	}

	/// The conic within reach of widget point `at`, and its graph's name.
	fn conic_at(&self, at: (f64, f64)) -> Option<(String, Conic)> {
		let curve = self.curve_at(at.0, at.1).map(|i| self.curves.borrow()[i].name.clone());
		let name = curve.or_else(|| self.relation_at(at).filter(|r| r.1).map(|r| r.0))?;
		let conic = self.conic_of(&name)?;
		Some((name, conic))
	}

	/// Starts an item: the next click picks the conic.
	pub(super) fn start_conic(&self, part: ConicPart) {
		self.end_trace();
		self.show_entry(false, true);
		self.conic_pick.take();
		self.set_tool(Tool::Conic(part));
	}

	/// What `part` of the conic under the pointer is, by name beside it.
	pub(super) fn conic_hover(&self, part: ConicPart, at: (f64, f64)) {
		self.pointer.set(Some(at));
		let picked = self.conic_pick.borrow().as_ref().map(|p| p.0.clone());
		let under = self.conic_at(at).filter(|(_, c)| conic::has(*c, part)).map(|g| g.0);
		let shown = picked.clone().or_else(|| under.clone());
		if *self.under.borrow() != shown {
			self.hover.set(
				self.curves
					.borrow()
					.iter()
					.position(|c| Some(&c.name) == shown.as_ref()),
			);
			*self.under.borrow_mut() = shown;
			self.area.queue_draw();
		}
		let text = match picked {
			// The number follows the pointer until a click or Enter places it.
			Some(name) => self
				.conic_of(&name)
				.and_then(|c| conic::value(c, part))
				.map(|v| self.conic_number(v)),
			None => under.map(|name| {
				let what = if name.starts_with(['e', 'E']) {
					"equation plot"
				} else {
					"graph"
				};
				format!("{what} {name}")
			}),
		};
		self.graph_tip.set_visible(text.is_some());
		if let Some(text) = text {
			self.graph_tip.set_label(&text);
			self.marks.move_(&self.graph_tip, at.0 + 12.0, (at.1 - 24.0).max(0.0));
		}
	}

	/// A click with an item: the conic, then for a number its place.
	pub(super) fn conic_click(&self, part: ConicPart, at: (f64, f64)) {
		let vp = self.viewport();
		let picked = self.conic_pick.take();
		if let Some((name, along)) = picked {
			let (x, y) = vp.from_px(at.0, at.1);
			return self.add_conic(&name, part, along, [x, y]);
		}
		let Some((name, c)) = self.conic_at(at).filter(|(_, c)| conic::has(*c, part)) else {
			return;
		};
		let (x, y) = vp.from_px(at.0, at.1);
		if part.is_number() {
			// A radius goes towards the click.
			let away = c.centre().map_or(Pt::new(1.0, 0.0), |m| Pt::new(x, y) - m);
			let along = if away.len() > 0.0 {
				away * (1.0 / away.len())
			} else {
				Pt::new(1.0, 0.0)
			};
			*self.conic_pick.borrow_mut() = Some((name, along));
			self.conic_hover(part, at);
			self.area.queue_draw();
		} else {
			self.add_conic(&name, part, Pt::new(1.0, 0.0), [x, y]);
		}
	}

	/// Enter with an item places its number at the pointer; `false` when nothing waits for a place.
	pub(super) fn conic_key(&self, key: gdk::Key) -> bool {
		let Tool::Conic(part) = self.tool.get() else {
			return false;
		};
		if !matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) || self.conic_pick.borrow().is_none() {
			return false;
		}
		let vp = self.viewport();
		self.conic_click(part, self.pointer.get().unwrap_or((vp.width / 2.0, vp.height / 2.0)));
		true
	}

	fn add_conic(&self, name: &str, part: ConicPart, along: Pt, at: [f64; 2]) {
		let Some(c) = self.conic_of(name) else {
			return;
		};
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		let shapes = conic::shapes(c, part, along);
		let mut points: Vec<[f64; 2]> = shapes.points.iter().map(|p| [p.x, p.y]).collect();
		points.extend(shapes.segments.iter().flatten().map(|p| [p.x, p.y]));
		if part == ConicPart::Radius {
			points.insert(0, [along.x, along.y]);
		}
		let w = self.window.get();
		let lines = shapes.lines.iter();
		let lengths = shapes.segments.iter().filter(|_| part == ConicPart::LatusRectum);
		let equations = lines
			.map(|l| (conic::equation(*l, middle(c)), conic::on_line(*l, at, [w.xmin, w.xmax])))
			.chain(lengths.map(|s| conic::length(*s)))
			.collect();
		let mark = ConicMark {
			id: 0,
			graph: name.to_owned(),
			part,
			points,
			equations,
			value: conic::value(c, part).map(|v| (v, at)),
		};
		let edit = Edit::Graphs {
			pane: self.pane,
			edit: GraphsEdit::AddConic(mark),
		};
		if tab.apply_from(edit, Some(self.pane)) {
			self.reload();
		}
		self.set_tool(Tool::Conic(part));
	}

	/// Take the page's marks from `graphs`.
	pub(super) fn reload_conics(&self, graphs: &Graphs) {
		for m in self.conics.take() {
			for (_, l) in &m.equations {
				self.marks.remove(l);
			}
			for l in m.number.iter().chain(&m.coordinates) {
				self.marks.remove(l);
			}
		}
		let marks = graphs.conics.iter().take(super::MAX_MARKS).map(|m| Mark {
			equations: m
				.equations
				.iter()
				.filter(|_| m.part.is_line())
				.map(|(text, _)| {
					let l = MathView::new(nspire_math::parse(text).ok().as_ref());
					let functions = graphs.functions.iter().map(|f| (&f.name, f.colour));
					let mut colours = functions.chain(graphs.relations.iter().map(|r| (&r.name, r.colour)));
					match colours.find(|c| *c.0 == m.graph).map(|c| shown_colour(c.1)) {
						None | Some(0) => {}
						Some(rgb) => l.add_css_class(&format!("graph-{rgb:06x}")),
					}
					l.set_visible(false);
					self.marks.put(&l, 0.0, 0.0);
					(text.clone(), l)
				})
				.collect(),
			number: m.value.map(|(v, _)| {
				let l = gtk::Label::new(Some(&self.conic_number(v)));
				l.set_visible(false);
				self.marks.put(&l, 0.0, 0.0);
				l
			}),
			coordinates: (0..if has_coordinates(m.part) || m.part == ConicPart::LatusRectum {
				2
			} else {
				0
			})
				.map(|_| {
					let l = gtk::Label::new(None);
					l.set_visible(false);
					self.marks.put(&l, 0.0, 0.0);
					l
				})
				.collect(),
			mark: m.clone(),
		});
		*self.conics.borrow_mut() = marks.collect();
	}

	/// A radius or an eccentricity as text.
	fn conic_number(&self, v: f64) -> String {
		conic::exact(v, 0.0, v.abs().max(1.0)).unwrap_or_else(|| coordinate_text(v, self.digits.get()))
	}

	/// The shapes of each mark whose graph shows, worked out anew.
	fn conic_shapes(&self, m: &ConicMark) -> Option<(Conic, Shapes)> {
		let c = self.conic_of(&m.graph)?;
		let along = m.points.first().map_or(Pt::new(1.0, 0.0), |p| Pt::new(p[0], p[1]));
		conic::has(c, m.part).then(|| (c, conic::shapes(c, m.part, along)))
	}

	pub(super) fn draw_conics(&self, cr: &gtk::cairo::Context, vp: &Viewport) {
		let fg = self.area.color();
		for m in self.conics.borrow().iter() {
			if let Some((_, shapes)) = self.conic_shapes(&m.mark) {
				draw(cr, vp, &shapes, m.mark.part, &fg, &self.conic_colour(&m.mark.graph));
			}
		}
		// A radius waits for the place of its number.
		if let (Tool::Conic(part), Some((name, along))) = (self.tool.get(), self.conic_pick.borrow().as_ref())
			&& let Some(c) = self.conic_of(name)
		{
			draw(
				cr,
				vp,
				&conic::shapes(c, part, *along),
				part,
				&fg,
				&self.conic_colour(name),
			);
		}
		// The points a click would put, as TI shows them before it.
		if let (Tool::Conic(part), Some(name)) = (self.tool.get(), self.under.borrow().as_ref())
			&& has_coordinates(part)
			&& let Some(c) = self.conic_of(name)
		{
			let shapes = conic::shapes(c, part, Pt::new(1.0, 0.0));
			draw(cr, vp, &shapes, part, &fg, &self.conic_colour(name));
		}
	}

	/// Put the equations and numbers where the document has them, a line's equation back on its line; coordinates hang
	/// `below` their point.
	pub(super) fn place_conics(&self, vp: &Viewport, below: f64) {
		let w = vp.window;
		for m in self.conics.borrow_mut().iter_mut() {
			let shapes = self.conic_shapes(&m.mark);
			let centre = shapes.as_ref().map_or(Pt::new(0.0, 0.0), |(c, _)| middle(*c));
			for (i, (shown, l)) in m.equations.iter_mut().enumerate() {
				let line = shapes.as_ref().and_then(|(_, s)| s.lines.get(i));
				l.set_visible(line.is_some());
				if let Some(line) = line {
					let text = conic::equation(*line, centre);
					if *shown != text {
						l.set_node(nspire_math::parse(&text).ok().as_ref());
						*shown = text;
					}
					let [x, y] = conic::on_line(*line, m.mark.equations[i].1, [w.xmin, w.xmax]);
					let (px, py) = vp.to_px(x, y);
					self.marks.move_(l, px.clamp(0.0, vp.width), py.clamp(0.0, vp.height));
				}
			}
			for (i, l) in m.coordinates.iter().enumerate() {
				let point = shapes.as_ref().and_then(|(_, s)| s.points.get(i));
				let segment = shapes.as_ref().and_then(|(_, s)| s.segments.get(i));
				let text = match (point, segment) {
					(Some(p), _) => {
						let at = [p.x, p.y];
						let text = conic::point(*p, centre).unwrap_or_else(|| point_text(at, &w, self.digits.get()));
						Some((text, at))
					}
					(None, s) => s.map(|s| conic::length(*s)),
				};
				if let Some((text, _)) = &text {
					l.set_label(text);
				}
				self.place_mark(l, text.map(|t| t.1), vp, below);
			}
			if let (Some(l), Some((_, at))) = (&m.number, m.mark.value) {
				let value = shapes.as_ref().and_then(|(c, _)| conic::value(*c, m.mark.part));
				l.set_visible(value.is_some());
				if let Some(v) = value {
					l.set_label(&self.conic_number(v));
					let (px, py) = vp.to_px(at[0], at[1]);
					self.marks.move_(l, px, py);
				}
			}
		}
	}

	/// The result whose point (`near`) or text (`on`) the pointer is at.
	pub(super) fn conic_result_at(
		&self,
		near: &dyn Fn(&[f64; 2]) -> bool,
		on: &dyn Fn(&gtk::Widget) -> bool,
	) -> Option<u32> {
		let conics = self.conics.borrow();
		let hit = conics.iter().find(|m| {
			m.equations.iter().any(|(_, l)| on(l.upcast_ref()))
				|| m.number.iter().chain(&m.coordinates).any(|l| on(l.upcast_ref()))
				|| self.conic_spots(m.mark.id).iter().any(near)
		})?;
		Some(hit.mark.id)
	}

	/// The points of result `id`, with the ends of its segments.
	pub(super) fn conic_spots(&self, id: u32) -> Vec<[f64; 2]> {
		let conics = self.conics.borrow();
		let shapes = conics
			.iter()
			.find(|m| m.mark.id == id)
			.and_then(|m| self.conic_shapes(&m.mark));
		let Some((_, s)) = shapes else {
			return Vec::new();
		};
		let ends = s.segments.iter().flatten();
		s.points.iter().chain(ends).map(|p| [p.x, p.y]).collect()
	}

	/// For tests: what Analyze Conics shows, the item with its points, equations and number.
	pub fn conic_texts(&self) -> Vec<String> {
		let conics = self.conics.borrow();
		let text = |m: &Mark| {
			let (_, s) = self.conic_shapes(&m.mark)?;
			let mut parts = vec![format!("{:?}", m.mark.part)];
			let at = |p: &Pt| format!("({}, {})", nspire_plot::number(p.x, 5), nspire_plot::number(p.y, 5));
			parts.extend(s.points.iter().map(at));
			parts.extend(s.segments.iter().map(|[a, b]| format!("{}-{}", at(a), at(b))));
			parts.extend(m.equations.iter().map(|e| e.0.clone()));
			parts.extend(m.number.iter().map(|l| l.text().to_string()));
			let shown = m.coordinates.iter().filter(|l| l.is_visible());
			parts.extend(shown.map(|l| format!("label {}", l.text())));
			Some(parts.join(" "))
		};
		conics.iter().filter_map(text).collect()
	}
}

/// `fg` is the colour of points with coordinates, `own` that of lines and of the ends of segments.
fn draw(cr: &gtk::cairo::Context, vp: &Viewport, s: &Shapes, part: ConicPart, fg: &gdk::RGBA, own: &gdk::RGBA) {
	let limit = 4.0 * (vp.width + vp.height);
	let px = |p: Pt| vp.to_px(p.x, p.y);
	let set = |c: &gdk::RGBA| cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
	set(own);
	pen(cr, 0, 1, false);
	let w = vp.window;
	let across = (w.xmax - w.xmin).hypot(w.ymax - w.ymin);
	let ends = s.lines.iter().map(|&(p, d)| {
		// As far as the window reaches from the line's point.
		let far = (p - Pt::new((w.xmin + w.xmax) / 2.0, (w.ymin + w.ymax) / 2.0)).len() + across;
		let d = d * (far / d.len());
		[p - d, p + d]
	});
	for [a, b] in ends.chain(s.segments.iter().copied()) {
		let ((ax, ay), (bx, by)) = (px(a), px(b));
		if [ax, ay, bx, by].iter().all(|v| v.is_finite() && v.abs() < 1e7) {
			cr.move_to(ax, ay);
			cr.line_to(bx, by);
		}
	}
	let _ = cr.stroke();
	set(if has_coordinates(part) { fg } else { own });
	let ends = s.segments.iter().flatten().filter(|_| part == ConicPart::LatusRectum);
	for p in s.points.iter().chain(ends) {
		let (x, y) = px(*p);
		if x.abs() <= limit && y.abs() <= limit {
			cr.new_sub_path();
			cr.arc(x, y, 2.0 * HANDHELD, 0.0, std::f64::consts::TAU);
		}
	}
	let _ = cr.fill();
	pen(cr, 0, 0, false);
}
