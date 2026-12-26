//! List commands: void handling, `count`, `countIf`, `sumIf`, `frequency`, `freqTable▶list`, `ifFn`, `shift`,
//! `rotate`, `SortA`/`SortD`, `seqn`.

use super::convert::{rotate_bits, shift_bits, wrap64};
use super::{Host, done, exact_integer, int_arg, integer};
use crate::engine::{free_names, substitute};
use crate::error::CasError;
use crate::giac::back::is_zero;
use nspire_math::eval::{NoEnvironment, Num, Value, evaluate, plus, times};
use nspire_math::format::DisplaySettings;
use nspire_math::{BinaryOp, Constant, MathNode, Number, PrefixOp};
use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};

/// The value of a number, a fraction or a constant such as π.
fn number(n: &MathNode) -> Option<f64> {
	match evaluate(n, &NoEnvironment, &DisplaySettings::default()) {
		Ok(Value::Number(x)) => Some(x.to_f64()),
		_ => None,
	}
}

pub(crate) fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	Ok(Some(match lower {
		"shift" | "rotate" => {
			let x = host.evaluate(args.first().ok_or_else(|| CasError::ti(930))?)?;
			let k = match args.get(1) {
				Some(a) => super::known(host, a)?
					.and_then(|v| match v {
						// Approximate mode makes 1. of a 1.
						Value::Number(Num::Approx(x)) if x.fract() == 0.0 && x.abs() < 9e15 => Some(x as i64),
						v => exact_integer(&v)?.to_i64(),
					})
					.ok_or_else(|| CasError::ti(260))?,
				None => -1,
			};
			shift_or_rotate(host, x, k, lower == "rotate")?
		}
		"count" => {
			let mut n = 0u64;
			for a in args {
				// Arguments arrive evaluated (an own command such as sign(0) may already be ±1).
				let v = match a {
					MathNode::Prefix {
						op: PrefixOp::PlusMinus,
						..
					} => a.clone(),
					other => host.evaluate(other)?,
				};
				n += flatten(&v).iter().filter(|e| is_numeric(e)).count() as u64;
			}
			MathNode::int(n)
		}
		"countif" | "sumif" => {
			let (list, criterion) = match args {
				[l, c, ..] => (host.evaluate(l)?, c),
				_ => return Err(CasError::ti(930)),
			};
			let items = flatten(&list);
			let sums = match args.get(2) {
				Some(s) => flatten(&host.evaluate(s)?),
				None => items.clone(),
			};
			if sums.len() != items.len() {
				return Err(CasError::ti(240));
			}
			let target = if mentions_placeholder(criterion) {
				None
			} else {
				Some(host.evaluate(criterion)?)
			};
			// Compared at TI's 14 digits.
			let shown = |host: &mut dyn Host, n: &MathNode| {
				let value = number(n).or_else(|| match n {
					MathNode::Str(_) => None,
					// π and √(2) too.
					n if !free_names(n).is_empty() => None,
					n => match host.concrete(n) {
						Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
						_ => None,
					},
				});
				value.map(|x| Value::Number(Num::Approx(x)).to_node())
			};
			let value = target.as_ref().and_then(|t| shown(host, t));
			let mut hits = Vec::new();
			for (item, s) in items.iter().zip(&sums) {
				let ok = match &target {
					// 3 and 3. are the same number.
					Some(t) => item == t || value.is_some() && shown(host, item) == value,
					None => {
						let test = substitute(criterion, "?", item);
						matches!(host.evaluate(&test), Ok(MathNode::Constant(Constant::True)))
					}
				};
				if ok {
					hits.push(s.clone());
				}
			}
			if lower == "countif" {
				MathNode::int(hits.len() as u64)
			} else {
				let total = hits
					.into_iter()
					.reduce(|a, b| MathNode::binary(BinaryOp::Add, a, b))
					.unwrap_or(MathNode::int(0));
				host.evaluate(&total)?
			}
		}
		"frequency" => {
			let [list, bins] = args else {
				return Err(super::arity(args, 2));
			};
			let items = host.concrete(list)?;
			let bins = super::num_list(host, bins)?;
			let mut counts = vec![0u64; bins.len() + 1];
			if let Value::List(items) = items {
				for it in items {
					if let Value::Number(n) = it {
						let x = n.to_f64();
						let k = bins.iter().position(|b| x <= *b).unwrap_or(bins.len());
						counts[k] += 1;
					}
				}
			}
			MathNode::List(counts.into_iter().map(MathNode::int).collect())
		}
		"freqtable\u{25B6}list" => {
			let [list, freq] = args else {
				return Err(super::arity(args, 2));
			};
			let items = flatten(&host.evaluate(list)?);
			let freq = super::num_list(host, freq)?;
			if freq.len() != items.len() {
				return Err(CasError::ti(240));
			}
			if freq.iter().any(|f| *f < 0.0 || f.fract() != 0.0) {
				return Err(CasError::ti(260));
			}
			if freq.iter().sum::<f64>() > super::MAX_LIST {
				return Err(CasError::ti(672));
			}
			let mut out = Vec::new();
			for (it, f) in items.into_iter().zip(freq) {
				if it != MathNode::Void {
					out.extend(std::iter::repeat_n(it, f as usize));
				}
			}
			MathNode::List(out)
		}
		"delvoid" => {
			let [list] = args else {
				return Err(super::arity(args, 1));
			};
			match host.evaluate(list)? {
				MathNode::List(items) => MathNode::List(items.into_iter().filter(|i| *i != MathNode::Void).collect()),
				_ => return Err(CasError::ti(90)),
			}
		}
		"isvoid" => {
			let [x] = args else { return Err(super::arity(args, 1)) };
			let v = match x {
				MathNode::Symbol(name) => host.recall(name).unwrap_or(MathNode::Void),
				other => host.evaluate(other)?,
			};
			let b = |n: &MathNode| {
				MathNode::Constant(if *n == MathNode::Void {
					Constant::True
				} else {
					Constant::False
				})
			};
			match &v {
				MathNode::List(items) => MathNode::List(items.iter().map(b).collect()),
				other => b(other),
			}
		}
		"iffn" => {
			let test = each_test(host, args.first().ok_or_else(|| CasError::ti(930))?)?;
			let branch = |host: &mut dyn Host, k: usize| -> Result<Option<MathNode>, CasError> {
				args.get(k).map(|a| host.evaluate(a)).transpose()
			};
			let (t, f, u) = (branch(host, 1)?, branch(host, 2)?, branch(host, 3)?);
			let pick = |v: &Option<MathNode>, k: usize| -> MathNode {
				match v {
					Some(MathNode::List(items)) => items.get(k).cloned().unwrap_or(MathNode::Constant(Constant::Undef)),
					Some(other) => other.clone(),
					None => MathNode::Constant(Constant::Undef),
				}
			};
			match test {
				MathNode::List(tests) => MathNode::List(
					tests
						.iter()
						.enumerate()
						.map(|(k, b)| match b {
							MathNode::Constant(Constant::True) => pick(&t, k),
							MathNode::Constant(Constant::False) => pick(&f, k),
							MathNode::Void if u.is_none() => MathNode::Void,
							_ => pick(&u, k),
						})
						.collect(),
				),
				MathNode::Constant(Constant::True) => pick(&t, 0),
				MathNode::Constant(Constant::False) => pick(&f, 0),
				_ => pick(&u, 0),
			}
		}
		_ => return Ok(None),
	}))
}

