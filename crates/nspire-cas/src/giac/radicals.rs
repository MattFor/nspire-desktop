//! Exact numbers with roots in an engine result, worked out as TI does (Giac leaves most of them as they came).
//!
//! - Like roots add up: `3*√(3)-2*√(3)` is `√(3)`, `√(2)*x+x` is `(√(2)+1)*x`.
//! - Powers of a sum of square roots, and products of sums with a root in common, multiply out: `(√(2)+1)^2` is
//!   `2*√(2)+3`. `(√(3)+1)*√(2)` stays.
//! - A denominator has no roots: `1/(√(2)+1)` is `√(2)-1`.

use super::tree::Tree;
use num_bigint::BigInt;
use num_rational::{BigRational, Ratio};
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// A product of prime powers with exponents between 0 and 1, the largest prime first; empty for 1.
pub(crate) type Root = Vec<(u64, Ratio<i128>)>;

/// A sum of rational multiples of roots, in TI's order (the root with the largest prime first, the rational term last).
type Radical = BTreeMap<Reverse<Root>, BigRational>;

/// Sums and powers above these sizes stay as they are.
const MAX_TERMS: usize = 32;
const MAX_POWER: i128 = 64;
/// The largest index of a root: every sum of such exponents fits an `i128`.
const MAX_INDEX: i128 = 64;

/// Prime factors are looked for up to here.
const MAX_PRIME: u64 = 100_000;

/// The prime factors of `n`, the largest first; `None` when a factor is too large to split.
fn primes(n: &BigInt) -> Option<Vec<(u64, i128)>> {
	let mut n = n.to_u64().filter(|n| *n > 0)?;
	let mut out = Vec::new();
	let mut p = 2;
	while p <= MAX_PRIME && p * p <= n {
		let mut k = 0;
		while n % p == 0 {
			n /= p;
			k += 1;
		}
		if k > 0 {
			out.push((p, k));
		}
		p += 1;
	}
	if n > 1 {
		// No factor up to there: a prime below its square.
		if n > MAX_PRIME * MAX_PRIME {
			return None;
		}
		out.push((n, 1));
	}
	out.reverse();
	Some(out)
}

/// The order of a root among the constant terms of a sum, for a whole `n` under it: √(5), √(6), √(3), 2^(2/3), √(2).
pub(crate) fn root_key(n: &BigInt, exponent: Ratio<i128>) -> Root {
	match primes(n) {
		Some(p) => p.into_iter().map(|(p, k)| (p, exponent * k)).collect(),
		None => vec![(n.to_u64().unwrap_or(u64::MAX), exponent)],
	}
}

/// `coefficient * Π p^e` with every exponent brought between 0 and 1.
fn monomial(mut coefficient: BigRational, powers: impl IntoIterator<Item = (u64, Ratio<i128>)>) -> (Root, BigRational) {
	let mut all: BTreeMap<Reverse<u64>, Ratio<i128>> = BTreeMap::new();
	for (p, e) in powers {
		*all.entry(Reverse(p)).or_insert_with(Ratio::zero) += e;
	}
	let mut root = Vec::new();
	for (Reverse(p), e) in all {
		let whole = e.floor().to_integer();
		coefficient *= num_traits::pow::Pow::pow(BigRational::from_integer(p.into()), whole as i32);
		let e = e - whole;
		if !e.is_zero() {
			root.push((p, e));
		}
	}
	(root, coefficient)
}

fn add(sum: &mut Radical, root: Root, c: BigRational) {
	let key = Reverse(root);
	let total = sum.remove(&key).unwrap_or_else(BigRational::zero) + c;
	if !total.is_zero() {
		sum.insert(key, total);
	}
}

fn times(a: &Radical, b: &Radical) -> Option<Radical> {
	let mut out = Radical::new();
	for (Reverse(r), c) in a {
		for (Reverse(q), d) in b {
			let (root, c) = monomial(c * d, r.iter().chain(q).copied());
			add(&mut out, root, c);
		}
	}
	(out.len() <= MAX_TERMS).then_some(out)
}

fn constant(c: BigRational) -> Radical {
	let mut out = Radical::new();
	add(&mut out, Root::new(), c);
	out
}

fn square_roots(n: &Radical) -> bool {
	n.keys().all(|Reverse(r)| r.iter().all(|(_, e)| *e.denom() == 2))
}

