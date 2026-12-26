//! Attach: a text or label that hangs at the right of another one or below it. TI's software writes the rank of the
//! other text among all `text` and `label` objects of the page, from 1, in both: `tgtr` or `tgtb` in the one it hangs
//! on, `tgfr` or `tgfb` in the one that hangs. So an edit that adds or removes a text writes the ranks again.

use std::collections::{HashMap, HashSet};

use super::{
	Element, Error, Geometry, GeometryEdit, Node, Ns, Pt, Settings, automatic, child_mut, load, n, objs_mut, set_text,
	text_width,
};
use crate::{invalid, structure, sym};

/// The side of a text at which another one hangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
	/// Its left edge at the right edge of the other text, the tops level.
	Right,
	/// Its top at the bottom of the other text, the left edges level.
	Below,
}

/// A side with its field in the text that holds and in the one that hangs.
const SIDES: [(Side, &str, &str); 2] = [(Side::Right, "tgtr", "tgfr"), (Side::Below, "tgtb", "tgfb")];

/// Text `text` hangs at `side` of text `on`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Link {
	pub(super) on: u32,
	pub(super) side: Side,
	pub(super) text: u32,
}

fn is_ranked(e: &Element, ns: &Ns) -> bool {
	ns.is(e, "text") || ns.is(e, "label")
}

/// The links that both of their texts name.
pub(super) fn links(objs: &Element, ns: &Ns) -> Vec<Link> {
	let number = |e: &Element, k: &str| ns.text(e, k).and_then(|t| t.trim().parse::<usize>().ok());
	let texts: Vec<&Element> = objs.elements().filter(|e| is_ranked(e, ns)).collect();
	let id = |e: &Element| ns.text(e, "id").and_then(|t| t.trim().parse().ok());
	let mut hung = HashSet::new();
	let mut out = Vec::new();
	for (i, on) in texts.iter().enumerate() {
		for (side, holds, hangs) in SIDES {
			let rank = number(on, holds).filter(|r| *r > 0 && *r != i + 1);
			let Some(text) = rank.and_then(|r| texts.get(r - 1)) else {
				continue;
			};
			if number(text, hangs) == Some(i + 1)
				&& let (Some(on), Some(text)) = (id(on), id(text))
				&& hung.insert(text)
			{
				out.push(Link { on, side, text });
			}
		}
	}
	out
}

fn page_links(root: &mut Element, path: [usize; 2], ns: &Ns) -> Vec<Link> {
	let w = root.element_mut(&path);
	w.and_then(|w| Some(links(objs_mut(w, ns).ok()?, ns)))
		.unwrap_or_default()
}

/// Applies `edit` to the Geometry pane at `path`; `settings` are the document's ([`super::settings`]).
pub(crate) fn apply(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	edit: GeometryEdit,
	settings: Settings,
) -> Result<(), Error> {
	// These two write the links themselves.
	if matches!(edit, GeometryEdit::Attach { .. } | GeometryEdit::Detach { .. }) {
		return change(root, path, ns, edit, settings);
	}
	keep_attached(root, path, ns, settings, |root| {
		automatic::apply(root, path, ns, edit, settings)
	})
}

/// Attach and Detach.
pub(super) fn change(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	edit: GeometryEdit,
	settings: Settings,
) -> Result<(), Error> {
	let vars = sym::read(root);
	let page = |root: &mut Element| {
		let w = root.element_mut(&path);
		w.map(|w| load(w, ns, &vars, settings)).unwrap_or_default()
	};
	let places = |page: &Geometry| {
		let (fig, ti) = page.figure();
		page.texts(&fig.shapes(), &ti)
	};
	let before = page(root);
	let mut links = page_links(root, path, ns);
	match edit {
		GeometryEdit::Attach { text, on, side } => {
			if !before.handles(text).contains(&(on, side)) {
				return Err(invalid("the text cannot hang there"));
			}
			// The head of a group takes the others along.
			let text = before.group(text)[0];
			let link = Link { on, side, text };
			links.push(link);
			write(root, path, ns, settings, &links)?;
			if !page_links(root, path, ns).contains(&link) {
				return Err(structure("a text without its ranks"));
			}
		}
		GeometryEdit::Detach { id } => {
			let group = before.group(id);
			if group.len() < 2 {
				return Err(invalid("the text is not attached"));
			}
			links.retain(|l| !group.contains(&l.text));
			write(root, path, ns, settings, &links)?;
			// One that follows its object gets the distance to it that keeps its place.
			let (was, now) = (places(&before), places(&page(root)));
			for id in group {
				if let (Some((_, was)), Some((_, now))) = (was.get(&id), now.get(&id))
					&& was.dist(*now) > 1e-9
				{
					let by = *was - *now;
					let edit = GeometryEdit::MoveText { id, by: [by.x, by.y] };
					automatic::apply(root, path, ns, edit, settings)?;
				}
			}
		}
		_ => {}
	}
	Ok(())
}

