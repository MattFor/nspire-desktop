//! Damage to a document's XML for robustness tests, shared with the desktop's GUI suite (`#[path]`): elements
//! deleted, duplicated, moved or renamed, values swapped for huge, negative or empty ones, also inside the nested
//! r2dtotree a Notes page holds as text.

use nspire_doc::apps::{CalculatorEdit, GraphsEdit, HistoryEntry, Inline, MathBox, NotesEdit, Paragraph, chem_box};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::xml::{self, Element, Node};
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};
use nspire_tns::{Package, RawEntry};

/// A document with content in every view: a Notes page with math boxes with and without a stored result and a
/// chem box, a Calculator with history, Lists & Spreadsheet, Python, Program Editor, Lua and Graphs (two
/// functions) pages, a variable.
#[allow(clippy::unwrap_used)]
pub fn seed() -> Vec<u8> {
	let mut doc = Document::new(NewApp::Notes);
	let apps = [
		NewApp::Calculator,
		NewApp::Lists,
		NewApp::PythonEditor {
			name: "prog".into(),
			source: "print('hi')\n".into(),
		},
		NewApp::Program {
			name: "greet".into(),
			kind: nspire_math::BlockKind::Prgm,
		},
		NewApp::Lua {
			source: "function on.paint(gc) gc:drawString(\"hi\", 10, 10) end".into(),
		},
		NewApp::Graphs,
	];
	for (i, app) in apps.into_iter().enumerate() {
		let at = PageId {
			problem: 0,
			page: i + 1,
		};
		doc.apply(Edit::AddPage { at, app: Some(app) }).unwrap();
	}
	let pane = |page| PaneId {
		problem: 0,
		page,
		pane: 0,
	};
	let num = |s: &str| nspire_math::parse(s).unwrap();
	let items = vec![
		Inline::Math(MathBox::from_text("2/3+x").with_result(&num("2/3+x"), &num("2/3+x"), false)),
		Inline::Math(MathBox::from_text("√(4)")),
		chem_box(None, "H\u{2082}O"),
	];
	let edit = NotesEdit::InsertParagraph {
		index: 0,
		paragraph: Paragraph::new(items),
	};
	doc.apply(Edit::Notes { pane: pane(0), edit }).unwrap();
	for (i, d) in [("1/3", "0.333333"), ("x^2=4", "x^2=4")] {
		let edit = CalculatorEdit::Push(HistoryEntry::new(i, d).with_full(d));
		doc.apply(Edit::Calculator { pane: pane(1), edit }).unwrap();
	}
	for (name, f) in [("f1", "x^2"), ("f2", "1/(x-2)")] {
		let edit = GraphsEdit::SetFunction {
			name: name.into(),
			expr: num(f),
		};
		doc.apply(Edit::Graphs { pane: pane(6), edit }).unwrap();
	}
	let variable = Variable::new("a", VarKind::String, "\"x\"");
	doc.apply(Edit::SetVariable { problem: 0, variable }).unwrap();
	doc.save().unwrap()
}

/// `data` with XML entry `entry` (modulo their count) damaged by each `(op, a, b)` of `ops`; `None` when the
/// damaged XML cannot be encoded.
pub fn damaged(data: &[u8], entry: usize, ops: &[(u8, usize, usize)]) -> Option<Vec<u8>> {
	let mut pkg = Package::read(data).ok()?;
	let xml_entries: Vec<usize> = (0..pkg.entries.len())
		.filter(|&i| pkg.entries[i].name.ends_with(".xml"))
		.collect();
	let i = *xml_entries.get(entry % xml_entries.len().max(1))?;
	let mut d = xml::parse(&pkg.entries[i].xml().ok()?).ok()?;
	for &(op, a, b) in ops {
		mutate(&mut d.root, op, a, b);
	}
	pkg.entries[i] = RawEntry::new_xml(&pkg.entries[i].name, &d.to_xml(), None).ok()?;
	pkg.write().ok()
}

const NAMES: [&str; 14] = [
	"node",
	"leaf",
	"0el",
	"1rtline",
	"1para",
	"mbox",
	"attr",
	"out",
	"full",
	"0fraction",
	"card",
	"wdgt",
	"cursor",
	"r2dtotree",
];
const VALUES: [&str; 10] = [
	"",
	"-1",
	"0",
	"4294967296",
	"99999999999999999999",
	"NaN",
	"1e308",
	"&amp;",
	"<",
	"é∑",
];

/// Paths of every element below `e`, depth first.
fn paths(e: &Element, at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
	for (i, c) in e.children.iter().enumerate() {
		if let Node::Element(c) = c {
			at.push(i);
			out.push(at.clone());
			paths(c, at, out);
			at.pop();
		}
	}
}

/// One damaging change to the tree under `root`, chosen by `op`, `a` and `b`; text that holds XML (a Notes
/// page's r2dtotree) is damaged inside instead when `op` says so.
pub fn mutate(root: &mut Element, op: u8, a: usize, b: usize) {
	let mut all = Vec::new();
	paths(root, &mut Vec::new(), &mut all);
	if all.is_empty() {
		return;
	}
	let p = all[a % all.len()].clone();
	let (last, parent) = (p[p.len() - 1], &p[..p.len() - 1]);
	let Some(pe) = root.element_mut(parent) else { return };
	match op % 9 {
		0 => {
			pe.children.remove(last);
		}
		1 => {
			let c = pe.children[last].clone();
			pe.children.insert(last, c);
		}
		2 => {
			let Node::Element(e) = &mut pe.children[last] else {
				return;
			};
			e.name = NAMES[b % NAMES.len()].into();
		}
		3 => {
			let Node::Element(e) = &mut pe.children[last] else {
				return;
			};
			let n = e.attrs.len();
			if let Some(at) = e.attrs.get_mut(b % n.max(1)) {
				at.value = VALUES[b / 7 % VALUES.len()].into();
			}
		}
		4 => {
			let Node::Element(e) = &mut pe.children[last] else {
				return;
			};
			e.children = vec![Node::Text(VALUES[b % VALUES.len()].into())];
		}
		5 => {
			let Node::Element(e) = &mut pe.children[last] else {
				return;
			};
			e.children.clear();
		}
		6 => {
			// Move the element under another one outside it.
			let to = all[b % all.len()].clone();
			if to.starts_with(&p) {
				return;
			}
			let moved = pe.children.remove(last);
			// Removing shifted later siblings of `p`; a target path through them moves one place left.
			let mut to = to;
			if to.len() >= p.len() && to[..p.len() - 1] == p[..p.len() - 1] && to[p.len() - 1] > last {
				to[p.len() - 1] -= 1;
			}
			if let Some(t) = root.element_mut(&to) {
				let at = b % (t.children.len() + 1);
				t.children.insert(at, moved);
			}
		}
		7 => {
			let n = pe.children.len();
			pe.children.swap(last, b % n);
		}
		_ => {
			// Damage the XML held as text (np:fmtxt and the like).
			let Node::Element(e) = &mut pe.children[last] else {
				return;
			};
			for c in &mut e.children {
				if let Node::Text(t) = c {
					let inner = xml::unescape(t).into_owned();
					if let Ok(mut d) = xml::parse(&inner) {
						mutate(&mut d.root, (b % 8) as u8, b / 3, a / 5);
						*t = xml::escape(&d.root.to_xml()).into_owned();
						return;
					}
				}
			}
		}
	}
}