/// `1/n` for a sum of square roots: times the conjugate of each prime, until the denominator is rational.
fn inverse(n: &Radical) -> Option<Radical> {
	let mut top = constant(BigRational::one());
	let mut below = n.clone();
	while let Some(p) = below.keys().find_map(|Reverse(r)| r.first().map(|(p, _)| *p)) {
		let conjugate = below
			.iter()
			.map(|(Reverse(r), c)| {
				let odd = r.iter().any(|(q, _)| *q == p);
				(Reverse(r.clone()), if odd { -c.clone() } else { c.clone() })
			})
			.collect();
		top = times(&top, &conjugate)?;
		below = times(&below, &conjugate)?;
	}
	let d = below.values().next()?.recip();
	times(&top, &constant(d))
}

/// `n^k` for one term or a sum of square roots; TI keeps `(2^(1/3)+1)^2`.
fn power_of(n: &Radical, k: i128) -> Option<Radical> {
	if k == 1 {
		return Some(n.clone());
	}
	if k.abs() > MAX_POWER || n.is_empty() {
		return None;
	}
	if let Some((root, c)) = single(n) {
		let c = num_traits::pow::Pow::pow(c.clone(), k as i32);
		let (root, c) = monomial(c, root.iter().map(|(p, e)| (*p, e * k)));
		return Some(Radical::from([(Reverse(root), c)]));
	}
	if !square_roots(n) {
		return None;
	}
	let base = if k < 0 { inverse(n)? } else { n.clone() };
	(0..k.abs()).try_fold(constant(BigRational::one()), |acc, _| times(&acc, &base))
}

/// The single term of a number: (root, coefficient).
fn single(n: &Radical) -> Option<(&Root, &BigRational)> {
	match n.len() {
		1 => n.iter().next().map(|(Reverse(r), c)| (r, c)),
		_ => None,
	}
}

/// `n^e` for one positive term and a fractional exponent.
fn root_of(n: &Radical, e: Ratio<i128>) -> Option<Radical> {
	let (root, c) = single(n)?;
	if !c.is_positive() {
		return None;
	}
	let mut powers: Vec<_> = root.iter().map(|(p, k)| (*p, k * e)).collect();
	powers.extend(primes(c.numer())?.into_iter().map(|(p, k)| (p, e * k)));
	powers.extend(primes(c.denom())?.into_iter().map(|(p, k)| (p, -e * k)));
	if powers.iter().any(|(_, e)| *e.denom() > MAX_INDEX) {
		return None;
	}
	let (root, c) = monomial(BigRational::one(), powers);
	let mut out = Radical::new();
	add(&mut out, root, c);
	Some(out)
}

fn exponent(t: &Tree) -> Option<Ratio<i128>> {
	match t {
		Tree::Int(v) => Some(Ratio::from_integer(v.to_i64()?.into())),
		Tree::Rat(n, d) => {
			let (n, d) = (n.to_i128()?, d.to_i128()?);
			(d.abs() <= MAX_INDEX && n.abs() < 1000).then(|| Ratio::new(n, d))
		}
		Tree::Op(o, a) if o == "-" && a.len() == 1 => Some(-exponent(&a[0])?),
		_ => None,
	}
}

fn int(v: impl Into<BigInt>) -> Tree {
	Tree::Int(v.into())
}

fn op(name: &str, args: Vec<Tree>) -> Tree {
	Tree::Op(name.into(), args)
}

fn rational(c: &BigRational) -> Tree {
	if c.is_integer() {
		Tree::Int(c.to_integer())
	} else {
		Tree::Rat(c.numer().clone(), c.denom().clone())
	}
}

/// The factors of a product, apart: `coefficient * root * Π sums * Π rest`.
struct Product {
	number: (Root, BigRational),
	/// Numbers of two terms or more, and whether one came from a quotient (TI then takes a leading minus out).
	sums: Vec<(Radical, bool)>,
	rest: Vec<Tree>,
	/// A root, or a power of a number, was worked out: the product is written anew.
	changed: bool,
}

impl Product {
	fn new() -> Self {
		Product {
			number: (Root::new(), BigRational::one()),
			sums: Vec::new(),
			rest: Vec::new(),
			changed: false,
		}
	}

	fn multiply(&mut self, n: &Radical) {
		if let Some((r, c)) = single(n) {
			self.number = monomial(&self.number.1 * c, self.number.0.iter().chain(r).copied());
		} else if n.is_empty() {
			self.number = (Root::new(), BigRational::zero());
		} else {
			self.sums.push((n.clone(), false));
		}
	}