/// Runs `edit`, which may add and remove texts of the page at `path`: each text hangs on the same one after it.
pub(crate) fn keep_attached(
	root: &mut Element,
	path: [usize; 2],
	ns: &Ns,
	settings: Settings,
	edit: impl FnOnce(&mut Element) -> Result<(), Error>,
) -> Result<(), Error> {
	let links = page_links(root, path, ns);
	edit(root)?;
	if links.is_empty() {
		return Ok(());
	}
	write(root, path, ns, settings, &links)
}

/// Gives the page `links` and no others, and puts each hung text beside its own.
fn write(root: &mut Element, path: [usize; 2], ns: &Ns, settings: Settings, links: &[Link]) -> Result<(), Error> {
	let vars = sym::read(root);
	let Some(w) = root.element_mut(&path) else {
		return Ok(());
	};
	let objs = objs_mut(w, ns)?;
	let id = |e: &Element| ns.text(e, "id").and_then(|t| t.trim().parse::<u32>().ok());
	let ranks: HashMap<u32, usize> = objs
		.elements()
		.filter(|e| is_ranked(e, ns))
		.enumerate()
		.filter_map(|(i, e)| Some((id(e)?, i + 1)))
		.collect();
	let mut fields: HashMap<(u32, &str), usize> = HashMap::new();
	for l in links {
		if let (Some(&on), Some(&text)) = (ranks.get(&l.on), ranks.get(&l.text)) {
			for (_, holds, hangs) in SIDES.iter().filter(|s| s.0 == l.side) {
				fields.insert((l.on, holds), text);
				fields.insert((l.text, hangs), on);
			}
		}
	}
	for e in objs.children.iter_mut().filter_map(Node::as_element_mut) {
		let Some(id) = id(e).filter(|id| ranks.contains_key(id)) else {
			continue;
		};
		for field in SIDES.iter().flat_map(|s| [s.1, s.2]) {
			let rank = fields.get(&(id, field)).copied().unwrap_or(0);
			set_text(e, ns, field, &rank.to_string());
		}
	}
	let page = load(w, ns, &vars, settings);
	let (fig, ti) = page.figure();
	let places = page.texts(&fig.shapes(), &ti);
	for e in objs_mut(w, ns)?.children.iter_mut().filter_map(Node::as_element_mut) {
		let hung = id(e).and_then(|id| page.objects.iter().find(|o| o.id == id && o.hung.is_some()));
		let Some((o, (_, at))) = hung.and_then(|o| Some((o, places.get(&o.id)?))) else {
			continue;
		};
		set_text(e, ns, "x", &n(at.x));
		set_text(e, ns, "y", &n(at.y));
		if o.param("px").is_some()
			&& let Some(c) = child_mut(e, ns, &o.constructor)
		{
			let [px, py] = page.to_graph([at.x, at.y]);
			set_text(c, ns, "px", &n(px));
			set_text(c, ns, "py", &n(py));
		}
	}
	Ok(())
}

impl Geometry {
	/// The texts that move with text `id`, from the head of the group; without links only `id`.
	pub fn group(&self, id: u32) -> Vec<u32> {
		let objects: HashMap<u32, &super::FigObject> = self.objects.iter().map(|o| (o.id, o)).collect();
		let (mut head, mut seen) = (id, HashSet::new());
		while seen.insert(head)
			&& let Some((on, _)) = objects.get(&head).and_then(|o| o.hung)
		{
			head = on;
		}
		let mut group = vec![head];
		let mut known = HashSet::from([head]);
		let mut i = 0;
		while let Some(&on) = group.get(i) {
			let hung = self.objects.iter().filter(|o| o.hung.is_some_and(|h| h.0 == on));
			group.extend(hung.map(|o| o.id).filter(|id| known.insert(*id)));
			i += 1;
		}
		group
	}

