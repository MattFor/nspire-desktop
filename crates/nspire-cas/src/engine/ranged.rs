//! Functions of a variable whose powers can leave the numbers of a machine: at x=4000 both sides of 4^x>2^x are
//! infinite to a number, and the left one is greater.

use super::calculus::holds;
use super::*;
use nspire_math::eval::{CompiledFunction, compile};

/// ℯ^700 is a number, ℯ^710 none.
const MOST: f64 = 700.0;

pub(super) struct Ranged {
	/// The function with its exponents held in range.
	held: CompiledFunction,
	/// Its powers with the logarithm of their base, and the function in terms of them.
	powers: Vec<(CompiledFunction, f64)>,
	terms: Option<Term>,
}

/// A function as `m*ℯ^e`, `m` being 1, −1, 0 or no number.
enum Term {
	Plain(CompiledFunction),
	Power(CompiledFunction, f64),
	Sum(Box<Term>, Box<Term>, f64),
	Product(Box<Term>, Box<Term>, f64),
	Whole(Box<Term>, f64),
	Root(Box<Term>),
	Logarithm(Box<Term>),
	Size(Box<Term>),
}

type Large = (f64, f64);

impl Ranged {
	pub(super) fn of(n: &MathNode, x: &str, env: &Env<'_>, angle: AngleMode) -> Option<Self> {
		let own = |n: &MathNode| compile(&families::in_range(n, x, env), x, env, angle).ok();
		let mut powers = Vec::new();
		visit(n, &mut |c| powers.extend(power(c, x, env)));
		let powers = (powers.into_iter())
			.map(|(exponent, size)| Some((own(exponent)?, size)))
			.collect::<Option<Vec<_>>>()?;
		Some(Ranged {
			held: own(n)?,
			terms: if powers.is_empty() {
				None
			} else {
				Term::of(n, x, env, &own)
			},
			powers,
		})
	}

	/// The value at `t`; beyond the numbers of a machine one with the same sign.
	pub(super) fn eval(&self, t: f64) -> f64 {
		match self.large(t) {
			Some((m, e)) => m * e.clamp(-MOST, MOST).exp(),
			None => self.held.eval(t),
		}
	}

	/// The values of two functions at `t`, both divided by the same number where one of them has none.
	pub(super) fn pair(a: &Self, b: &Self, t: f64) -> (f64, f64) {
		if a.large(t).is_none() && b.large(t).is_none() {
			return (a.held.eval(t), b.held.eval(t));
		}
		let of = |f: &Self| f.large(t).unwrap_or_else(|| large(f.held.eval(t)));
		let (a, b, _) = beside(of(a), of(b));
		(a, b)
	}

	fn large(&self, t: f64) -> Option<Large> {
		let terms = self.terms.as_ref()?;
		let past = |(exponent, size): &(CompiledFunction, f64)| (exponent.eval(t) * size).abs() > MOST;
		self.powers.iter().any(past).then(|| terms.at(t))
	}
}

impl Term {
	fn of(n: &MathNode, x: &str, env: &Env<'_>, own: &dyn Fn(&MathNode) -> Option<CompiledFunction>) -> Option<Self> {
		let part = |n: &MathNode| Term::of(n, x, env, own).map(Box::new);
		if let Some((exponent, size)) = power(n, x, env) {
			return Some(Term::Power(own(exponent)?, size));
		}
		Some(match n {
			n if !holds(n, &|c| power(c, x, env).is_some()) => Term::Plain(own(n)?),
			MathNode::Prefix {
				op: PrefixOp::Neg, arg, ..
			} => Term::Sum(Box::new(Term::Plain(own(&MathNode::int(0))?)), part(arg)?, -1.0),
			MathNode::Binary { op, lhs, rhs } => match op {
				BinaryOp::Add => Term::Sum(part(lhs)?, part(rhs)?, 1.0),
				BinaryOp::Sub => Term::Sum(part(lhs)?, part(rhs)?, -1.0),
				BinaryOp::Mul => Term::Product(part(lhs)?, part(rhs)?, 1.0),
				BinaryOp::Div => Term::Product(part(lhs)?, part(rhs)?, -1.0),
				// (ℯ^(x)-1)^2
				BinaryOp::Pow if free_names(rhs).is_empty() => {
					let count = own(rhs)?.eval(0.0);
					match count.fract() == 0.0 {
						true => Term::Whole(part(lhs)?, count),
						false => Term::Plain(own(n)?),
					}
				}
				_ => Term::Plain(own(n)?),
			},
			MathNode::Call { name, args } => match (name.to_lowercase().as_str(), args.as_slice()) {
				(nspire_math::SQRT, [u]) => Term::Root(part(u)?),
				("ln", [u]) => Term::Logarithm(part(u)?),
				("abs", [u]) => Term::Size(part(u)?),
				_ => Term::Plain(own(n)?),
			},
			n => Term::Plain(own(n)?),
		})
	}