	/// Multiply by `t^k`, whose parts are worked out already.
	fn factor(&mut self, t: &Tree, k: i128) {
		match t {
			Tree::Op(o, a) if o == "*" => return a.iter().for_each(|a| self.factor(a, k)),
			Tree::Op(o, a) if o == "/" && a.len() == 2 => {
				self.factor(&a[0], k);
				return self.factor(&a[1], -k);
			}
			Tree::Op(o, a) if o == "inv" && a.len() == 1 => return self.factor(&a[0], -k),
			Tree::Op(o, a) if o == "-" && a.len() == 1 => {
				if k % 2 != 0 {
					self.number.1 = -self.number.1.clone();
				}
				return self.factor(&a[0], k);
			}
			Tree::Op(o, a) if o == "^" && a.len() == 2 && !matches!(a[0], Tree::Int(_)) => {
				if let Some(e) = exponent(&a[1]).filter(Ratio::is_integer)
					&& let Some(k) = k.checked_mul(e.to_integer())
					&& number(&a[0]).is_some()
				{
					self.changed = true;
					return self.factor(&a[0], k);
				}
			}
			_ => {}
		}
		if let Some(n) = number(t) {
			let plain = matches!(t, Tree::Int(_) | Tree::Rat(..));
			if let Some(p) = power_of(&n, k) {
				self.changed |= !plain || k != 1 && k != -1;
				self.multiply(&p);
				if k < 0
					&& let Some((_, quotient)) = self.sums.last_mut().filter(|_| p.len() > 1)
				{
					*quotient = true;
				}
				return;
			}
		}
		self.rest.push(match k {
			1 => t.clone(),
			-1 => op("inv", vec![t.clone()]),
			k => op("^", vec![t.clone(), int(k)]),
		});
	}

	/// Multiply out the sums that have a root in common with each other or with the single root. The result says whether
	/// that root went in.
	fn combine(&mut self) -> bool {
		let mut spread = false;
		let primes = |n: &Radical| -> Vec<u64> { n.keys().flat_map(|Reverse(r)| r.iter().map(|(p, _)| *p)).collect() };
		let mut i = 0;
		while i < self.sums.len() {
			let (n, quotient) = self.sums[i].clone();
			let own = primes(&n);
			let shared = |m: &Radical| square_roots(m) && primes(m).iter().any(|p| own.contains(p));
			let mut root = Radical::new();
			root.insert(Reverse(self.number.0.clone()), BigRational::one());
			let product = if !square_roots(&n) {
				None
			} else if shared(&root) {
				times(&n, &root).map(|p| {
					self.number.0.clear();
					spread = true;
					(p, quotient)
				})
			} else if let Some(j) = (i + 1..self.sums.len()).find(|&j| shared(&self.sums[j].0)) {
				let (m, q) = self.sums[j].clone();
				times(&n, &m).map(|p| {
					self.sums.remove(j);
					(p, quotient || q)
				})
			} else {
				None
			};
			match product {
				Some((p, quotient)) => {
					self.sums.remove(i);
					self.multiply(&p);
					if p.len() > 1
						&& let Some(last) = self.sums.last_mut()
					{
						last.1 = quotient;
					}
					i = 0;
				}
				None => i += 1,
			}
		}
		spread
	}

	/// A product with roots and a sum, multiplied out: `√(3)*x+√(3)*√(2)+x+√(2)`.
	fn expanded(&self) -> Option<Tree> {
		let n = self.coefficient()?;
		let (mut rest, mut parts) = (self.rest.clone(), vec![int(1)]);
		if let Some(i) = rest
			.iter()
			.position(|t| matches!(t, Tree::Op(o, a) if o == "+" && a.len() > 1))
			&& (n.keys().any(|Reverse(r)| !r.is_empty()) || has_root(&rest[i]))
			&& let Tree::Op(_, terms) = rest.remove(i)
		{
			parts = terms;
		}
		if n.len() * parts.len() < 2 {
			return None;
		}
		let mut out = Vec::new();
		for (Reverse(root), c) in &n {
			for part in &parts {
				let mut p = Product::new();
				p.number = (root.clone(), c.clone());
				p.rest.clone_from(&rest);
				p.factor(part, 1);
				out.push(p.tree());
			}
		}
		Some(sum(&out, false))
	}

	/// The whole number, when nothing else is in the product.
	fn value(&self) -> Option<Radical> {
		if !self.rest.is_empty() {
			return None;
		}
		self.coefficient()
	}

	fn coefficient(&self) -> Option<Radical> {
		let mut out = Radical::new();
		add(&mut out, self.number.0.clone(), self.number.1.clone());
		self.sums.iter().try_fold(out, |acc, (s, _)| times(&acc, s))
	}

