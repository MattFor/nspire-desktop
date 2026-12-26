//! The ranges in the formulas of one computation. Many cells read the same long column (`=a1/sum(a[])`): each value is
//! parsed once, not in the text of every formula.

use std::collections::HashMap;

use nspire_doc::apps::CELL_ERROR;
use nspire_math::{BinaryOp, Constant, MathNode, ParseError, PrefixOp};

use super::{Ref, cells_of, ref_value, stat_statement, substitute};

/// Starts the text in a list that stands for a range; from the private use area, so no formula has it.
const MARK: &str = "\u{F8FF}range";

/// Puts each list in the place of its mark.
fn fill(n: &mut MathNode, lists: &mut [Option<MathNode>]) {
	if let MathNode::List(items) = n
		&& let [MathNode::Str(mark)] = items.as_slice()
		&& let Some(i) = mark.strip_prefix(MARK).and_then(|i| i.parse::<usize>().ok())
		&& let Some(list) = lists.get_mut(i).and_then(Option::take)
	{
		*n = list;
		return;
	}
	match n {
		MathNode::List(v) | MathNode::Statements(v) => v.iter_mut().for_each(|c| fill(c, lists)),
		MathNode::Call { args, .. } | MathNode::Command { args, .. } => args.iter_mut().for_each(|c| fill(c, lists)),
		MathNode::Matrix(rows) => rows.iter_mut().flatten().for_each(|c| fill(c, lists)),
		MathNode::Index { base, indices } => {
			fill(base, lists);
			indices.iter_mut().for_each(|c| fill(c, lists));
		}
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => fill(arg, lists),
		MathNode::Binary { lhs, rhs, .. } => {
			fill(lhs, lists);
			fill(rhs, lists);
		}
		MathNode::Define { target, body, .. } => {
			fill(target, lists);
			fill(body, lists);
		}
		_ => {}
	}
}

/// The values of cells as the parser reads them, each with the text that it was read from.
#[derive(Default)]
pub(super) struct Cells(HashMap<(usize, u32), (String, Option<MathNode>)>);

impl Cells {
	/// What the parser makes of `formula` with the cells' values in it, and [`stat_statement`]'s group and whether it
	/// is such a command.
	pub(super) fn read(
		&mut self,
		formula: &str,
		values: &HashMap<(usize, u32), String>,
		last: &HashMap<usize, u32>,
	) -> (Result<MathNode, ParseError>, Option<String>, bool) {
		let statement = |text: String| match stat_statement(&text) {
			Some((t, group)) => (t, group, true),
			None => (text, None, false),
		};
		let mut marks = Vec::new();
		let (marked, _) = substitute(formula, |r| match r {
			Ref::Cell(..) => ref_value(r, values, last),
			_ => {
				marks.push(r);
				format!("{{\"{MARK}{}\"}}", marks.len() - 1)
			}
		});
		let (text, group, command) = statement(marked);
		let quick = nspire_math::parse(&text).ok().and_then(|mut n| {
			let lists = marks.iter().map(|&r| self.list(&cells_of(r, last), values));
			let mut lists: Vec<_> = lists.map(|l| l.map(Some)).collect::<Option<_>>()?;
			fill(&mut n, &mut lists);
			lists.iter().all(Option::is_none).then_some(n)
		});
		// The parser needs the text of all: `{a[],b[]}` is a matrix, a cell can hold more than a number, and an error
		// names what is wrong.
		let whole = || {
			let (text, _) = substitute(formula, |r| ref_value(r, values, last));
			nspire_math::parse(&statement(text).0)
		};
		(quick.map_or_else(whole, Ok), group, command)
	}

	/// The list that the parser makes of `cells`; `None` when one holds more than a number.
	fn list(&mut self, cells: &[(usize, u32)], values: &HashMap<(usize, u32), String>) -> Option<MathNode> {
		let items = cells.iter().map(|k| match values.get(k).filter(|v| !v.is_empty()) {
			None => Some(MathNode::Void),
			Some(v) if v.starts_with(CELL_ERROR) => Some(MathNode::Constant(Constant::Undef)),
			Some(v) => {
				let known = self.0.get(k).filter(|(text, _)| text == v);
				if let Some((_, n)) = known {
					return n.clone();
				}
				let n = nspire_math::parse(&format!("({v})")).ok().filter(is_number);
				self.0.insert(*k, (v.clone(), n.clone()));
				n
			}
		});
		items.collect::<Option<_>>().map(MathNode::List)
	}
}

fn is_number(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => is_number(arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => is_number(lhs) && is_number(rhs),
		_ => false,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_formula_reads_as_its_whole_text() {
		let mut values: HashMap<(usize, u32), String> = HashMap::new();
		let numbers = [
			"1",
			"\u{2212}2.5",
			"1/3",
			"\u{2212}7/4",
			"",
			"2.\u{F000}12",
			"1.E\u{2212}7",
			"0",
		];
		let others = [
			"x+1",
			"{1,2}",
			"\"a:b\"",
			"Error: Domain error",
			"\u{221A}(2)",
			"undef",
			"true",
			"[[1,2]]",
		];
		for r in 1..=40_u32 {
			let at = |all: &[&str]| all[(r as usize * 7 + 3) % all.len()].to_owned();
			values.insert((0, r), at(&numbers));
			values.insert((1, r), at(&others));
			values.insert((2, r), if r == 9 { "x".into() } else { r.to_string() });
		}
		let mut last: HashMap<usize, u32> = (0..3).map(|c| (c, 40)).collect();
		let mut cells = Cells::default();
		let formulas = [
			"=a1/sum(a1:a40)",
			"=mean(a[])+a2*sum(a3:a9)",
			"={a1:a3,a4:a6}",
			"={a1:a3}",
			"={a1:a3,a4:a7}",
			"=2a1:a3",
			"=a1:a4[2]^2",
			"=sum(b1:b9)+sum(a[])",
			"=sum(c1:c8)&\"a1:a3\"",
			"=sum(c1:c12)",
			"=OneVar(a[],1): CopyVar Stat., Stat1.",
			"=LinRegMx(a1:a40,c1:c40,1 ): CopyVar Stat.RegEqn,'f1: CopyVar Stat., Stat2.",
			"=sum(d[])",
			"=augment(d[],a1:c2)",
			"=sum(a1:a3",
			"=seq(a1:a9[k],k,1,3)|x=dim(a[])",
			"=when(sum(a1:a5)>3,a1:a2,a3:a4)",
			"=Define f(x)=x*sum(a1:a3)",
		];
		for round in 0..3 {
			for f in formulas {
				let (text, _) = substitute(f, |r| ref_value(r, &values, &last));
				let (text, group) = stat_statement(&text).unwrap_or((text, None));
				let read = cells.read(f, &values, &last);
				assert_eq!(read.0, nspire_math::parse(&text), "{f}, round {round}");
				assert_eq!(read.1, group, "{f}");
			}
			// A cell that changed is read again.
			values.insert((0, 2), format!("{round}.5"));
			values.insert((2, 9), "9".into());
			values.insert((0, 41), "3".into());
			last.insert(0, 41);
		}
		assert!(cells.list(&[(0, 1), (0, 5), (3, 1)], &values).is_some());
	}
}