/// The condition of `ifFn`. It is about each element of a list, where a relation elsewhere compares the whole list;
/// one TI cannot decide ("a"<2.5) leaves its element undefined.
fn each_test(host: &mut dyn Host, n: &MathNode) -> Result<MathNode, CasError> {
	if let MathNode::Prefix { op: PrefixOp::Not, arg } = n {
		let not = |n| MathNode::Prefix {
			op: PrefixOp::Not,
			arg: Box::new(n),
		};
		return match each_test(host, arg)? {
			MathNode::List(l) => {
				(l.into_iter().map(|t| host.evaluate(&not(t))).collect::<Result<_, _>>()).map(MathNode::List)
			}
			t => host.evaluate(&not(t)),
		};
	}
	let MathNode::Binary { op, lhs, rhs } = n else {
		return host.evaluate(n);
	};
	let (l, r) = match op {
		BinaryOp::And | BinaryOp::Or | BinaryOp::Xor | BinaryOp::Nor | BinaryOp::Nand => {
			(each_test(host, lhs)?, each_test(host, rhs)?)
		}
		BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
			(host.evaluate(lhs)?, host.evaluate(rhs)?)
		}
		_ => return host.evaluate(n),
	};
	let len = match (&l, &r) {
		(MathNode::List(a), MathNode::List(b)) if a.len() != b.len() => return Err(CasError::ti(240)),
		(MathNode::List(a), _) | (_, MathNode::List(a)) => a.len(),
		_ => return host.evaluate(n),
	};
	let at = |n: &MathNode, k: usize| match n {
		MathNode::List(items) => items[k].clone(),
		other => other.clone(),
	};
	let mut out = Vec::with_capacity(len);
	for k in 0..len {
		out.push(match host.evaluate(&MathNode::binary(*op, at(&l, k), at(&r, k))) {
			Err(CasError::Ti(_)) => MathNode::Constant(Constant::Undef),
			v => v?,
		});
	}
	Ok(MathNode::List(out))
}