	fn tree(mut self) -> Tree {
		// (1-√(2))/√(2) is √(2)/2-1, not (√(2)-2)/2.
		if self.combine()
			&& let Some(n) = self.value()
		{
			return written(&n);
		}
		let (root, mut c) = self.number;
		if c.is_zero() && self.rest.is_empty() {
			return int(0);
		}
		// 2-√(3) stays, as in (2-√(3))*x; a product or a quotient takes the sign out: -(√(3)-2)/3.
		let plain = root.is_empty() && c.is_one() && self.sums.len() == 1;
		let alone = plain && self.rest.is_empty();
		let mut sums = Vec::new();
		for (mut n, quotient) in self.sums {
			let mut content = content(&n);
			if alone && !quotient && content.is_integer() {
				content = BigRational::one();
			}
			if (!plain || alone && quotient) && n.values().next().is_some_and(Signed::is_negative) {
				content = -content;
			}
			n.values_mut().for_each(|v| *v /= &content);
			c *= content;
			sums.push(written(&n));
		}
		let mut factors = Vec::new();
		if !c.is_one() {
			factors.push(rational(&c));
		}
		factors.extend(sums);
		factors.extend(root_trees(&root));
		factors.extend(self.rest);
		match factors.len() {
			0 => int(1),
			1 => factors.remove(0),
			_ if c == -BigRational::one() => {
				factors.remove(0);
				let positive = if factors.len() == 1 {
					factors.remove(0)
				} else {
					op("*", factors)
				};
				op("-", vec![positive])
			}
			_ => op("*", factors),
		}
	}
}

/// The largest rational number that leaves whole coefficients.
fn content(n: &Radical) -> BigRational {
	let gcd = |mut a: BigInt, mut b: BigInt| {
		while !b.is_zero() {
			(a, b) = (b.clone(), a % b);
		}
		a.abs()
	};
	let mut top = BigInt::zero();
	let mut below = BigInt::one();
	for c in n.values() {
		top = gcd(top, c.numer().clone());
		below = &below / gcd(below.clone(), c.denom().clone()) * c.denom();
	}
	BigRational::new(top, below)
}

/// A root as factors: √ of the primes with exponent 1/2, then one power for each other exponent.
fn root_trees(root: &Root) -> Vec<Tree> {
	let mut groups: BTreeMap<Reverse<Ratio<i128>>, BigInt> = BTreeMap::new();
	for (p, e) in root {
		*groups.entry(Reverse(*e)).or_insert_with(BigInt::one) *= *p;
	}
	let half = Ratio::new(1, 2);
	let mut out: Vec<_> = groups
		.into_iter()
		.map(|(Reverse(e), n)| {
			let power = op(
				"^",
				vec![Tree::Int(n), Tree::Rat((*e.numer()).into(), (*e.denom()).into())],
			);
			(e != half, power)
		})
		.collect();
	out.sort_by_key(|(other, _)| *other);
	out.into_iter().map(|(_, t)| t).collect()
}

fn term(root: &Root, c: &BigRational) -> Tree {
	let mut p = Product::new();
	p.number = (root.clone(), c.clone());
	p.tree()
}

/// The terms of a number, as TI groups them: by the largest prime under a root, `(√(2)+1)*√(3)+√(2)`.
fn terms(n: &Radical) -> Vec<Tree> {
	let mut out = Vec::new();
	let mut left: Vec<(Root, BigRational)> = n.iter().map(|(Reverse(r), c)| (r.clone(), c.clone())).collect();
	while !left.is_empty() {
		let first = left[0].0.first().copied();
		let (group, others): (Vec<_>, Vec<_>) = left.into_iter().partition(|(r, _)| r.first().copied() == first);
		left = others;
		match first {
			Some((p, e)) if group.len() > 1 => {
				let inner = group.into_iter().map(|(r, c)| (Reverse(r[1..].to_vec()), c)).collect();
				let mut factors = vec![written(&inner)];
				factors.extend(root_trees(&vec![(p, e)]));
				out.push(op("*", factors));
			}
			_ => out.extend(group.iter().map(|(r, c)| term(r, c))),
		}
	}
	out
}

fn written(n: &Radical) -> Tree {
	let mut t = terms(n);
	match t.len() {
		0 => int(0),
		1 => t.remove(0),
		_ => op("+", t),
	}
}

