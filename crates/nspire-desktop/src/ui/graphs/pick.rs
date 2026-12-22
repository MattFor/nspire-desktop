//! The pointer on a graph or on a result of Analyze Graph: a click picks it, Delete or Backspace takes it off the page.

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};
use nspire_doc::Edit;
use nspire_doc::apps::{GraphsEdit, graph_pinned, palette_colour};
use std::rc::Rc;

use super::{EntryKind, GraphsView, HANDHELD, Tool};
use crate::model::graphsmenu;

/// What a click with the pointer picked.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Picked {
	/// A graph, by its first name.
	Graph(String),
	/// A result of Analyze Graph, by its object's id.
	Result(u32),
	/// Actions ▸ Select ▸ Grid.
	Grid,
}

impl GraphsView {
	/// The result whose text or point is at widget point `at`.
	fn result_at(&self, at: (f64, f64)) -> Option<u32> {
		let vp = self.viewport();
		let near = |&[x, y]: &[f64; 2]| {
			let (px, py) = vp.to_px(x, y);
			(px - at.0).hypot(py - at.1) <= 5.0 * HANDHELD
		};
		let on = |l: &gtk::Widget| {
			let (x, y) = self.marks.child_position(l);
			l.is_visible()
				&& (x..=x + f64::from(l.width())).contains(&at.0)
				&& (y..=y + f64::from(l.height())).contains(&at.1)
		};
		let point = |(p, l): &(_, gtk::Label)| {
			let p: &nspire_doc::apps::PointOfInterest = p;
			(near(&p.at) || on(l.upcast_ref())).then_some(p.id)
		};
		self.points
			.borrow()
			.iter()
			.find_map(point)
			.or_else(|| {
				let measures = self.measures.borrow();
				let hit = measures
					.iter()
					.find(|(m, l)| on(l.upcast_ref()) || self.spots(m).0.iter().any(near));
				hit.map(|(m, _)| m.id)
			})
			.or_else(|| self.conic_result_at(&near, &on))
	}

	/// A click with the pointer: picks what is there, or lets go.
	pub(super) fn pick(&self, at: (f64, f64)) {
		let graph = || {
			self.any_graph_at(at.0, at.1)
				.or_else(|| self.relation_at(at))
				.filter(|g| g.1)
		};
		let found = (self.result_at(at).map(Picked::Result)).or_else(|| graph().map(|g| Picked::Graph(g.0)));
		self.set_picked(found);
	}

	pub(super) fn set_picked(&self, picked: Option<Picked>) {
		// One of the two is selected: a colour or Delete goes to a selected object of the figure first.
		if picked.is_some()
			&& let Some(f) = self.figure()
		{
			f.deselect();
		}
		if *self.picked.borrow() == picked {
			return;
		}
		*self.picked.borrow_mut() = picked;
		self.hover_picked();
		self.area.queue_draw();
		// Edit ▸ Color follows, once the page is in place.
		let weak = Rc::downgrade(&self.0);
		glib::idle_add_local_once(move || {
			if let Some(w) = weak.upgrade().and_then(|v| v.tab.upgrade()).and_then(|t| t.window()) {
				w.update_actions();
			}
		});
	}

	/// After the page was read again, for whatever reason: what was `picked` stays so while it shows.
	pub(super) fn keep_picked(&self, picked: Option<Picked>) {
		let shows = match &picked {
			None => return,
			Some(Picked::Grid) => self.view.get().2 > 0,
			Some(Picked::Graph(name)) => self.shows_graph(name),
			Some(Picked::Result(id)) => {
				self.points.borrow().iter().any(|(p, _)| p.id == *id)
					|| self.measures.borrow().iter().any(|(m, _)| m.id == *id)
					|| self.conics.borrow().iter().any(|m| m.mark.id == *id)
			}
		};
		// Edit ▸ Color goes with it.
		*self.picked.borrow_mut() = picked;
		if shows {
			self.hover_picked();
		} else {
			self.set_picked(None);
		}
	}