/// The columns of a list or matrix, `None` for anything else.
fn columns(n: MathNode) -> Option<Vec<Vec<MathNode>>> {
	match n {
		MathNode::List(items) => Some(vec![items]),
		MathNode::Matrix(rows) => {
			let width = rows.first().map_or(0, Vec::len);
			Some(
				(0..width)
					.map(|k| rows.iter().map(|r| r[k].clone()).collect())
					.collect(),
			)
		}
		_ => None,
	}
}

/// `mean`, `median`, `varSamp`, `varPop`, `stDevSamp` and `stDevPop` of numbers, with frequencies or without, exact
/// for exact numbers; a matrix gives a value for each column. `None`: a value is not a plain number.
pub(crate) fn summary(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let ([list] | [list, _]) = args else {
		return Err(super::arity(args, 1));
	};
	let list = host.evaluate(list)?;
	let matrix = matches!(list, MathNode::Matrix(_));
	let Some(values) = columns(list) else { return Ok(None) };
	let weights = match args.get(1) {
		Some(freq) => columns(host.evaluate(freq)?).ok_or_else(|| CasError::ti(90))?,
		None => values.iter().map(|c| vec![MathNode::int(1); c.len()]).collect(),
	};
	if weights.len() != values.len() || weights.iter().zip(&values).any(|(w, v)| w.len() != v.len()) {
		return Err(CasError::ti(240));
	}
	let settings = *host.settings();
	let value = |n: &MathNode| match evaluate(n, &NoEnvironment, &settings) {
		Ok(Value::Number(x)) => Ok(Some(x)),
		Ok(Value::Void) => Ok(None),
		_ => Err(()),
	};
	let mut out = Vec::new();
	for (values, weights) in values.iter().zip(&weights) {
		if lower == "median" && values.is_empty() {
			return Err(CasError::ti(230));
		}
		let mut data = Vec::new();
		for (v, w) in values.iter().zip(weights) {
			match (value(v), value(w)) {
				(_, Ok(Some(w))) if w.to_f64() < 0.0 => return Err(CasError::ti(260)),
				(Ok(Some(v)), Ok(Some(w))) => data.push((v, w)),
				(Ok(_), Ok(_)) => {}
				_ if lower == "median" && !crate::engine::free_names(v).is_empty() => return Err(CasError::ti(260)),
				_ => return Ok(None),
			}
		}
		out.push(one_summary(host, lower, data)?);
	}
	Ok(Some(match out.pop() {
		Some(v) if !matrix => v,
		last => MathNode::Matrix(vec![out.into_iter().chain(last).collect()]),
	}))
}