/// The value of a tree that holds whole numbers, fractions and roots of them only. A power of a whole number is a
/// factor that `factor` found, not a value.
fn number(t: &Tree) -> Option<Radical> {
	Some(match t {
		Tree::Int(v) => constant(BigRational::from_integer(v.clone())),
		Tree::Rat(n, d) => constant(BigRational::new(n.clone(), d.clone())),
		Tree::Op(o, a) => match (o.as_str(), a.as_slice()) {
			("+", a) => {
				let mut sum = Radical::new();
				for a in a {
					for (Reverse(r), c) in number(a)? {
						add(&mut sum, r, c);
					}
				}
				(sum.len() <= MAX_TERMS).then_some(sum)?
			}
			("sqrt", [x]) => root_of(&number(x)?, Ratio::new(1, 2))?,
			("NTHROOT", [k, x]) => {
				let k = exponent(k).filter(|k| k.is_integer() && k.is_positive())?;
				root_of(&number(x)?, k.recip())?
			}
			("^", [x, e]) => {
				let (n, e) = (number(x)?, exponent(e)?);
				match e.is_integer().then(|| e.to_integer()) {
					None => root_of(&n, e)?,
					// The answer of factor(16), 2^4.
					Some(k) if k > 0 && matches!(x, Tree::Int(_)) => return None,
					Some(k) => power_of(&n, k)?,
				}
			}
			// Only what `factor` takes apart: it asks for the number of anything else.
			("*", _) | ("/", [_, _]) | ("inv" | "-", [_]) => {
				let mut p = Product::new();
				p.factor(t, 1);
				p.value()?
			}
			_ => return None,
		},
		_ => return None,
	})
}

/// `-(√(3)-2)` for every `2-√(3)`: TI's quadratic formula divides, and a quotient takes the sign out.
pub(crate) fn signs_out(t: &Tree) -> Tree {
	if let Some(mut n) = number(t).filter(|n| n.len() > 1)
		&& n.values().next().is_some_and(Signed::is_negative)
		&& matches!(t, Tree::Op(o, _) if o == "+")
	{
		n.values_mut().for_each(|c| *c = -c.clone());
		return op("-", vec![written(&n)]);
	}
	match t {
		Tree::Vec(k, items) => Tree::Vec(*k, items.iter().map(signs_out).collect()),
		Tree::Op(o, args) if ["=", "<", "<=", ">", ">=", "and", "or"].contains(&o.as_str()) => {
			op(o, args.iter().map(signs_out).collect())
		}
		t => t.clone(),
	}
}

/// One root for each prime, as expand writes them: `√(3)*√(2)` for `√(6)`.
pub(crate) fn split_roots(t: &Tree) -> Tree {
	match t {
		Tree::Vec(k, items) => Tree::Vec(*k, items.iter().map(split_roots).collect()),
		Tree::Op(o, args) => match (o.as_str(), args.as_slice()) {
			("sqrt", [Tree::Int(_)]) | ("^", [Tree::Int(_), Tree::Rat(..)]) => match number(t) {
				Some(n) if n.iter().all(|(Reverse(r), c)| r.len() > 1 && c.is_one()) => op(
					"*",
					n.keys()
						.flat_map(|Reverse(r)| r)
						.flat_map(|r| root_trees(&vec![*r]))
						.collect(),
				),
				_ => t.clone(),
			},
			_ => op(o, args.iter().map(split_roots).collect()),
		},
		t => t.clone(),
	}
}

/// Whether a tree holds a root of a number.
fn has_root(t: &Tree) -> bool {
	match t {
		Tree::Op(o, a) => {
			matches!(
				(o.as_str(), a.as_slice()),
				("sqrt", [Tree::Int(_) | Tree::Rat(..)]) | ("^", [Tree::Int(_) | Tree::Rat(..), Tree::Rat(..)])
			) || o == "NTHROOT"
				|| a.iter().any(has_root)
		}
		_ => false,
	}
}

