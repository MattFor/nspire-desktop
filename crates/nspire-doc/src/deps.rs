//! The reactivity graph of a problem (design §8.2): which variables each dependent reads, so that a change to a
//! variable recalculates exactly what uses it.
//!
//! Names are collected syntactically from the linear text and math trees, compared without case, so the graph
//! over-approximates (a built-in function name is an edge to nothing). Calculator history is not reactive.

use crate::apps::{App, Inline, Spreadsheet};
use crate::document::{PaneId, ProblemRef};
use nspire_math::MathNode;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Something that has to be recomputed when a variable changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dependent {
	/// Another variable (a function, program or expression that reads it).
	Variable(String),
	/// A math box on a Notes page, by its order on the page.
	MathBox {
		/// The pane.
		pane: PaneId,
		/// Index among the page's math boxes.
		index: usize,
	},
	/// A spreadsheet column: its formula reads the variable, or it is bound to the list.
	Column {
		/// The pane.
		pane: PaneId,
		/// Column index.
		column: usize,
	},
	/// A spreadsheet cell whose formula reads the variable.
	Cell {
		/// The pane.
		pane: PaneId,
		/// Column index.
		column: usize,
		/// Row, from 1.
		row: u32,
	},
	/// A whole pane (graphs and plots redraw as a unit).
	Pane(PaneId),
}

/// Variables → dependents for one problem.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DependencyGraph {
	edges: BTreeMap<String, BTreeSet<Dependent>>,
}

/// The names an expression reads (variables and called functions), lower-cased.
pub fn symbols(node: &MathNode) -> BTreeSet<String> {
	let mut out = BTreeSet::new();
	collect(node, &mut out);
	out
}

fn collect(n: &MathNode, out: &mut BTreeSet<String>) {
	match n {
		MathNode::Symbol(s) => {
			out.insert(s.to_lowercase());
		}
		MathNode::Call { name, args } => {
			out.insert(name.to_lowercase());
			args.iter().for_each(|a| collect(a, out));
		}
		MathNode::List(items) | MathNode::Statements(items) => items.iter().for_each(|a| collect(a, out)),
		MathNode::Command { args, .. } => args.iter().for_each(|a| collect(a, out)),
		MathNode::Matrix(rows) => rows.iter().flatten().for_each(|a| collect(a, out)),
		MathNode::Index { base, indices } => {
			collect(base, out);
			indices.iter().for_each(|a| collect(a, out));
		}
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => collect(arg, out),
		MathNode::Binary { lhs, rhs, .. } => {
			collect(lhs, out);
			collect(rhs, out);
		}
		MathNode::Define { target, body, .. } => {
			collect(target, out);
			collect(body, out);
		}
		MathNode::Block { lines, .. } => {
			for l in lines {
				if let Ok(n) = nspire_math::parse(l) {
					collect(&n, out);
				}
			}
		}
		MathNode::Number(_)
		| MathNode::Constant(_)
		| MathNode::Str(_)
		| MathNode::Unit(_)
		| MathNode::Void
		| MathNode::Missing
		| MathNode::Dms { .. } => {}
	}
}

/// Names read by linear text; spreadsheet formulas (`='x^2`) lose their `=` and quote marks first.
fn text_symbols(text: &str) -> BTreeSet<String> {
	let t = text.trim().strip_prefix('=').unwrap_or(text.trim()).replace('\'', "");
	nspire_math::parse(&t).map(|n| symbols(&n)).unwrap_or_default()
}