/// [`summary`] of numbers with their frequencies.
fn one_summary(host: &mut dyn Host, lower: &str, mut data: Vec<(Num, Num)>) -> Result<MathNode, CasError> {
	let total: f64 = data.iter().map(|(_, w)| w.to_f64()).sum();
	if lower != "mean" && data.iter().any(|(_, w)| w.to_f64().fract() != 0.0) {
		return Err(CasError::ti(260));
	}
	if lower == "median" {
		data.sort_by(|a, b| a.0.to_f64().total_cmp(&b.0.to_f64()));
		let at = |rank: f64| {
			let mut upto = 0.0;
			let found = data.iter().find(|(_, w)| {
				upto += w.to_f64();
				upto >= rank
			});
			found.map(|(v, _)| Value::Number(v.clone()).to_node())
		};
		let (Some(a), Some(b)) = (at((total / 2.0).ceil().max(1.0)), at((total / 2.0).floor() + 1.0)) else {
			return Ok(MathNode::Void);
		};
		let middle = MathNode::binary(BinaryOp::Add, a, b);
		return host.evaluate(&MathNode::binary(BinaryOp::Div, middle, MathNode::int(2)));
	}
	let sample = lower.ends_with("samp");
	if lower != "mean" {
		if data.len() < 2 {
			return Err(CasError::ti(230));
		}
		if total < if sample { 2.0 } else { 1.0 } {
			return Err(CasError::ti(260));
		}
	}
	if total == 0.0 {
		return Ok(MathNode::Constant(Constant::Undef));
	}
	let exact: Option<Vec<_>> = data
		.iter()
		.map(|pair| match pair {
			(Num::Exact(v), Num::Exact(w)) => Some((v, w)),
			_ => None,
		})
		.collect();
	let result = if let Some(data) = exact {
		let count = data.iter().fold(BigRational::zero(), |s, (_, w)| plus(&s, w));
		let sum = data
			.iter()
			.fold(BigRational::zero(), |s, (v, w)| plus(&s, &times(v, w)));
		let mean = sum / &count;
		Num::Exact(if lower == "mean" {
			mean
		} else {
			let squares = data.iter().fold(BigRational::zero(), |s, (v, w)| {
				let d = *v - &mean;
				plus(&s, &times(&times(&d, &d), w))
			});
			squares / if sample { count - BigRational::one() } else { count }
		})
	} else {
		let sum = |f: &dyn Fn(f64) -> f64| data.iter().map(|(v, w)| f(v.to_f64()) * w.to_f64()).sum::<f64>();
		let first = sum(&|v| v) / total;
		// Less the rounding error of the first mean.
		let mean = first + sum(&|v| v - first) / total;
		let result = if lower == "mean" {
			mean
		} else {
			sum(&|v| (v - mean).powi(2)) / if sample { total - 1.0 } else { total }
		};
		if data.iter().any(|(v, _)| matches!(v, Num::Far(_))) && !result.is_finite() {
			return Err(CasError::ti(830));
		}
		Num::Approx(result)
	};
	let result = Value::Number(result).to_node();
	if lower.starts_with("st") {
		return host.evaluate(&MathNode::call(nspire_math::SQRT, vec![result]));
	}
	Ok(result)
}