	fn shows_graph(&self, name: &str) -> bool {
		let is = |n: &str, visible: bool| visible && n == name;
		self.curves.borrow().iter().any(|c| is(&c.name, c.visible))
			|| (self.params.borrow().iter()).any(|c| c.names.first().is_some_and(|n| is(n, c.visible)))
			|| self.relations.borrow().iter().any(|r| is(&r.name, r.visible))
			|| self.sequences.borrow().iter().any(|s| is(&s.name, s.visible))
			|| self.scatters.borrow().iter().any(|s| is(&s.name, s.visible))
			|| self.diffeq.solutions.borrow().iter().any(|s| is(&s.name, s.visible))
	}

	/// The picked function draws as the one under the pointer does.
	fn hover_picked(&self) {
		let picked = self.picked.borrow();
		let index = |name: &String| self.curves.borrow().iter().position(|c| c.name == *name);
		self.hover.set(match &*picked {
			Some(Picked::Graph(name)) => index(name),
			_ => None,
		});
	}

	/// Whether graph `name` is picked: it draws thick.
	pub(super) fn is_picked(&self, name: &str) -> bool {
		matches!(&*self.picked.borrow(), Some(Picked::Graph(n)) if n == name)
	}

	/// Delete and Backspace take what is picked off the page, Escape lets it go.
	pub(super) fn picked_key(&self, key: gdk::Key) -> bool {
		if self.picked.borrow().is_none() {
			return false;
		}
		match key {
			gdk::Key::Escape => self.set_picked(None),
			gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::BackSpace => self.delete_picked(),
			_ => return false,
		}
		true
	}

	fn edit_picked(&self, edit: GraphsEdit) {
		let Some(tab) = self.tab.upgrade().filter(|t| !t.is_read_only()) else {
			return;
		};
		if tab.apply_from(Edit::Graphs { pane: self.pane, edit }, Some(self.pane)) {
			self.reload();
		}
	}

	/// Take what is picked off the page, as one undo step.
	pub(super) fn delete_picked(&self) {
		let picked = self.picked.borrow().clone();
		match picked {
			Some(Picked::Graph(name)) => self.edit_picked(GraphsEdit::Remove(name)),
			Some(Picked::Result(id)) => self.edit_picked(GraphsEdit::RemoveResult(id)),
			Some(Picked::Grid) | None => {}
		}
	}

	pub(super) fn has_picked_grid(&self) -> bool {
		*self.picked.borrow() == Some(Picked::Grid)
	}

	/// Whether Edit ▸ Color ▸ Line Color has something to colour.
	pub fn takes_line_colour(&self) -> bool {
		self.has_picked_grid() || self.picked_graph().is_some()
	}

	/// The graph the pointer picked, by its first name.
	pub fn picked_graph(&self) -> Option<String> {
		match &*self.picked.borrow() {
			Some(Picked::Graph(name)) => Some(name.clone()),
			_ => None,
		}
	}

	pub(super) fn picked_hide(&self) {
		if let Some(name) = self.picked_graph() {
			self.edit_picked(GraphsEdit::SetVisible { name, visible: false });
		}
	}

	pub(super) fn picked_attributes(&self) {
		if let Some(name) = self.picked_graph() {
			self.ask_attributes(name);
		}
	}

	pub(super) fn picked_conditions(&self) {
		if let Some(name) = self.picked_graph() {
			self.ask_conditions(&name);
		}
	}

	/// Whether the graph `name` is pinned, or without a name the page.
	pub fn pinned(&self, name: Option<&str>) -> bool {
		let tab = self.tab.upgrade();
		tab.is_some_and(|t| t.doc.borrow().pane(self.pane).is_ok_and(|p| graph_pinned(&p, name)))
	}

	pub(super) fn toggle_pin(&self, name: Option<String>) {
		let on = !self.pinned(name.as_deref());
		self.edit_picked(GraphsEdit::Pin { name, on });
	}