	fn at(&self, t: f64) -> Large {
		match self {
			Term::Plain(f) => large(f.eval(t)),
			Term::Power(exponent, size) => (1.0, exponent.eval(t) * size),
			Term::Sum(a, b, sign) => {
				let (a, b, top) = beside(a.at(t), b.at(t));
				let (m, e) = large(a + sign * b);
				(m, e + top)
			}
			Term::Product(a, b, power) => {
				let (a, b) = (a.at(t), b.at(t));
				let none = b.0 == 0.0 && *power < 0.0;
				(if none { f64::NAN } else { a.0 * b.0 }, a.1 + power * b.1)
			}
			Term::Whole(base, count) => {
				let (m, e) = base.at(t);
				(m.powf(*count), e * count)
			}
			Term::Root(u) => {
				let (m, e) = u.at(t);
				(m.sqrt(), e / 2.0)
			}
			Term::Logarithm(u) => {
				let (m, e) = u.at(t);
				large(m.ln() + e)
			}
			Term::Size(u) => {
				let (m, e) = u.at(t);
				(m.abs(), e)
			}
		}
	}
}

/// The exponent and the logarithm of the base of a power such as 2^(3*x).
fn power<'n>(n: &'n MathNode, x: &str, env: &Env<'_>) -> Option<(&'n MathNode, f64)> {
	let MathNode::Binary {
		op: BinaryOp::Pow,
		lhs,
		rhs,
	} = n
	else {
		return None;
	};
	if !free_names(rhs).contains(&name_key(x)) {
		return None;
	}
	let size = compile(lhs, "\u{1}", env, AngleMode::Radian)
		.map_or(f64::NAN, |b| b.eval(0.0))
		.ln();
	size.is_normal().then_some((rhs, size))
}

fn large(v: f64) -> Large {
	match v {
		0.0 => (0.0, 0.0),
		v if v.is_finite() => (v.signum(), v.abs().ln()),
		_ => (f64::NAN, 0.0),
	}
}

/// Two values divided by ℯ^`top`, the size of the greater one.
fn beside(a: Large, b: Large) -> (f64, f64, f64) {
	let top = match (a.0 == 0.0, b.0 == 0.0) {
		(true, _) => b.1,
		(_, true) => a.1,
		_ => a.1.max(b.1),
	};
	let of = |(m, e): Large| if m == 0.0 { 0.0 } else { m * (e - top).exp() };
	(of(a), of(b), top)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn of(entry: &str) -> Ranged {
		let cas = GiacCas::new();
		let env = cas.env();
		Ranged::of(&nspire_math::parse(entry).unwrap(), "x", &env, AngleMode::Radian).unwrap()
	}

	#[test]
	fn signs_beyond_the_numbers_of_a_machine() {
		let sign = |entry, t| of(entry).eval(t).partial_cmp(&0.0).unwrap();
		for (entry, below, above) in [
			("4^(x)-2^(x)", Ordering::Less, Ordering::Greater),
			("2^(x)-3^(x-1)", Ordering::Greater, Ordering::Less),
			("(x-1000)*2^(−x)", Ordering::Less, Ordering::Greater),
			("x^2*2^(x)-x*2^(x)", Ordering::Greater, Ordering::Greater),
			("(2^(x)-4)/(2^(x)+1)", Ordering::Less, Ordering::Greater),
			("(1-2^(x))^3", Ordering::Greater, Ordering::Less),
			("−2^(x)+4", Ordering::Greater, Ordering::Less),
			("ln(4^(x)-2^(x)+1)-1", Ordering::Less, Ordering::Greater),
			("abs(2^(x)-4^(x))-3^(x)", Ordering::Greater, Ordering::Greater),
		] {
			assert_eq!((sign(entry, -4000.0), sign(entry, 4000.0)), (below, above), "{entry}");
		}
		assert_eq!(of("2^(x)-2^(x)").eval(4000.0), 0.0);
		assert!(of("1/(2^(x)-2^(x))").eval(4000.0).is_nan());
		assert!(of("√(4^(x)-2^(x))").eval(-4000.0).is_nan());
	}

	#[test]
	fn two_sides_beyond_the_numbers_of_a_machine() {
		let order = |a, b, t| {
			let (a, b) = Ranged::pair(&of(a), &of(b), t);
			a.partial_cmp(&b).unwrap()
		};
		assert_eq!(order("4^(x)", "2^(x+3)", 4000.0), Ordering::Greater);
		assert_eq!(order("4^(x)", "2^(x+3)", -4000.0), Ordering::Less);
		assert_eq!(order("2^(x)", "x^2", 4000.0), Ordering::Greater);
		assert_eq!(order("2^(x)", "0", -4000.0), Ordering::Greater);
		assert_eq!(order("2^(x)", "4", 2.0), Ordering::Equal);
	}
}