/// `sum` and `product` of the elements (or rows) from the second argument to the third.
pub(crate) fn partial(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let ([list, first] | [list, first, _]) = args else {
		return Ok(None);
	};
	let list = host.evaluate(list)?;
	let len = match &list {
		MathNode::List(items) => items.len(),
		MathNode::Matrix(rows) => rows.len(),
		MathNode::Number(_) => return Err(CasError::ti(90)),
		_ => return Ok(None),
	};
	let first = int_arg(host, first)?;
	let last = match args.get(2) {
		Some(last) => int_arg(host, last)?,
		None => len as i64,
	};
	if first < 1 || last < first || last > len as i64 {
		return Err(CasError::ti(260));
	}
	let range = first as usize - 1..last as usize;
	let part = match list {
		MathNode::List(items) => MathNode::List(items[range].to_vec()),
		MathNode::Matrix(rows) => MathNode::Matrix(rows[range].to_vec()),
		_ => return Ok(None),
	};
	host.evaluate(&MathNode::call(lower, vec![part])).map(Some)
}

/// TI's errors for the sizes that `list▶mat` and `dotP` refuse, and the matrices the engine has no answer for.
pub(crate) fn sizes(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	match args {
		[list, width @ ..] if lower == "list▶mat" && width.len() < 2 => match host.evaluate(list)? {
			MathNode::List(items) if items.is_empty() => Err(CasError::ti(230)),
			// The engine has no void element.
			MathNode::List(mut items) if items.contains(&MathNode::Void) => {
				let width = match width {
					[w] => super::num_arg(host, w)?,
					_ => items.len() as f64,
				};
				if !(1.0..=super::MAX_LIST).contains(&width) || width.fract() != 0.0 {
					return Err(CasError::ti(230));
				}
				let width = width as usize;
				items.resize(items.len().next_multiple_of(width), MathNode::int(0));
				Ok(Some(MathNode::Matrix(items.chunks(width).map(<[_]>::to_vec).collect())))
			}
			_ => Ok(None),
		},
		[matrix] if lower == "mat▶list" => match host.evaluate(matrix)? {
			MathNode::Matrix(rows) if rows.iter().flatten().any(|c| *c == MathNode::Void) => {
				Ok(Some(MathNode::List(rows.into_iter().flatten().collect())))
			}
			_ => Ok(None),
		},
		[vector] if lower == "unitv" => match host.evaluate(vector)? {
			MathNode::Matrix(rows) if rows.iter().flatten().all(is_zero) => Ok(Some(MathNode::Matrix(
				rows.iter()
					.map(|r| vec![MathNode::Constant(Constant::Undef); r.len()])
					.collect(),
			))),
			_ => Ok(None),
		},
		[a, b] => match (host.evaluate(a)?, host.evaluate(b)?) {
			(MathNode::List(a), MathNode::List(b)) if a.len() != b.len() => Err(CasError::ti(210)),
			(MathNode::List(a), MathNode::List(b)) if [&a, &b].iter().any(|l| l.contains(&MathNode::Void)) => {
				Ok(Some(MathNode::Void))
			}
			_ => Ok(None),
		},
		_ => Ok(None),
	}
}

/// `ΔList` of a list with a void element, or with fewer than two.
pub(crate) fn differences(host: &mut dyn Host, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let [list] = args else {
		return Err(super::arity(args, 1));
	};
	let MathNode::List(items) = host.evaluate(list)? else {
		return Ok(None);
	};
	if items.len() < 2 {
		return Err(CasError::ti(230));
	}
	if !items.contains(&MathNode::Void) {
		return Ok(None);
	}
	let mut out = Vec::with_capacity(items.len());
	for pair in items.windows(2) {
		out.push(if pair.contains(&MathNode::Void) {
			MathNode::Void
		} else {
			host.evaluate(&MathNode::binary(BinaryOp::Sub, pair[1].clone(), pair[0].clone()))?
		});
	}
	Ok(Some(MathNode::List(out)))
}

/// The elements of a list or matrix (or the value itself).
fn flatten(n: &MathNode) -> Vec<MathNode> {
	match n {
		MathNode::List(items) => items.iter().flat_map(flatten).collect(),
		MathNode::Matrix(rows) => rows.iter().flatten().cloned().collect(),
		other => vec![other.clone()],
	}
}

