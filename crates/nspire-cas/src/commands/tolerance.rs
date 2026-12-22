//! `ref`, `rref`, `det` and `simult` with a tolerance. TI takes a computed element under it for 0 when the matrix has a
//! decimal, and leaves the tolerance unread in a matrix of exact numbers or names.

use super::{float, num_arg};
use crate::CasError;
use crate::commands::Host;
use nspire_math::MathNode;

/// How many arguments the function has with its tolerance.
fn with_tolerance(lower: &str) -> usize {
	if lower == "simult" { 3 } else { 2 }
}

/// The answer of a call with a tolerance; `None` for one without.
pub(crate) fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	if args.len() != with_tolerance(lower) {
		return Ok(None);
	}
	let (tolerance, args) = (&args[args.len() - 1], &args[..args.len() - 1]);
	let parts = args.iter().map(|a| host.evaluate(a)).collect::<Result<Vec<_>, _>>()?;
	let decimals = parts.iter().any(crate::engine::contains_float);
	let numbers = parts.iter().map(|p| decimal_rows(host, p)).collect::<Option<Vec<_>>>();
	let (Some(mut numbers), true) = (numbers, decimals) else {
		return host.evaluate(&MathNode::call(lower, parts)).map(Some);
	};
	let tolerance = num_arg(host, tolerance)?.abs();
	let size = numbers[0].len();
	let square = numbers[0].iter().all(|r| r.len() == size);
	match lower {
		"det" if !square => return Err(CasError::ti(230)),
		"simult" if !square || numbers[1].len() != size => return Err(CasError::ti(if square { 240 } else { 230 })),
		_ => {}
	}
	let right = if lower == "simult" { numbers.pop() } else { None };
	let mut m = numbers.swap_remove(0);
	for (row, b) in m.iter_mut().zip(right.into_iter().flatten()) {
		row.extend(b);
	}
	let columns = if lower == "simult" { size } else { m[0].len() };
	let (rank, det) = eliminate(&mut m, columns, tolerance, lower != "ref" && lower != "det");
	if lower == "det" {
		return Ok(Some(float(det)));
	}
	if lower == "simult" {
		if rank < size {
			return Err(CasError::ti(890));
		}
		for row in &mut m {
			row.drain(..size);
		}
	}
	Ok(Some(MathNode::Matrix(
		m.into_iter()
			.map(|r| r.into_iter().map(|v| float(if v == 0.0 { 0.0 } else { v })).collect())
			.collect(),
	)))
}

/// A matrix of real numbers.
fn decimal_rows(host: &mut dyn Host, n: &MathNode) -> Option<Vec<Vec<f64>>> {
	let MathNode::Matrix(rows) = n else { return None };
	let mut out = Vec::with_capacity(rows.len());
	for row in rows {
		out.push(
			row.iter()
				.map(|c| num_arg(host, c).ok().filter(|v| v.is_finite()))
				.collect::<Option<Vec<_>>>()?,
		);
	}
	(!out.is_empty() && !out[0].is_empty()).then_some(out)
}

/// Row echelon form over the first `columns`, reduced when `back` is set: the rank and the determinant.
fn eliminate(m: &mut [Vec<f64>], columns: usize, tolerance: f64, back: bool) -> (usize, f64) {
	let (mut rank, mut det) = (0, 1.0);
	for c in 0..columns {
		if rank == m.len() {
			break;
		}
		let best = (rank..m.len()).fold(rank, |b, r| if m[r][c].abs() > m[b][c].abs() { r } else { b });
		if m[best][c] == 0.0 {
			det = 0.0;
			continue;
		}
		if best != rank {
			m.swap(best, rank);
			det = -det;
		}
		let pivot = m[rank][c];
		det *= pivot;
		m[rank].iter_mut().for_each(|v| *v /= pivot);
		m[rank][c] = 1.0;
		let row = m[rank].clone();
		for r in (0..m.len()).filter(|&r| r > rank || back && r < rank) {
			let factor = m[r][c];
			if factor == 0.0 {
				continue;
			}
			for (k, v) in m[r].iter_mut().enumerate() {
				*v -= factor * row[k];
				if k < columns && v.abs() < tolerance {
					*v = 0.0;
				}
			}
			m[r][c] = 0.0;
		}
		rank += 1;
	}
	(rank, det)
}
