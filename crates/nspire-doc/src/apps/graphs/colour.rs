//! Edit ▸ Color ▸ Line Color on one graph.

use super::super::{PALETTE, set_child_text};
use super::{
	Element, Error, Ns, child_mut, graph_id, id_of, invalid, object_mut, objs, objs_mut, parents, read, remove,
	set_sym_colour,
};

/// The colour a palette entry (`Navy` … `Black`) names. The file has it one step off: a fill in green, a text in blue.
pub fn palette_colour(name: &str) -> Option<u32> {
	let (_, fill, text) = PALETTE.iter().find(|p| p.0 == name)?;
	Some(fill & 0xFF_00FF | text & 0xFF00)
}

/// `rgb` as graph objects store it: one step off in red, as [`super::COLOURS`].
fn stored(rgb: u32) -> u32 {
	if rgb >> 16 == 0xFF {
		rgb - 0x1_0000
	} else {
		rgb + 0x1_0000
	}
}

/// TI's grey of a grid without a colour of its own.
pub const GRID_COLOUR: u32 = 0xDA_DADA;

/// The grid in the colour `rgb`.
pub(super) fn set_grid_colour(objs: &mut Element, ns: &Ns, rgb: u32) -> Result<(), Error> {
	if rgb > 0xFF_FFFF {
		return Err(invalid("no such colour"));
	}
	let grid = child_mut(objs, ns, "grid").ok_or_else(|| super::structure("Graphs page without gg:grid"))?;
	set_child_text(grid, ns, "acol", &stored(rgb).to_string(), &["grid_as"]);
	Ok(())
}

/// The palette's colour `name` as an object stores it, for its line or its fill.
pub(in crate::apps) fn object_colour(name: &str, fill: bool) -> Option<u32> {
	if fill {
		return PALETTE.iter().find(|p| p.0 == name).map(|p| p.1);
	}
	palette_colour(name).map(stored)
}

/// The colour a graph object's stored one shows.
pub fn shown_colour(file: u32) -> u32 {
	let rgb = PALETTE.iter().filter_map(|p| palette_colour(p.0));
	rgb.into_iter().find(|&c| stored(c) == file).unwrap_or(file)
}

/// Graph `name`, its label, its expressions and its variables in the colour `rgb`.
pub(super) fn set_colour(root: &mut Element, path: [usize; 2], ns: &Ns, name: &str, rgb: u32) -> Result<(), Error> {
	if rgb > 0xFF_FFFF {
		return Err(invalid("no such colour"));
	}
	let w = root.element_mut(&path).ok_or_else(|| super::structure("pane"))?;
	let all = objs(w, ns).ok_or_else(|| super::structure("Graphs page without objects"))?;
	let id = graph_id(all, ns, name).ok_or_else(|| invalid(format!("no graph {name}")))?;
	let graph = all.elements().find(|e| id_of(e, ns) == Some(id));
	let from = graph.map(|g| parents(g, ns)).unwrap_or_default();
	let mut ids = vec![id];
	for e in all.elements() {
		let label = ns.is(e, "label") && parents(e, ns) == [id];
		let expression = ns.is(e, "expression") && id_of(e, ns).is_some_and(|i| from.contains(&i));
		if label || expression {
			ids.extend(id_of(e, ns));
		}
	}
	let names = remove::variables(&read(w, ns), name);
	let text = stored(rgb).to_string();
	let all = objs_mut(w, ns)?;
	for id in ids {
		let Some(e) = object_mut(all, ns, id) else { continue };
		for key in ["alco", "acol", "atco"] {
			if let Some(c) = child_mut(e, ns, key) {
				c.set_text(&text);
			}
		}
	}
	for n in names {
		set_sym_colour(root, &n, rgb);
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::super::COLOURS;
	use super::*;

	#[test]
	fn colours_are_stored_as_ti_stores_its_seven() {
		for (rgb, file) in COLOURS {
			assert_eq!((stored(rgb), shown_colour(file)), (file, rgb));
		}
		let names = ["Navy", "Blue", "Orange", "Gray", "White", "Black"];
		let want = [0x80, 0xFF, 0xFF9933, 0x888888, 0xFFFFFF, 0];
		assert_eq!(names.map(|n| palette_colour(n).expect("in the palette")), want);
		assert_eq!(palette_colour("Teal"), None);
	}
}