/// A real or complex number with no variables (what `count` counts).
fn is_numeric(n: &MathNode) -> bool {
	match n {
		MathNode::Number(_) | MathNode::Constant(Constant::Pi | Constant::E | Constant::I) => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => is_numeric(arg),
		MathNode::Binary {
			op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow,
			lhs,
			rhs,
		} => is_numeric(lhs) && is_numeric(rhs),
		MathNode::Call { name, args } => name == nspire_math::SQRT && args.iter().all(is_numeric),
		_ => false,
	}
}

fn mentions_placeholder(n: &MathNode) -> bool {
	let mut found = false;
	crate::engine::visit(n, &mut |c| found |= matches!(c, MathNode::Symbol(s) if s == "?"));
	found
}

fn shift_or_rotate(host: &mut dyn Host, x: MathNode, k: i64, rotate: bool) -> Result<MathNode, CasError> {
	match x {
		MathNode::List(items) => Ok(MathNode::List(move_items(
			items,
			k,
			rotate,
			MathNode::Constant(Constant::Undef),
		))),
		MathNode::Str(s) => {
			let chars: Vec<char> = s.chars().collect();
			let moved = move_items(chars, k, rotate, ' ');
			Ok(MathNode::Str(moved.into_iter().collect()))
		}
		other => {
			let v = super::known(host, &other)?;
			let i = v.and_then(|v| exact_integer(&v)).ok_or_else(|| CasError::ti(210))?;
			let n = wrap64(&i);
			Ok(integer(if rotate { rotate_bits(n, k) } else { shift_bits(n, k) }))
		}
	}
}

/// Shift (filling with `fill`) or rotate elements: positive `k` moves them left, negative right.
fn move_items<T: Clone>(items: Vec<T>, k: i64, rotate: bool, fill: T) -> Vec<T> {
	let n = items.len();
	if n == 0 {
		return items;
	}
	if rotate {
		let k = k.rem_euclid(n as i64) as usize;
		let mut v = items;
		v.rotate_left(k);
		return v;
	}
	(0..n)
		.map(|i| {
			let src = i as i64 + k;
			if (0..n as i64).contains(&src) {
				items[src as usize].clone()
			} else {
				fill.clone()
			}
		})
		.collect()
}

/// `SortA` / `SortD list1[, list2, …]`: sort the first list, rearrange the others the same way; voids go last.
pub(crate) fn sort(host: &mut dyn Host, args: &[MathNode], ascending: bool) -> Result<MathNode, CasError> {
	let names: Vec<&str> = args
		.iter()
		.map(|a| match a {
			MathNode::Symbol(s) => Ok(s.as_str()),
			_ => Err(CasError::ti(140)),
		})
		.collect::<Result<_, _>>()?;
	let lists: Vec<Vec<MathNode>> = names
		.iter()
		.map(|n| match host.recall(n) {
			Some(MathNode::List(items)) => Ok(items),
			Some(_) => Err(CasError::ti(90)),
			None => Err(CasError::ti(960)),
		})
		.collect::<Result<_, _>>()?;
	let Some(first) = lists.first() else {
		return Err(CasError::ti(930));
	};
	if lists.iter().any(|l| l.len() != first.len()) {
		return Err(CasError::ti(240));
	}
	let keys: Vec<Value> = first
		.iter()
		.map(|e| match host.concrete(e) {
			Ok(v @ (Value::Number(_) | Value::Str(_) | Value::Void)) => Ok(v),
			_ => Err(CasError::ti(210)),
		})
		.collect::<Result<_, _>>()?;
	let mut order: Vec<usize> = (0..first.len()).collect();
	order.sort_by(|&a, &b| {
		use std::cmp::Ordering::{Equal, Greater, Less};
		// Numbers, then texts.
		let up = match (&keys[a], &keys[b]) {
			(Value::Void, Value::Void) => return Equal,
			(Value::Void, _) => return Greater,
			(_, Value::Void) => return Less,
			(Value::Number(x), Value::Number(y)) => x.to_f64().total_cmp(&y.to_f64()),
			(Value::Str(x), Value::Str(y)) => nspire_math::eval::collate(x, y),
			(Value::Number(_), _) => Less,
			_ => Greater,
		};
		if ascending { up } else { up.reverse() }
	});
	for (name, list) in names.iter().zip(&lists) {
		host.store(name, MathNode::List(order.iter().map(|&k| list[k].clone()).collect()))?;
	}
	Ok(done())
}