impl DependencyGraph {
	pub(crate) fn of(problem: &ProblemRef<'_>) -> DependencyGraph {
		let mut g = DependencyGraph::default();
		for v in problem.variables() {
			let mut names = text_symbols(&v.value);
			for p in v.params.iter().flat_map(|p| p.split(',')) {
				names.remove(&p.trim().to_lowercase());
			}
			names.remove(&v.name.to_lowercase());
			g.add(names, Dependent::Variable(v.name.clone()));
		}
		for page in problem.pages() {
			for pane in page.panes() {
				let id = pane.id();
				let Ok(app) = pane.app() else { continue };
				match app {
					App::Notes(n) => {
						let boxes = n.paragraphs.iter().flat_map(|p| &p.items).filter_map(|i| match i {
							Inline::Math(m) => Some(m),
							_ => None,
						});
						for (index, m) in boxes.enumerate() {
							let names = m.expr().map_or_else(|| text_symbols(m.text()), symbols);
							g.add(names, Dependent::MathBox { pane: id, index });
						}
					}
					App::Lists(s) => g.add_sheet(id, &s),
					App::Graphs(gr) => {
						let names = gr
							.objects
							.iter()
							.filter_map(|o| o.expr.as_deref())
							.flat_map(text_symbols)
							.collect();
						g.add(names, Dependent::Pane(id));
					}
					App::DataStats(d) => {
						let mut names: BTreeSet<String> = [&d.x, &d.y]
							.into_iter()
							.flatten()
							.chain(&d.attributes)
							.map(|n| n.trim().to_lowercase())
							.filter(|n| !n.is_empty())
							.collect();
						names.extend(
							d.plots
								.iter()
								.flat_map(|p| &p.expressions)
								.flat_map(|e| text_symbols(e)),
						);
						g.add(names, Dependent::Pane(id));
					}
					_ => {}
				}
			}
		}
		g
	}

	fn add_sheet(&mut self, pane: PaneId, sheet: &Spreadsheet) {
		for (column, c) in sheet.columns.iter().enumerate() {
			let mut names = c.formula.as_deref().map(text_symbols).unwrap_or_default();
			if let Some(n) = &c.name {
				names.insert(n.to_lowercase());
			}
			self.add(names, Dependent::Column { pane, column });
			for cell in &c.cells {
				if c.formula.is_none() {
					self.add(
						text_symbols(&cell.formula),
						Dependent::Cell {
							pane,
							column,
							row: cell.row,
						},
					);
				}
			}
		}
	}

	fn add(&mut self, names: BTreeSet<String>, dependent: Dependent) {
		for n in names {
			self.edges.entry(n).or_default().insert(dependent.clone());
		}
	}

	/// What reads `name` directly.
	pub fn dependents(&self, name: &str) -> Vec<&Dependent> {
		self.edges
			.get(&name.to_lowercase())
			.map(|s| s.iter().collect())
			.unwrap_or_default()
	}

	/// Everything to recompute after `changed` variables changed, following variables that read variables;
	/// in breadth-first order, each once.
	pub fn affected(&self, changed: &[&str]) -> Vec<Dependent> {
		let mut seen = BTreeSet::new();
		let mut out = Vec::new();
		let mut queue: VecDeque<String> = changed.iter().map(|n| n.to_lowercase()).collect();
		let mut visited: BTreeSet<String> = queue.iter().cloned().collect();
		while let Some(name) = queue.pop_front() {
			for d in self.edges.get(&name).into_iter().flatten() {
				if seen.insert(d.clone()) {
					out.push(d.clone());
				}
				if let Dependent::Variable(v) = d
					&& visited.insert(v.to_lowercase())
				{
					queue.push_back(v.to_lowercase());
				}
			}
		}
		out
	}

	/// The variable names something depends on.
	pub fn names(&self) -> impl Iterator<Item = &str> {
		self.edges.keys().map(String::as_str)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn symbols_and_text() {
		let s = symbols(&nspire_math::parse("f(x)+a[2]*{b,Sin(c)}").unwrap());
		assert_eq!(s.into_iter().collect::<Vec<_>>(), ["a", "b", "c", "f", "sin", "x"]);
		assert!(text_symbols("='x^2").contains("x"));
		assert!(text_symbols("=1/'x").contains("x"));
		assert!(text_symbols("((").is_empty());
	}
}