fn sum(args: &[Tree], group: bool) -> Tree {
	fn flat(args: &[Tree], out: &mut Vec<Tree>) {
		for a in args {
			match a {
				Tree::Op(o, inner) if o == "+" && inner.len() > 1 => flat(inner, out),
				a => out.push(a.clone()),
			}
		}
	}
	let mut parts = Vec::new();
	flat(args, &mut parts);
	// The terms by what is beside their number: (rest, numbers, terms as they were).
	let mut like: Vec<(Vec<Tree>, Option<Radical>, Vec<Tree>)> = Vec::new();
	for t in parts {
		let mut p = Product::new();
		p.factor(&t, 1);
		let c = p.coefficient();
		let rest = if c.is_some() { p.rest } else { vec![t.clone()] };
		let c = c.or_else(|| Some(constant(BigRational::one())));
		match like.iter_mut().find(|(r, ..)| *r == rest) {
			Some((_, total, terms)) => {
				terms.push(t);
				*total = total.take().zip(c).map(|(mut a, b)| {
					b.into_iter().for_each(|(Reverse(r), c)| add(&mut a, r, c));
					a
				});
			}
			None => like.push((rest, c, vec![t])),
		}
	}
	let mut out = Vec::new();
	for (rest, total, was) in like {
		match total {
			Some(n) if was.len() > 1 && (group && rest.is_empty() || was.iter().any(has_root)) => {
				if group && rest.is_empty() {
					out.extend(terms(&n));
				} else if group && n.len() > 1 {
					out.push(op("*", std::iter::once(written(&n)).chain(rest).collect()));
				} else {
					out.extend(n.iter().map(|(Reverse(r), c)| {
						let mut p = Product::new();
						p.number = (r.clone(), c.clone());
						p.rest.clone_from(&rest);
						p.tree()
					}));
				}
			}
			_ => out.extend(was),
		}
	}
	match out.len() {
		0 => int(0),
		1 => out.remove(0),
		_ => op("+", out),
	}
}

/// Logarithms and powers of ℯ as TI writes them: ln(8) is 3*ln(2), ℯ^(ln(2)/3+x) is 2^(1/3)*ℯ^x.
pub(crate) fn logarithms(t: &Tree) -> Tree {
	match t {
		Tree::Complex(a, b) => Tree::Complex(Box::new(logarithms(a)), Box::new(logarithms(b))),
		Tree::Vec(k, items) => Tree::Vec(*k, items.iter().map(logarithms).collect()),
		Tree::Op(o, args) => {
			let args: Vec<Tree> = args.iter().map(logarithms).collect();
			let new = match (o.as_str(), args.as_slice()) {
				("ln", _) => logarithm(&args),
				("exp", [exponent]) => exponential(exponent),
				("+", _) => joined_logarithms(&args),
				_ => None,
			};
			new.unwrap_or_else(|| op(o, args))
		}
		t => t.clone(),
	}
}

/// `ℯ^(c*ln(q))` is `q^c`: for a rational `c` in each term of a sum, for any `c` when there is one term.
fn exponential(exponent: &Tree) -> Option<Tree> {
	let terms = match exponent {
		Tree::Op(o, terms) if o == "+" && terms.len() > 1 => terms.as_slice(),
		t => std::slice::from_ref(t),
	};
	let (mut factors, mut rest) = (Vec::new(), Vec::new());
	for t in terms {
		let mut p = Product::new();
		p.factor(t, 1);
		let base = p
			.rest
			.iter()
			.position(|t| matches!(t, Tree::Op(o, q) if o == "ln" && q.len() == 1));
		let Some(Tree::Op(_, mut q)) = base.map(|i| p.rest.remove(i)) else {
			rest.push(t.clone());
			continue;
		};
		let q = q.remove(0);
		let number = matches!(&q, Tree::Int(_) | Tree::Rat(..));
		let rational = p.rest.is_empty() && p.sums.is_empty() && p.number.0.is_empty();
		let whole = Some(p.number.1.to_integer()).filter(|c| rational && p.number.1 == BigRational::from(c.clone()));
		if let Some(value) = whole.as_ref().and_then(|c| power_of(&self::number(&q)?, c.to_i128()?)) {
			factors.push(written(&value));
		} else if whole.is_some() || number && (rational || terms.len() == 1) {
			factors.push(op("^", vec![q, p.tree()]));
		} else {
			rest.push(t.clone());
		}
	}
	if factors.is_empty() {
		return None;
	}
	match rest.len() {
		0 => {}
		1 => factors.push(op("exp", rest)),
		_ => factors.push(op("exp", vec![op("+", rest)])),
	}
	Some(if factors.len() == 1 {
		factors.remove(0)
	} else {
		op("*", factors)
	})
}

/// `primes` of a number of any size whose factors above 1000 leave a small one: 10^30.
fn large_primes(n: &BigInt) -> Option<Vec<(u64, i128)>> {
	let (mut n, mut out) = (n.clone(), Vec::new());
	let mut p = 2u64;
	while n.bits() > 64 && p < 1000 {
		let mut k = 0;
		while (&n % p).is_zero() {
			n /= p;
			k += 1;
		}
		if k > 0 {
			out.insert(0, (p, k));
		}
		p += 1;
	}
	let mut all = if n.is_one() { Vec::new() } else { primes(&n)? };
	all.extend(out);
	Some(all)
}