/// `seqn(expr(u,n) [, initial terms [, nMax]])`: terms `u(1) … u(nMax)` of `u(n) = expr`.
pub(crate) fn seqn(host: &mut dyn Host, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let Some(expr) = args.first() else {
		return Err(CasError::ti(930));
	};
	let (initial, max) = match &args[1..] {
		[] => (Vec::new(), 255),
		[MathNode::List(init)] => (init.clone(), 255),
		[n] => (Vec::new(), int_arg(host, n)?),
		[MathNode::List(init), n, ..] => (init.clone(), int_arg(host, n)?),
		_ => return Err(CasError::ti(40)),
	};
	recurrence(host, expr, "n", "u", 1, max, &initial).map(Some)
}

/// `seqGen(expr, var, u, {start, end} [, initial terms])` for one sequence.
pub(crate) fn seq_gen(host: &mut dyn Host, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	if let [
		MathNode::List(exprs),
		MathNode::Symbol(var),
		MathNode::List(deps),
		range,
		rest @ ..,
	] = args
	{
		return system(host, exprs, var, deps, range, rest.first()).map(Some);
	}
	let [expr, MathNode::Symbol(var), MathNode::Symbol(dep), range, rest @ ..] = args else {
		return Err(CasError::ti(40));
	};
	let MathNode::List(bounds) = range else {
		return Err(CasError::ti(90));
	};
	let [lo, hi] = bounds.as_slice() else {
		return Err(CasError::ti(40));
	};
	let (lo, hi) = (int_arg(host, lo)?, int_arg(host, hi)?);
	let initial = match rest.first() {
		Some(MathNode::List(init)) => init.clone(),
		None => Vec::new(),
		Some(_) => return Err(CasError::ti(90)),
	};
	recurrence(host, expr, var, dep, lo, hi, &initial).map(Some)
}

/// Terms `dep(lo) … dep(hi)` of `dep(var) = expr`, where `expr` may use `dep(var-k)`.
fn recurrence(
	host: &mut dyn Host,
	expr: &MathNode,
	var: &str,
	dep: &str,
	lo: i64,
	hi: i64,
	initial: &[MathNode],
) -> Result<MathNode, CasError> {
	if hi < lo || hi - lo > 10_000 {
		return Err(CasError::ti(260));
	}
	let mut terms: Vec<MathNode> = Vec::new();
	for (k, n) in (lo..=hi).enumerate() {
		if let Some(t) = initial.get(k) {
			terms.push(host.evaluate(t)?);
			continue;
		}
		let body = replace_dep(expr, var, dep, &terms)?;
		let body = substitute(&body, var, &integer(n));
		terms.push(host.evaluate(&body)?);
	}
	Ok(MathNode::List(terms))
}