	/// Edit Relation: the entry line with the picked graph.
	pub(super) fn picked_edit(&self) {
		let Some(name) = self.picked_graph() else { return };
		let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
		let kind = match &name[..name.len() - digits.len()] {
			"f" => EntryKind::Function,
			"x" => EntryKind::Parametric,
			"r" => EntryKind::Polar,
			"s" => EntryKind::Scatter,
			"rel" => EntryKind::Relation,
			"u" => EntryKind::Sequence,
			"p" => EntryKind::Custom,
			"e" => EntryKind::Template,
			"y" => EntryKind::DiffEq,
			_ => return,
		};
		if let Ok(slot) = digits.parse() {
			self.open_entry(kind, slot);
		}
	}

	/// Edit ▸ Color ▸ Line Color: the picked graph in the palette's colour `name`; it stays picked.
	pub fn set_line_colour(&self, name: &str) {
		let Some(rgb) = palette_colour(name) else { return };
		if self.has_picked_grid() {
			self.edit_picked(GraphsEdit::SetGridColour(rgb));
		} else if let Some(name) = self.picked_graph() {
			self.edit_picked(GraphsEdit::SetColour { name, rgb });
		}
	}

	/// A right click at widget point `at`: the menu of the graph or result there, or the page's.
	pub(super) fn context(&self, at: (f64, f64)) {
		if self.tool.get() != Tool::Pointer {
			return;
		}
		self.area.grab_focus();
		self.pick(at);
		let items = match &*self.picked.borrow() {
			Some(Picked::Graph(_)) => graphsmenu::GRAPH_CONTEXT,
			Some(Picked::Result(_)) => graphsmenu::RESULT_CONTEXT,
			Some(Picked::Grid) | None => graphsmenu::PAGE_CONTEXT,
		};
		let mut items = items.to_vec();
		if self.pinned(self.picked_graph().as_deref()) {
			crate::model::geometrymenu::unpin(&mut items);
		}
		let traced = self.figure().is_some_and(|f| f.has_trace());
		let menu = crate::ui::graphmenu::context(&items, graphsmenu::MENU, &|c| match c {
			"erase-trace" if !traced => "unavailable".into(),
			_ => graphsmenu::action(c),
		});
		let at = graphene::Point::new(at.0 as f32, at.1 as f32);
		if let Some(p) = self.area.compute_point(&self.root, &at) {
			crate::ui::popup_menu(self.root.upcast_ref(), &menu, p.x().into(), p.y().into());
		}
	}

	/// The Menu key: the menu where the pointer is, or in the middle.
	pub(super) fn context_at_pointer(&self) {
		let middle = (f64::from(self.area.width()) / 2.0, f64::from(self.area.height()) / 2.0);
		self.context(self.pointer.get().unwrap_or(middle));
	}

	/// The frame around a picked result's points.
	pub(super) fn draw_picked(&self, cr: &gtk::cairo::Context) {
		let Some(Picked::Result(id)) = *self.picked.borrow() else {
			return;
		};
		let vp = self.viewport();
		let mut spots: Vec<[f64; 2]> = Vec::new();
		spots.extend(
			self.points
				.borrow()
				.iter()
				.filter(|(p, _)| p.id == id)
				.map(|(p, _)| p.at),
		);
		spots.extend(
			self.measures
				.borrow()
				.iter()
				.filter(|(m, _)| m.id == id)
				.flat_map(|(m, _)| self.spots(m).0),
		);
		spots.extend(self.conic_spots(id));
		cr.set_line_width(1.0);
		for [x, y] in spots {
			let (px, py) = vp.to_px(x, y);
			let r = 4.0 * HANDHELD;
			cr.rectangle((px - r).round() + 0.5, (py - r).round() + 0.5, 2.0 * r, 2.0 * r);
		}
		let _ = cr.stroke();
	}

	/// For tests: whether something is picked.
	pub fn has_picked(&self) -> bool {
		self.picked.borrow().is_some()
	}
}