/// The logarithms of numbers in a sum as one: `ln(5)+2*ln(10)` is `ln(500)`. TI takes the logarithm of a number with a
/// large power in it apart, `8*ln(5)+7*ln(2)`; a sum that would come to one stays.
fn joined_logarithms(terms: &[Tree]) -> Option<Tree> {
	let (mut value, mut count, mut rest) = (BigRational::one(), 0, Vec::new());
	for t in terms {
		let mut p = Product::new();
		p.factor(t, 1);
		let power = Some(p.number.1.to_integer())
			.filter(|c| p.number.1 == BigRational::from(c.clone()) && p.number.0.is_empty() && p.sums.is_empty())
			.and_then(|c| c.to_i32())
			.filter(|c| c.abs() <= 64);
		let base = match p.rest.as_slice() {
			[Tree::Op(o, q)] if o == "ln" => match q.as_slice() {
				[Tree::Int(n)] if n.is_positive() => Some(BigRational::from(n.clone())),
				[Tree::Rat(n, d)] if n.is_positive() => Some(BigRational::new(n.clone(), d.clone())),
				_ => None,
			},
			_ => None,
		};
		match (power, base) {
			(Some(c), Some(q)) => {
				value *= num_traits::pow::Pow::pow(q, c);
				count += 1;
			}
			_ => rest.push(t.clone()),
		}
	}
	let small = |n: &BigInt| {
		let p = large_primes(n)?;
		let power = |k: i128| {
			p.iter()
				.map(|(p, e)| (*p as f64).powi((e / k * k) as i32))
				.product::<f64>()
		};
		(p.iter().all(|(_, e)| *e < 10) && (2..10).all(|k| power(k) < 65536.0)).then_some(())
	};
	if count < 2 {
		return None;
	}
	let whole = logarithm(&[rational(&value)]);
	if whole.is_none() {
		small(value.numer()).and(small(value.denom()))?;
	}
	if !value.is_one() {
		rest.push(match whole {
			Some(whole) => whole,
			None if value.numer().is_one() => op("-", vec![op("ln", vec![Tree::Int(value.denom().clone())])]),
			None => op("ln", vec![rational(&value)]),
		});
	}
	Some(match rest.len() {
		0 => int(0),
		1 => rest.remove(0),
		_ => op("+", rest),
	})
}

/// `ln(8)` is `3*ln(2)`, `ln(4/9)` is `2*ln(2/3)`.
fn logarithm(args: &[Tree]) -> Option<Tree> {
	let one = BigInt::from(1);
	let (n, d) = match args {
		[Tree::Int(n)] if n.is_positive() => (n, &one),
		[Tree::Rat(n, d)] if n.is_positive() => (n, d),
		_ => return None,
	};
	let (n, d) = (large_primes(n)?, large_primes(d)?);
	let k = n.iter().chain(&d).fold(0, |mut a: i128, (_, e)| {
		let mut b = *e;
		while b != 0 {
			(a, b) = (b, a % b);
		}
		a
	});
	if k < 2 {
		return None;
	}
	let root = |p: Vec<(u64, i128)>| {
		(p.into_iter()).try_fold(BigInt::from(1), |n, (p, e)| {
			Some(n * BigInt::from(p).pow(u32::try_from(e / k).ok()?))
		})
	};
	let (n, d) = (root(n)?, root(d)?);
	// ln(1/100) is −2*ln(10).
	let (k, base) = if n.is_one() {
		(-k, Tree::Int(d))
	} else {
		(k, rational(&BigRational::new(n, d)))
	};
	Some(op("*", vec![int(k), op("ln", vec![base])]))
}