/// seqGen of a system: one row of terms per sequence, each step computed from the previous ones. Row i of the
/// initial matrix gives sequence i's first terms; `_` leaves a term to its formula.
fn system(
	host: &mut dyn Host,
	exprs: &[MathNode],
	var: &str,
	deps: &[MathNode],
	range: &MathNode,
	initial: Option<&MathNode>,
) -> Result<MathNode, CasError> {
	let deps = deps
		.iter()
		.map(|d| match d {
			MathNode::Symbol(s) => Ok(s.as_str()),
			_ => Err(CasError::ti(40)),
		})
		.collect::<Result<Vec<_>, _>>()?;
	if exprs.len() != deps.len() {
		return Err(CasError::ti(240));
	}
	let MathNode::List(bounds) = range else {
		return Err(CasError::ti(90));
	};
	let [lo, hi] = bounds.as_slice() else {
		return Err(CasError::ti(40));
	};
	let (lo, hi) = (int_arg(host, lo)?, int_arg(host, hi)?);
	if hi < lo || hi - lo > 10_000 {
		return Err(CasError::ti(260));
	}
	let init: Vec<Vec<MathNode>> = match initial {
		None => vec![Vec::new(); deps.len()],
		Some(MathNode::Matrix(rows)) => rows.clone(),
		Some(MathNode::List(items)) => items.iter().map(|i| vec![i.clone()]).collect(),
		Some(_) => return Err(CasError::ti(90)),
	};
	let mut terms: Vec<Vec<MathNode>> = vec![Vec::new(); deps.len()];
	for (step, n) in (lo..=hi).enumerate() {
		let mut next = Vec::new();
		for (i, e) in exprs.iter().enumerate() {
			if let Some(t) = init.get(i).and_then(|r| r.get(step))
				&& *t != MathNode::Void
			{
				next.push(host.evaluate(t)?);
				continue;
			}
			let mut body = e.clone();
			for (j, dep) in deps.iter().enumerate() {
				body = replace_dep(&body, var, dep, &terms[j])?;
			}
			next.push(host.evaluate(&substitute(&body, var, &integer(n)))?);
		}
		for (row, t) in terms.iter_mut().zip(next) {
			row.push(t);
		}
	}
	Ok(MathNode::Matrix(terms))
}

/// Replace `dep(var-k)` by the term computed `k` steps before the current one.
fn replace_dep(e: &MathNode, var: &str, dep: &str, terms: &[MathNode]) -> Result<MathNode, CasError> {
	if let MathNode::Call { name, args } = e
		&& name.eq_ignore_ascii_case(dep)
		&& args.len() == 1
	{
		let k = match &args[0] {
			MathNode::Binary {
				op: BinaryOp::Sub,
				lhs,
				rhs,
			} if matches!(lhs.as_ref(), MathNode::Symbol(s) if s.eq_ignore_ascii_case(var)) => match rhs.as_ref() {
				MathNode::Number(Number::Integer(k)) => k.to_string().parse::<usize>().unwrap_or(0),
				_ => return Err(CasError::ti(40)),
			},
			_ => return Err(CasError::ti(40)),
		};
		let len = terms.len();
		return terms
			.get(len.checked_sub(k).ok_or_else(|| CasError::ti(40))?)
			.cloned()
			.ok_or_else(|| CasError::ti(40));
	}
	crate::engine::map_children(e, |c| replace_dep(c, var, dep, terms))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn shifting_and_rotating_elements() {
		let v = vec![1, 2, 3, 4];
		assert_eq!(move_items(v.clone(), -1, true, 0), vec![4, 1, 2, 3]);
		assert_eq!(move_items(v.clone(), 1, true, 0), vec![2, 3, 4, 1]);
		assert_eq!(move_items(v.clone(), -2, true, 0), vec![3, 4, 1, 2]);
		assert_eq!(move_items(v.clone(), -1, false, 0), vec![0, 1, 2, 3]);
		assert_eq!(move_items(v.clone(), 2, false, 0), vec![3, 4, 0, 0]);
		assert_eq!(move_items(Vec::<i32>::new(), 3, true, 0), Vec::<i32>::new());
	}

	#[test]
	fn numeric_elements() {
		let p = |s: &str| nspire_math::parse(s).expect("parses");
		assert!(is_numeric(&p("1/2")));
		assert!(is_numeric(&p("3+4*@i")));
		assert!(!is_numeric(&p("x+5.")));
		assert!(!is_numeric(&p("\"hello\"")));
		assert!(!is_numeric(&p("undef")));
	}
}
