//! The undo journal: every change is a primitive operation whose inverse is recorded, so undo and redo restore
//! the exact previous DOM (and therefore the exact previous bytes).

use crate::document::{File, ProblemData};
use crate::xml::{Element, Node};

/// Which XML entry a DOM operation addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
	Document,
	Problem(usize),
}

/// A DOM operation at a path of child indices below the entry's root element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DomOp {
	/// Replace the node at the path (`[]`: the root element).
	Replace(Node),
	/// Replace the start tag (name, attributes, form) of the element at the path, keeping its children.
	Tag(Element),
	/// Insert a child into the element at the path.
	Insert(usize, Node),
	/// Remove a child of the element at the path.
	Remove(usize),
}

/// One primitive, invertible operation.
#[derive(Debug, Clone)]
pub(crate) enum Op {
	Dom {
		target: Target,
		path: Vec<usize>,
		op: DomOp,
	},
	InsertProblem {
		index: usize,
		problem: Box<ProblemData>,
	},
	RemoveProblem {
		index: usize,
	},
	InsertFile {
		index: usize,
		file: File,
	},
	RemoveFile {
		index: usize,
	},
	ReplaceFile {
		index: usize,
		file: File,
	},
	Version(Option<[u8; 4]>),
}

/// A user action: the inverses of its operations in execution order.
#[derive(Debug, Clone, Default)]
pub(crate) struct Step {
	pub label: String,
	pub ops: Vec<Op>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Journal {
	pub undo: Vec<Step>,
	pub redo: Vec<Step>,
	/// The transaction being recorded, with its nesting depth.
	pub open: Option<(Step, usize)>,
	/// Attachments a Notes edit may have left without a reference, checked when the outermost transaction ends.
	pub sweep: Vec<String>,
	/// Pages whose numbers took a variable's value in this edit.
	pub moves: u32,
	/// The open transaction locked a variable: its end clears the history.
	pub locked: bool,
}

/// The DOM operations that turn `old` into `new`, valid when applied in order. Unchanged subtrees produce
/// nothing; a run of inserted or removed children becomes inserts or removes, so the journal stays small.
pub(crate) fn diff(path: &mut Vec<usize>, old: &Element, new: &Element, out: &mut Vec<(Vec<usize>, DomOp)>) {
	if !old.same_tag(new) {
		out.push((path.clone(), DomOp::Tag(new.tag())));
	}
	let (a, b) = (&old.children, &new.children);
	if a.len() == b.len() {
		// No comparison of whole subtrees here: each level above a change would compare its content once more.
		for (i, (x, y)) in a.iter().zip(b).enumerate() {
			path.push(i);
			match (x, y) {
				(Node::Element(x), Node::Element(y)) if x.name == y.name => diff(path, x, y, out),
				_ if x == y => {}
				_ => out.push((path.clone(), DomOp::Replace(y.clone()))),
			}
			path.pop();
		}
		return;
	}
	let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
	let max_suf = a.len().min(b.len()) - pre;
	let suf = a
		.iter()
		.rev()
		.zip(b.iter().rev())
		.take(max_suf)
		.take_while(|(x, y)| x == y)
		.count();
	// From the end, so that a long run of children moves only what follows it.
	for i in (pre..a.len() - suf).rev() {
		out.push((path.clone(), DomOp::Remove(i)));
	}
	for (i, n) in b[..b.len() - suf].iter().enumerate().skip(pre) {
		out.push((path.clone(), DomOp::Insert(i, n.clone())));
	}
}

/// Applies a DOM operation to `root`, returning its inverse; `None` when the path does not exist.
pub(crate) fn apply_dom(root: &mut Element, path: &[usize], op: DomOp) -> Option<DomOp> {
	match op {
		DomOp::Replace(node) => match path.split_last() {
			None => match node {
				Node::Element(e) => Some(DomOp::Replace(Node::Element(std::mem::replace(root, e)))),
				_ => None,
			},
			Some((&last, parents)) => {
				let slot = root.element_mut(parents)?.children.get_mut(last)?;
				Some(DomOp::Replace(std::mem::replace(slot, node)))
			}
		},
		DomOp::Tag(tag) => {
			let e = root.element_mut(path)?;
			Some(DomOp::Tag(e.swap_tag(tag)))
		}
		DomOp::Insert(i, node) => {
			let e = root.element_mut(path)?;
			(i <= e.children.len()).then(|| {
				e.children.insert(i, node);
				DomOp::Remove(i)
			})
		}
		DomOp::Remove(i) => {
			let e = root.element_mut(path)?;
			(i < e.children.len()).then(|| DomOp::Insert(i, e.children.remove(i)))
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::xml::parse;
	use proptest::prelude::*;

	fn check(old: &str, new: &str) -> usize {
		let (old, new) = (parse(old).unwrap().root, parse(new).unwrap().root);
		let mut ops = Vec::new();
		diff(&mut Vec::new(), &old, &new, &mut ops);
		let mut cur = old.clone();
		let mut inverses = Vec::new();
		for (path, op) in &ops {
			inverses.push((path.clone(), apply_dom(&mut cur, path, op.clone()).unwrap()));
		}
		assert_eq!(cur, new);
		for (path, op) in inverses.into_iter().rev() {
			apply_dom(&mut cur, &path, op).unwrap();
		}
		assert_eq!(cur, old);
		ops.len()
	}

	#[test]
	fn diffs_are_minimal_and_invertible() {
		assert_eq!(check("<a><b>1</b><c/></a>", "<a><b>1</b><c/></a>"), 0);
		assert_eq!(check("<a><b>1</b><c/></a>", "<a><b>2</b><c/></a>"), 1);
		assert_eq!(check("<a><b/><c/></a>", "<a><b/><x/><y/><c/></a>"), 2);
		assert_eq!(check("<a><b/><x/><y/><c/></a>", "<a><b/><c/></a>"), 2);
		assert_eq!(check("<a k=\"1\"><b/></a>", "<a k=\"2\"><b/></a>"), 1);
		assert_eq!(check("<a><b/></a>", "<z/>"), 2);
		check("<a>t<b/>u</a>", "<a>v<c>w</c></a>");
	}

	#[test]
	fn a_diff_costs_about_one_comparison() {
		// 20 000 cells on the innermost of 60 levels, before the change.
		let xml = |end: &str| {
			let cells: String = (0..20_000).map(|i| format!("<c><v>{i}</v></c>")).collect();
			format!("{}{cells}<v>{end}</v>{}", "<a>".repeat(60), "</a>".repeat(60))
		};
		let (old, new) = (parse(&xml("1")).unwrap().root, parse(&xml("2")).unwrap().root);
		let once = nspire_test::CpuInstant::now();
		assert!(old != new);
		let once = once.elapsed();
		let (start, mut ops) = (nspire_test::CpuInstant::now(), Vec::new());
		diff(&mut Vec::new(), &old, &new, &mut ops);
		assert_eq!(ops.len(), 1);
		assert!(
			start.elapsed() < once * 20,
			"{:?} for a diff, {once:?} for a comparison",
			start.elapsed()
		);
	}

	proptest! {
		#[test]
		fn random_diffs_round_trip(
			a in proptest::collection::vec(0u8..4, 0..8),
			b in proptest::collection::vec(0u8..4, 0..8),
		) {
			let xml = |v: &[u8]| format!("<r>{}</r>", v.iter().map(|k| format!("<e{k}><v>{k}</v></e{k}>")).collect::<String>());
			check(&xml(&a), &xml(&b));
		}
	}
}