/// `t` with its numbers worked out. `group`: terms that differ only in their number become one, `(√(2)+1)*x`; expand
/// and propFrac keep them apart.
pub(crate) fn simplified(t: &Tree, group: bool) -> Tree {
	let next = |t: &Tree| simplified(t, group);
	match t {
		Tree::Complex(a, b) => Tree::Complex(Box::new(next(a)), Box::new(next(b))),
		Tree::Vec(k, items) => Tree::Vec(*k, items.iter().map(next).collect()),
		Tree::Op(o, args) => {
			let mut args: Vec<Tree> = args.iter().map(next).collect();
			// √(2-√(2)), not √(-(√(2)-2)).
			if matches!(o.as_str(), "sqrt" | "^")
				&& let Some(first) = args.first_mut()
				&& matches!(first, Tree::Op(m, _) if m == "-")
				&& let Some(n) = number(first)
			{
				*first = written(&n);
			}
			let t = op(o, args);
			let Tree::Op(o, args) = &t else { return t };
			match o.as_str() {
				// `+infinity` is one argument.
				"+" if args.len() > 1 => sum(args, group),
				"*" | "/" | "inv" | "-" | "^" | "sqrt" | "NTHROOT" => {
					let mut p = Product::new();
					p.factor(&t, 1);
					match p.expanded().filter(|_| !group) {
						Some(sum) => sum,
						None if p.changed => p.tree(),
						None => t,
					}
				}
				_ => t,
			}
		}
		t => t.clone(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use proptest::prelude::*;

	fn value(t: &Tree) -> f64 {
		let float = |v: &BigInt| v.to_f64().unwrap();
		match t {
			Tree::Int(v) => float(v),
			Tree::Rat(n, d) => float(n) / float(d),
			Tree::Op(o, a) => match (o.as_str(), a.as_slice()) {
				("+", a) => a.iter().map(value).sum(),
				("*", a) => a.iter().map(value).product(),
				("-", [a]) => -value(a),
				("inv", [a]) => value(a).recip(),
				("sqrt", [a]) => value(a).sqrt(),
				("^", [a, b]) => value(a).powf(value(b)),
				_ => panic!("{t:?}"),
			},
			_ => panic!("{t:?}"),
		}
	}

	#[test]
	fn an_operation_without_arguments_stays() {
		for name in ["sqrt", "^", "NTHROOT", "*", "/", "-", "inv", "+", "ln"] {
			let t = op(name, vec![]);
			assert_eq!(format!("{:?}", simplified(&t, true)), format!("{t:?}"));
		}
	}

	fn number_tree() -> impl Strategy<Value = Tree> {
		let leaf = prop_oneof![
			(1i32..13).prop_map(int),
			(1i32..9, 2i32..7).prop_map(|(n, d)| rational(&BigRational::new(n.into(), d.into()))),
			(2i32..31).prop_map(|n| op("sqrt", vec![int(n)])),
			(2i32..13, 1i32..5, 2i32..5).prop_map(|(n, p, q)| op("^", vec![int(n), Tree::Rat(p.into(), q.into())])),
		];
		leaf.prop_recursive(4, 24, 3, |t| {
			prop_oneof![
				prop::collection::vec(t.clone(), 2..4).prop_map(|a| op("+", a)),
				prop::collection::vec(t.clone(), 2..4).prop_map(|a| op("*", a)),
				t.clone().prop_map(|t| op("-", vec![t])),
				t.clone().prop_map(|t| op("inv", vec![t])),
				(t, 2i32..4).prop_map(|(t, k)| op("^", vec![t, int(k)])),
			]
		})
	}

	proptest! {
		#[test]
		fn the_value_stays(t in number_tree()) {
			let was = value(&t);
			prop_assume!(was.is_finite() && was.abs() > 1e-6 && was.abs() < 1e12);
			for t in [simplified(&t, true), simplified(&t, false), split_roots(&t), signs_out(&t)] {
				prop_assert!((value(&t) - was).abs() < 1e-5 * (1.0 + was.abs()), "{} is not {was}: {t:?}", value(&t));
			}
		}
	}

	#[test]
	fn roots_of_any_index_have_room() {
		let nested = (0..200).fold(int(2), |t, _| op("sqrt", vec![t]));
		assert!((value(&simplified(&nested, true)) - 1.0).abs() < 1e-9);
		let powers = (2i64..200)
			.map(|q| op("^", vec![int(2), Tree::Rat(1.into(), q.into())]))
			.collect();
		let product = op("*", powers);
		let was = value(&product);
		assert!((value(&simplified(&product, true)) - was).abs() < 1e-6 * was);
	}

	#[test]
	fn what_cannot_be_worked_out_stays() {
		let sum = |a, b| op("+", vec![a, b]);
		let root = |n: u64| op("sqrt", vec![int(n)]);
		let half_power = |n: u64| op("^", vec![int(n), Tree::Rat(1.into(), 2.into())]);
		let cube_root = op("^", vec![int(2), Tree::Rat(1.into(), 3.into())]);
		let x = Tree::Ident("x".into());
		for t in [
			// A factored number, primes too large to find, a power out of range, a sum with a cube root.
			op("*", vec![op("^", vec![int(2), int(4)]), int(3)]),
			sum(root(1_000_036_000_099), int(1)),
			op("^", vec![sum(half_power(2), int(1)), int(1000)]),
			op("^", vec![sum(cube_root, int(1)), int(2)]),
			sum(x.clone(), op("*", vec![Tree::Rat(1.into(), 2.into()), x])),
			sum(Tree::Float("1.5".into()), half_power(2)),
		] {
			assert_eq!(simplified(&t, true), t);
		}
	}
}