	/// Where the group of text `id` can hang: the other texts with a free side. One that hangs at the right of another
	/// has no place below.
	pub fn handles(&self, id: u32) -> Vec<(u32, Side)> {
		let is_text = |o: &&super::FigObject| matches!(o.class.as_str(), "text" | "label");
		if !self.object(id).is_some_and(|o| is_text(&o)) {
			return Vec::new();
		}
		let group = self.group(id);
		let used: HashSet<(u32, Side)> = self.objects.iter().filter_map(|o| o.hung).collect();
		let others = self.objects.iter().filter(is_text).filter(|o| !group.contains(&o.id));
		others
			.flat_map(|o| SIDES.map(|s| (o, s.0)))
			.filter(|(o, side)| *side == Side::Right || !matches!(o.hung, Some((_, Side::Right))))
			.map(|(o, side)| (o.id, side))
			.filter(|handle| !used.contains(handle))
			.collect()
	}

	/// Puts each hung text in `places` beside the text that holds it, from the head of its group on; `named` is the
	/// place of a point's name.
	pub(super) fn hang(
		&self,
		places: &mut HashMap<u32, (String, Pt)>,
		named: impl Fn(&super::FigObject) -> Option<Pt>,
	) {
		let mut held: HashMap<u32, Vec<(Side, u32)>> = HashMap::new();
		for (o, (on, side)) in self.objects.iter().filter_map(|o| Some((o, o.hung?))) {
			held.entry(on).or_default().push((side, o.id));
		}
		if held.is_empty() {
			return;
		}
		let objects: HashMap<u32, &super::FigObject> = self.objects.iter().map(|o| (o.id, o)).collect();
		let hangs = |id: &u32| objects.get(id).is_some_and(|o| o.hung.is_some());
		let mut next: Vec<u32> = held.keys().copied().filter(|id| !hangs(id)).collect();
		while let Some(id) = next.pop() {
			let (Some(on), Some(texts)) = (objects.get(&id), held.remove(&id)) else {
				continue;
			};
			let at = || named(on).or(on.at.map(|[x, y]| Pt::new(x, y)));
			let stored = || Some((on.text.clone()?, at()?));
			let Some((shown, at)) = places.get(&id).cloned().or_else(stored) else {
				continue;
			};
			let [mut w, h] = on.size;
			if on.text.as_ref() != Some(&shown) {
				w = text_width(&shown);
			}
			for (side, text) in texts {
				let to = match side {
					Side::Right => Pt::new(at.x + w, at.y),
					Side::Below => Pt::new(at.x, at.y - h),
				};
				let own = objects.get(&text).and_then(|o| o.text.clone()).unwrap_or_default();
				places.entry(text).or_insert((own, to)).1 = to;
				next.push(text);
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::apps::AppKind;
	use crate::{Document, Edit, NewApp, PaneId};

	const PANE: PaneId = PaneId {
		problem: 0,
		page: 0,
		pane: 0,
	};

	fn page(doc: &Document) -> Geometry {
		Geometry::of(&doc.pane(PANE).expect("pane")).expect("a Geometry page")
	}

	fn edit(doc: &mut Document, edit: GeometryEdit) -> u32 {
		doc.apply(Edit::Geometry { pane: PANE, edit }).expect("applies");
		page(doc).objects.iter().map(|o| o.id).max().expect("objects")
	}

	fn hung(doc: &Document, id: u32) -> (Option<(u32, Side)>, [f64; 2]) {
		let page = page(doc);
		let o = page.objects.iter().find(|o| o.id == id).expect("the text");
		(o.hung, o.at.expect("its place"))
	}

	/// Texts `second` with `third` at its right and `fourth` below, after a text that nothing hangs on; the ranks as
	/// TI's software writes them.
	fn attached(app: NewApp) -> (Document, [u32; 4]) {
		let mut doc = Document::new(app);
		let ids = ["first", "second", "third", "fourth"].map(|text| {
			let at = [40.0, 50.0];
			edit(&mut doc, GeometryEdit::AddText { at, text: text.into() })
		});
		let path = doc.pane_path(PANE).expect("path");
		let w = doc.problems[0].dom.root.element_mut(&path).expect("pane");
		let ns = AppKind::Graphs.ns(w).expect("namespace");
		let objs = objs_mut(w, &ns).expect("objects");
		let last = objs.elements().filter(|e| is_ranked(e, &ns)).count();
		let ranks = [
			("tgtr", last - 1),
			("tgtb", last),
			("tgfr", last - 2),
			("tgfb", last - 2),
		];
		for ((field, rank), id) in ranks.into_iter().zip([ids[1], ids[1], ids[2], ids[3]]) {
			let e = super::super::object_mut(objs, &ns, id).expect("the text");
			set_text(e, &ns, field, &rank.to_string());
		}
		(doc, ids)
	}

	#[test]
	fn a_page_without_a_figure_has_nothing_to_follow() {
		let mut doc = Document::new(NewApp::Graphs);
		let path = doc.pane_path(PANE).expect("path");
		let settings = super::super::settings(&doc);
		let root = &mut doc.problems[0].dom.root;
		let w = root.element_mut(&path).expect("pane");
		let ns = AppKind::Graphs.ns(w).expect("namespace");
		w.children.retain(|c| c.as_element().is_none_or(|e| !ns.is(e, "fig")));
		assert!(objs_mut(w, &ns).is_err());
		super::super::follow_graphs(root, path, &ns, settings).expect("no points");
		let stored = super::super::store_numbers(root, path, &ns, settings).expect("no numbers");
		assert!(stored.is_empty());
	}

	#[test]
	fn a_hung_text_stays_on_its_text_when_others_come_and_go() {
		for app in [NewApp::Geometry, NewApp::Graphs] {
			let (mut doc, [first, second, third, fourth]) = attached(app);
			let right = Some((second, Side::Right));
			let below = Some((second, Side::Below));
			let before = doc.pane(PANE).expect("pane").element().to_xml();
			let links = |doc: &Document| [third, fourth].map(|id| hung(doc, id).0);
			assert_eq!(links(&doc), [right, below]);
			edit(&mut doc, GeometryEdit::Delete(vec![first]));
			assert_eq!(links(&doc), [right, below]);
			let reopened = Document::open(&doc.save().expect("saves")).expect("opens");
			assert_eq!(links(&reopened), [right, below]);
			doc.undo().expect("undoes");
			assert_eq!(doc.pane(PANE).expect("pane").element().to_xml(), before);
			doc.redo().expect("redoes");
			assert_eq!(links(&doc), [right, below]);
			// The group goes with its head.
			edit(
				&mut doc,
				GeometryEdit::MoveText {
					id: second,
					by: [3.0, -2.0],
				},
			);
			let g = page(&doc);
			let head = g.objects.iter().find(|o| o.id == second).expect("the head");
			let ([x, y], [w, h]) = (head.at.expect("its place"), head.size);
			let near = |id: u32, to: [f64; 2]| {
				let at = hung(&doc, id).1;
				assert!((at[0] - to[0]).hypot(at[1] - to[1]) < 1e-9, "{at:?} is not {to:?}");
			};
			near(third, [x + w, y]);
			near(fourth, [x, y - h]);
			edit(&mut doc, GeometryEdit::Delete(vec![second]));
			assert_eq!(links(&doc), [None, None]);
		}
	}

	/// A function has a label, which counts among the texts, and a linked number changes the width of its text.
	#[test]
	fn a_hung_text_stays_when_a_function_goes_or_a_variable_changes() {
		use crate::apps::GraphsEdit;
		use crate::sym::{VarKind, Variable};
		let mut doc = Document::new(NewApp::Graphs);
		let function = GraphsEdit::SetFunction {
			name: "f1".into(),
			expr: nspire_math::parse("x").expect("an expression"),
		};
		let graphs = |edit| Edit::Graphs { pane: PANE, edit };
		let store = |value: &str| Edit::SetVariable {
			problem: 0,
			variable: Variable::new("a", VarKind::Number, value),
		};
		doc.apply(graphs(function)).expect("draws");
		doc.apply(store("2")).expect("stores");
		let on = edit(
			&mut doc,
			GeometryEdit::AddText {
				at: [40.0, 50.0],
				text: "2".into(),
			},
		);
		let text = edit(
			&mut doc,
			GeometryEdit::AddText {
				at: [40.0, 45.0],
				text: "text".into(),
			},
		);
		edit(
			&mut doc,
			GeometryEdit::Link {
				id: on,
				name: "a".into(),
			},
		);
		let side = Side::Right;
		edit(&mut doc, GeometryEdit::Attach { text, on, side });
		doc.apply(graphs(GraphsEdit::Remove("f1".into()))).expect("removes");
		let (link, before) = hung(&doc, text);
		assert_eq!(link, Some((on, side)));
		doc.apply(store("2.12345")).expect("stores");
		let (link, after) = hung(&doc, text);
		assert_eq!(link, Some((on, side)));
		assert!(after[0] > before[0] + 1.0, "{before:?} {after:?}");
	}

	#[test]
	fn attach_writes_what_ti_writes_and_detach_leaves_the_texts_in_place() {
		for app in [NewApp::Geometry, NewApp::Graphs] {
			let (raw, [first, second, third, fourth]) = attached(app.clone());
			let mut doc = Document::new(app);
			for (i, text) in ["first", "second", "third", "fourth"].into_iter().enumerate() {
				let at = [40.0, 50.0 - i as f64];
				edit(&mut doc, GeometryEdit::AddText { at, text: text.into() });
			}
			let ranks = |doc: &Document| {
				let xml = doc.pane(PANE).expect("pane").element().to_xml();
				let fields = SIDES.iter().flat_map(|s| [s.1, s.2]);
				let of = |f: &str| {
					let open = format!("<gg:{f}>");
					let values = xml.split(&open).skip(1);
					values
						.map(|v| v.split('<').next().unwrap_or_default().to_owned())
						.collect()
				};
				fields.map(of).collect::<Vec<Vec<String>>>()
			};
			let attach = |text: u32, on: u32, side: Side| Edit::Geometry {
				pane: PANE,
				edit: GeometryEdit::Attach { text, on, side },
			};
			doc.apply(attach(third, second, Side::Right)).expect("attaches");
			doc.apply(attach(fourth, second, Side::Below)).expect("attaches");
			assert_eq!(ranks(&doc), ranks(&raw));
			let of = |doc: &Document| page(doc).group(fourth);
			assert_eq!(of(&doc), [second, third, fourth]);
			// A side in use, the group itself, and the side below a text at the right hold nothing.
			let handles = page(&doc).handles(first);
			for (on, side, free) in [
				(second, Side::Right, false),
				(second, Side::Below, false),
				(third, Side::Right, true),
				(third, Side::Below, false),
				(fourth, Side::Right, true),
				(fourth, Side::Below, true),
			] {
				assert_eq!(handles.contains(&(on, side)), free, "{on} {side:?}");
			}
			assert!(doc.apply(attach(second, third, Side::Right)).is_err());
			assert!(doc.apply(attach(first, first, Side::Right)).is_err());
			let places = |doc: &Document| [second, third, fourth].map(|id| hung(doc, id).1);
			let before = places(&doc);
			// The head of the group hangs, and the others go along.
			doc.apply(attach(third, first, Side::Below)).expect("attaches");
			assert_eq!(of(&doc), [first, second, third, fourth]);
			assert_ne!(places(&doc), before);
			let before = places(&doc);
			edit(&mut doc, GeometryEdit::Detach { id: fourth });
			assert_eq!(of(&doc), [fourth]);
			assert_eq!(places(&doc), before);
			assert!(ranks(&doc).iter().flatten().all(|r| r == "0"));
		}
	}

	/// The text of a measurement that hangs on another text keeps its place when the figure moves, and when it is on its
	/// own again.
	#[test]
	fn the_text_of_a_measurement_hangs_too() {
		let mut doc = Document::new(NewApp::Geometry);
		let a = edit(&mut doc, GeometryEdit::AddPoint { at: [42.0, 50.0] });
		let b = edit(&mut doc, GeometryEdit::AddPoint { at: [48.0, 50.0] });
		let measure = GeometryEdit::Measure {
			kind: crate::apps::Measurement::Length,
			of: vec![a, b],
			at: None,
		};
		let length = edit(&mut doc, measure);
		let (at, text) = ([40.0, 45.0], "text".to_owned());
		let on = edit(&mut doc, GeometryEdit::AddText { at, text });
		let side = Side::Right;
		edit(&mut doc, GeometryEdit::Attach { text: length, on, side });
		let hung_at = hung(&doc, length);
		assert_eq!(hung_at.0, Some((on, side)));
		edit(&mut doc, GeometryEdit::Move(vec![(b, [48.0, 58.0])]));
		assert_eq!(hung(&doc, length), hung_at);
		edit(&mut doc, GeometryEdit::Detach { id: on });
		let (link, at) = hung(&doc, length);
		assert_eq!(link, None);
		assert!(
			(at[0] - hung_at.1[0]).hypot(at[1] - hung_at.1[1]) < 1e-9,
			"{at:?} {hung_at:?}"
		);
	}
}
