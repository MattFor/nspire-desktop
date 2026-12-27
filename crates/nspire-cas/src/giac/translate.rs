//! TI [`MathNode`] → Giac TI-mode input text.
//!
//! Only text generated here reaches Giac: every user name is mangled into `ti_…` (so no TI name can collide with a
//! Giac builtin such as `e`, `i`, `D`, `col` or `gamma`, and case-insensitive TI names map to one Giac name),
//! every operator is parenthesised, and TI commands go through the table in [`Translator::call`], which reorders
//! arguments and substitutes TI's definitions where Giac's differ.

use crate::engine::states_equation;
use crate::error::CasError;
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{AngleMode, CalculationMode, ComplexFormat, DisplaySettings};
use nspire_math::{
	BinaryOp, Constant, DERIVATIVE, Decimal, INTEGRAL, MathNode, Number, PRODUCT, PostfixOp, PrefixOp, SQRT, SUM,
};

use num_bigint::BigUint;

/// Prefix of every mangled user name. No underscore anywhere: Giac reads `_name` as a unit (`ti_f` would be `ti`
/// times femto-something).
pub(crate) const PREFIX: &str = "tZ";

/// The Giac name of a TI user name: lowercase letters as they are, `D<digit>` for digits, `U` for `_`, and
/// `X<hex>Y` for any other character, after the prefix `tZ`. Case-insensitive TI names map to one Giac name.
pub(crate) fn mangle(name: &str) -> String {
	let mut out = String::from(PREFIX);
	for c in crate::engine::name_key(name).chars() {
		match c {
			'a'..='z' => out.push(c),
			'0'..='9' => {
				out.push('D');
				out.push(c);
			}
			'_' => out.push('U'),
			_ => out.push_str(&format!("X{:x}Y", u32::from(c))),
		}
	}
	out
}

/// A user name with TI's derivative primes (`y'`, `y''` in `deSolve`) kept as Giac's primes.
fn primed(name: &str) -> String {
	let base = name.trim_end_matches('\'');
	if base.is_empty() {
		return mangle(name);
	}
	format!("{}{}", mangle(base), &name[base.len()..])
}

/// The TI name of a mangled Giac name; `None` if `name` is not one.
pub(crate) fn demangle(name: &str) -> Option<String> {
	let rest = name.strip_prefix(PREFIX)?;
	let mut out = String::new();
	let mut chars = rest.chars();
	while let Some(c) = chars.next() {
		match c {
			'a'..='z' => out.push(c),
			'D' => out.push(chars.next().filter(char::is_ascii_digit)?),
			'U' => out.push('_'),
			'X' => {
				let hex: String = chars.by_ref().take_while(|&c| c != 'Y').collect();
				out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
			}
			_ => return None,
		}
	}
	(!out.is_empty()).then_some(out)
}

/// Translation of one entry under the document settings.
pub(crate) struct Translator<'a> {
	pub(crate) settings: &'a DisplaySettings,
	/// u^(p/q) with q odd as the real root (Real-mode solve: x^(1/3)=-2 gives x=-8).
	pub(crate) real_roots: bool,
	/// Conditions `x=2` or `x≠2` are in the entry: Giac cannot sum over them, only add up the terms.
	pub(crate) open_conditions: bool,
	/// Inside deSolve: `y'` is Giac's derivative. Elsewhere TI keeps `y'` as a name.
	desolve: u32,
	/// Inside an exponent or a bound of whole numbers: they stay exact in every mode.
	whole: bool,
	/// Inside solve and its relatives.
	solving: u32,
}

type Res = Result<String, CasError>;

fn unsupported(what: &str) -> CasError {
	CasError::Unsupported(what.to_owned())
}

impl<'a> Translator<'a> {
	pub(crate) fn new(settings: &'a DisplaySettings) -> Self {
		Translator {
			settings,
			real_roots: false,
			open_conditions: false,
			desolve: 0,
			whole: false,
			solving: 0,
		}
	}

	/// Giac text for an expression.
	pub(crate) fn expr(&mut self, n: &MathNode) -> Res {
		Ok(match n {
			MathNode::Number(num) => self.number(num),
			MathNode::Symbol(name) => self.symbol(name)?,
			MathNode::Constant(c) => match c {
				Constant::Pi => "pi".into(),
				Constant::E => "exp(1)".into(),
				Constant::I => "(sqrt(-1))".into(),
				Constant::Infinity => "(+infinity)".into(),
				Constant::Undef => "undef".into(),
				Constant::True => "true".into(),
				Constant::False => "false".into(),
			},
			// Giac's lexer ends a string at \" even after \\, so a backslash cannot be sent safely.
			MathNode::Str(s) => format!("\"{}\"", coded_text(s)),
			// The engine never sees a unit: a base unit is a name there.
			MathNode::Unit(u) => return Err(unsupported(&format!("_{u}"))),
			MathNode::Void => super::back::VOID.into(),
			MathNode::Missing => return Err(CasError::ti(930)),
			MathNode::List(items) => format!("{{{}}}", self.list(items)?),
			MathNode::Matrix(rows) => self.matrix(rows)?,
			MathNode::Call { name, args } => self.call(name, args)?,
			MathNode::Index { base, indices } => format!("({})[{}]", self.expr(base)?, self.list(indices)?),
			MathNode::Prefix { op: PrefixOp::Not, .. } => self.condition(n)?,
			MathNode::Prefix { op, arg } => {
				let a = as_list(arg, self.expr(arg)?);
				match op {
					PrefixOp::Neg => format!("(-({a}))"),
					PrefixOp::PlusMinus => format!("(sg0__*({a}))"),
					PrefixOp::Indirection => return Err(unsupported("#")),
					PrefixOp::Not | PrefixOp::Angle => return Err(CasError::ti(640)),
				}
			}
			MathNode::Postfix { op, arg } => {
				let a = self.expr(arg)?;
				match op {
					PostfixOp::Factorial => match offset(arg) {
						Some(k) => {
							let rest = format!("normal(({a})-({k}))");
							let steps = |from: i64, to: i64| {
								(from..=to)
									.map(|j| format!("({rest}+({j}))"))
									.collect::<Vec<_>>()
									.join("*")
							};
							if k > 0 {
								format!("({}*({rest})!)", steps(1, k))
							} else {
								format!("(({rest})!/({}))", steps(k + 1, 0))
							}
						}
						None => format!("(({a})!)"),
					},
					// Exact, as TI: x% is x/100.
					PostfixOp::Percent => format!("(({a})/100)"),
					PostfixOp::Degree => self.angle_from(&a, AngleMode::Degree),
					PostfixOp::Radian => self.angle_from(&a, AngleMode::Radian),
					PostfixOp::Gradian => self.angle_from(&a, AngleMode::Gradian),
					PostfixOp::Transpose => format!("trn({a})"),
					PostfixOp::Prime => return Err(unsupported("'")),
				}
			}
			MathNode::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs)?,
			MathNode::Dms {
				degrees,
				minutes,
				seconds,
			} => {
				let mut v = self.number(degrees);
				if let Some(m) = minutes {
					v = format!("{v}+({})/60", self.number(m));
				}
				if let Some(s) = seconds {
					v = format!("{v}+({})/3600", self.number(s));
				}
				self.angle_from(&format!("({v})"), AngleMode::Degree)
			}
			MathNode::Define { .. } | MathNode::Block { .. } | MathNode::Command { .. } | MathNode::Statements(_) => {
				return Err(CasError::ti(450));
			}
		})
	}

	/// The real root in Real mode; else the principal value, as TI: root(−8,3) is 1+√(3)*𝑖.
	fn root(&mut self, x: &MathNode, k: &MathNode) -> Res {
		if self.real_roots || self.settings.complex == ComplexFormat::Real {
			return Ok(format!("surd({},{})", self.expr(x)?, self.expr(k)?));
		}
		let power = MathNode::binary(BinaryOp::Div, MathNode::int(1), k.clone());
		self.expr(&MathNode::binary(BinaryOp::Pow, x.clone(), power))
	}

	fn list(&mut self, items: &[MathNode]) -> Res {
		Ok(items
			.iter()
			.map(|i| self.expr(i))
			.collect::<Result<Vec<_>, _>>()?
			.join(","))
	}

	fn matrix(&mut self, rows: &[Vec<MathNode>]) -> Res {
		if rows.len() == 1 {
			return Ok(format!("[{}]", self.list(&rows[0])?));
		}
		let rows = rows
			.iter()
			.map(|r| Ok(format!("[{}]", self.list(r)?)))
			.collect::<Result<Vec<_>, CasError>>()?;
		Ok(format!("[{}]", rows.join(",")))
	}

	/// `n` with its whole numbers exact in every mode, when it has nothing else in it.
	fn whole(&mut self, n: &MathNode) -> Res {
		let before = self.whole;
		self.whole = before || numbers_only(n);
		let r = self.expr(n);
		self.whole = before;
		r
	}

	/// `b^e` of numbers in decimals, for an `e` that is no whole number: Giac's own loses the last digit of 64.^(1/3).
	fn decimal_power(&mut self, b: &MathNode, e: &MathNode) -> Option<String> {
		let mode = self.settings.calculation;
		let decimal = mode == CalculationMode::Approximate
			|| mode == CalculationMode::Auto && [b, e].into_iter().any(crate::engine::contains_float);
		if self.whole || !decimal || has_symbol(b) || has_symbol(e) || matches!(e, MathNode::Number(Number::Integer(_)))
		{
			return None;
		}
		let value = |n: &MathNode, s: &DisplaySettings| match evaluate(n, &NoEnvironment, s) {
			Ok(Value::Number(v)) => Some(v.to_f64()).filter(|v| v.is_finite()),
			_ => None,
		};
		if let Some(v) = value(&MathNode::binary(BinaryOp::Pow, b.clone(), e.clone()), self.settings) {
			return self.expr(&crate::commands::float(v)).ok();
		}
		// The principal value of a root of a negative number.
		if self.settings.complex == ComplexFormat::Real || value(b, self.settings)? >= 0.0 {
			return None;
		}
		let size = value(
			&MathNode::binary(BinaryOp::Pow, MathNode::negate(b.clone()), e.clone()),
			self.settings,
		)?;
		let mut auto = *self.settings;
		auto.calculation = CalculationMode::Auto;
		let (sin, cos) = (value(e, &auto)? * std::f64::consts::PI).sin_cos();
		let mut part = |x: f64| {
			let x = if x.abs() < 1e-14 { 0.0 } else { size * x };
			self.expr(&crate::commands::float(x)).ok()
		};
		Some(format!("({}+{}*sqrt(-1))", part(cos)?, part(sin)?))
	}

	/// `n` with its decimals as fractions, for a Giac string: read in Approximate mode it would lose digits.
	fn fractions(&self, n: &MathNode) -> Res {
		let mut exact = *self.settings;
		exact.calculation = CalculationMode::Exact;
		Translator::new(&exact).expr(n)
	}

	/// The variable of `factor(p)` or `factor(p,x)` when p is a polynomial in one name with decimals.
	fn decimal_polynomial(&self, args: &[MathNode]) -> Option<String> {
		let p = args.first()?;
		if self.settings.calculation != CalculationMode::Approximate && !crate::engine::contains_float(p) {
			return None;
		}
		let mut names = crate::engine::free_names(p);
		names.dedup();
		let [x] = names.as_slice() else { return None };
		let asked = args
			.get(1)
			.is_none_or(|v| matches!(v, MathNode::Symbol(v) if v.eq_ignore_ascii_case(x)));
		(asked && crate::engine::is_polynomial(p, x)).then(|| self.symbol(x).ok())?
	}

	fn number(&self, n: &Number) -> String {
		match n {
			Number::Integer(v) | Number::Based { value: v, .. } => {
				if self.settings.calculation == CalculationMode::Approximate && !self.whole {
					format!("{v}.0")
				} else {
					v.to_string()
				}
			}
			Number::Float(d) => {
				if self.settings.calculation == CalculationMode::Exact {
					exact_decimal(d)
				} else if d.to_f64().is_infinite() {
					"(+infinity)".into()
				} else {
					float_text(d)
				}
			}
		}
	}

	fn symbol(&self, name: &str) -> Res {
		Ok(if self.desolve > 0 { primed(name) } else { mangle(name) })
	}

	/// An angle written in `unit`, in the document's angle unit (Giac runs in radians for Gradian mode).
	fn angle_from(&self, a: &str, unit: AngleMode) -> String {
		let target = self.settings.angle;
		match (unit, target) {
			(u, t) if u == t => format!("({a})"),
			(AngleMode::Degree, AngleMode::Radian) => format!("normal(({a})*pi/180)"),
			(AngleMode::Degree, AngleMode::Gradian) => format!("(({a})*10/9)"),
			(AngleMode::Radian, AngleMode::Degree) => format!("normal(({a})*180/pi)"),
			(AngleMode::Radian, AngleMode::Gradian) => format!("normal(({a})*200/pi)"),
			(AngleMode::Gradian, AngleMode::Radian) => format!("normal(({a})*pi/200)"),
			(AngleMode::Gradian, AngleMode::Degree) => format!("(({a})*9/10)"),
			_ => format!("({a})"),
		}
	}

	/// An angle in the document's unit, in radians (for `exp`, which ignores Giac's angle mode).
	fn to_radians(&self, a: &str) -> String {
		match self.settings.angle {
			AngleMode::Radian => format!("({a})"),
			AngleMode::Degree => format!("(({a})*pi/180)"),
			AngleMode::Gradian => format!("(({a})*pi/200)"),
		}
	}

	/// Argument of a trigonometric function, in the radians or degrees Giac works in.
	fn trig_arg(&self, a: &str) -> String {
		if self.settings.angle == AngleMode::Gradian {
			format!("normal(({a})*pi/200)")
		} else {
			a.to_owned()
		}
	}

	/// Result of an inverse trigonometric function, from Giac's unit to the document's.
	fn trig_result(&self, a: String) -> String {
		if self.settings.angle == AngleMode::Gradian {
			format!("normal(({a})*200/pi)")
		} else {
			a
		}
	}

	fn binary(&mut self, op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> Res {
		use BinaryOp::*;
		if op == With {
			return self.with(lhs, rhs);
		}
		if op == Convert {
			let target = match rhs {
				MathNode::Symbol(t) => t.to_lowercase(),
				// ▶logbase(b): the ln form, which the engine turns into base-b logarithms.
				MathNode::Call { name, args } if name.eq_ignore_ascii_case("logbase") && args.len() == 1 => "ln".into(),
				_ => return Err(unsupported("\u{25B6}")),
			};
			let l = self.expr(lhs)?;
			return match target.as_str() {
				"ln" => Ok(format!("lncollect(normal({l}))")),
				"exp" => Ok(format!("trig2exp(hyp2exp({l}))")),
				"sin" => Ok(format!("trigsin({l})")),
				"cos" => Ok(format!("trigcos({l})")),
				_ => Err(unsupported(&format!("\u{25B6}{target}"))),
			};
		}
		if op == Store || op == Assign {
			return Err(CasError::ti(450));
		}
		if is_relation_op(op) && is_relation(lhs) {
			return self.condition(&MathNode::binary(op, lhs.clone(), rhs.clone()));
		}
		// Giac answers false for x=1 and y=2 in a list or a branch.
		if matches!(op, And | Or) && self.solving + self.desolve == 0 && (states_equation(lhs) || states_equation(rhs))
		{
			return self.condition(&MathNode::binary(op, lhs.clone(), rhs.clone()));
		}
		if matches!(op, Xor | Nor | Nand | Implies | Iff) {
			let (l, r) = (self.condition(lhs)?, self.condition(rhs)?);
			return Ok(match op {
				Xor => format!("xr__({l},{r})"),
				Nor => format!("(not(or__({l},{r})))"),
				Nand => format!("(not(({l}) and ({r})))"),
				Implies => format!("or__(not({l}),{r})"),
				_ => format!("ie__({l},{r})"),
			});
		}
		if let Some(items) = beside_void(op, lhs, rhs) {
			return self.expr(&MathNode::List(items));
		}
		if op == Pow
			&& let Some(v) = self.decimal_power(lhs, rhs)
		{
			return Ok(v);
		}
		let l = as_list(lhs, self.expr(lhs)?);
		// The 2 of x^2 stays whole in Approximate mode: √(x^2.) would be x, and x^3.+1. no polynomial.
		let r = as_list(rhs, if op == Pow { self.whole(rhs) } else { self.expr(rhs) }?);
		Ok(match op {
			// TI's .+ and .- with a matrix and a scalar act on every element (Giac's + adds to the diagonal).
			// (Giac's map would take whole rows, which it adds as polynomials.)
			DotAdd | DotSub if matches!(lhs, MathNode::Matrix(_)) != matches!(rhs, MathNode::Matrix(_)) => {
				let sign = if op == DotAdd { "+" } else { "-" };
				let (MathNode::Matrix(rows), scalar_left) = (if matches!(rhs, MathNode::Matrix(_)) {
					(rhs, true)
				} else {
					(lhs, false)
				}) else {
					return Err(CasError::ti(40));
				};
				let mut out = Vec::new();
				for row in rows {
					let cells = row
						.iter()
						.map(|c| {
							let c = self.expr(c)?;
							Ok(if scalar_left {
								format!("({l}){sign}({c})")
							} else {
								format!("({c}){sign}({r})")
							})
						})
						.collect::<Result<Vec<_>, CasError>>()?;
					out.push(format!("[{}]", cells.join(",")));
				}
				if rows.len() == 1 {
					out.remove(0)
				} else {
					format!("[{}]", out.join(","))
				}
			}
			// The engine reads 4000 brackets inside each other, two for each term: a long sum goes on in those it has.
			Add | Sub if matches!(lhs, MathNode::Binary { op: Add | Sub, .. }) && l.starts_with(&"(".repeat(200)) => {
				format!("{}{}({r}))", &l[..l.len() - 1], if op == Add { "+" } else { "-" })
			}
			Mul if matches!(lhs, MathNode::Binary { op: Mul, .. }) && l.starts_with(&"(".repeat(200)) => {
				format!("{}*({r}))", &l[..l.len() - 1])
			}
			// Giac would add a number to the last element of one row, or to a diagonal.
			Add | Sub if is_oblong(lhs) || is_oblong(rhs) => sum_of_rows(op, &l, &r),
			Add | DotAdd => format!("(({l})+({r}))"),
			Sub | DotSub => format!("(({l})-({r}))"),
			// b^M of a square matrix is TI's matrix exponential, computed numerically.
			Pow if is_square(rhs) && !matches!(lhs, MathNode::Matrix(_)) => format!("exp(evalf({r})*ln({l}))"),
			Pow if matches!(rhs, MathNode::Matrix(_)) => return Err(CasError::ti(230)),
			// Element by element, so each element keeps its own exactness (TI: e^{1,1.} is {e,2.71828}).
			Pow if matches!(rhs, MathNode::List(_)) && !matches!(lhs, MathNode::List(_)) => {
				let MathNode::List(items) = rhs else {
					return Err(CasError::ti(40));
				};
				let parts = items
					.iter()
					.map(|i| Ok(format!("({l})^({})", self.expr(i)?)))
					.collect::<Result<Vec<_>, CasError>>()?;
				format!("{{{}}}", parts.join(","))
			}
			// {−8,8}^(1/3) item by item: see the principal value below.
			Pow if !self.real_roots && self.settings.complex != ComplexFormat::Real && is_root_of_numbers(lhs, rhs) => {
				let MathNode::List(items) = lhs else {
					return Err(CasError::ti(40));
				};
				let roots: Vec<MathNode> = (items.iter())
					.map(|i| MathNode::binary(Pow, i.clone(), rhs.clone()))
					.collect();
				format!("{{{}}}", self.list(&roots)?)
			}
			Mul => format!("(({l})*({r}))"),
			// A list divisor divides element by element (Giac's `/` would invert the list).
			Div if matches!(rhs, MathNode::List(_)) => format!("(({l})./({r}))"),
			Div => format!("(({l})/({r}))"),
			Pow => {
				// An odd root in real mode (x^(1/3)): Giac's surd keeps negative bases real. Of a symbol only in
				// solve and zeros, where a real answer is wanted: elsewhere surd hides Giac's power rules.
				let real = self.real_roots || (self.settings.complex == ComplexFormat::Real && !has_symbol(lhs));
				let root = match rhs {
					MathNode::Binary {
						op: Div,
						lhs: p,
						rhs: q,
					} if real => match (p.as_ref(), q.as_ref()) {
						(MathNode::Number(Number::Integer(_)), MathNode::Number(Number::Integer(q)))
							if q.bit(0) && *q > 1u32.into() =>
						{
							Some((p, q))
						}
						_ => None,
					},
					_ => None,
				};
				// Giac 1.9 ends in an error on its own form of the principal value of (−8)^(1/3): 2*(cos(π/3)+𝑖*sin(π/3)).
				let size = if root.is_none() && numbers_only(lhs) && numbers_only(rhs) {
					let power = MathNode::binary(Pow, MathNode::negate(lhs.clone()), rhs.clone());
					match evaluate(lhs, &NoEnvironment, self.settings) {
						Ok(Value::Number(v)) if v.to_f64() < 0.0 => {
							evaluate(&power, &NoEnvironment, self.settings).ok()
						}
						_ => None,
					}
				} else {
					None
				};
				match (root, size) {
					// Giac makes ((−3-𝒊/4)^(15-3*𝒊))^(1/5) of (−3-𝒊/4)^(3-3*𝒊/5), another value.
					_ if super::back::has_imaginary(rhs)
						&& !has_symbol(lhs)
						&& !has_symbol(rhs)
						&& *lhs != MathNode::Constant(Constant::E) =>
					{
						format!("exp(({r})*ln({l}))")
					}
					// Nor does it simplify ((1+9*𝒊)/9)^(1/2).
					_ if super::back::has_imaginary(lhs)
						&& !has_symbol(lhs)
						&& !matches!(rhs, MathNode::Number(Number::Integer(_)))
						&& !matches!(rhs, MathNode::Prefix { arg, .. } if matches!(**arg, MathNode::Number(Number::Integer(_)))) =>
					{
						format!("zp__({l},{r})")
					}
					(Some((p, q)), _) => format!("(surd({l},{q})^({}))", self.expr(p)?),
					(None, Some(size)) => {
						let size = self.expr(&size.to_node())?;
						let half_turn = match self.settings.angle {
							AngleMode::Degree => "180",
							_ => "pi",
						};
						format!("expand(({size})*(cos({half_turn}*({r}))+sqrt(-1)*sin({half_turn}*({r}))))")
					}
					(None, None) => format!("(({l})^({r}))"),
				}
			}
			DotMul => format!("(({l}).*({r}))"),
			DotDiv => format!("(({l})./({r}))"),
			DotPow => format!("(({l}).^({r}))"),
			Concat => {
				if matches!(lhs, MathNode::Str(_)) || matches!(rhs, MathNode::Str(_)) {
					format!("(({l})+({r}))")
				} else {
					format!("augment({l},{r})")
				}
			}
			Eq => format!("(({l})=({r}))"),
			// Giac's own `!=` is true for an x without a value; its solve needs it.
			Ne if self.solving > 0 => format!("(({l})!=({r}))"),
			Ne => format!("qn__({l},{r})"),
			Lt | Le | Gt | Ge if self.solving == 0 && !named(lhs) && !named(rhs) => {
				format!("on__({l},{r},{})", order_code(op))
			}
			Lt => format!("(({l})<({r}))"),
			Le => format!("(({l})<=({r}))"),
			Gt => format!("(({l})>({r}))"),
			Ge => format!("(({l})>=({r}))"),
			Angle => format!("(({l})*exp((sqrt(-1))*{}))", self.to_radians(&r)),
			And => format!("(({l}) and ({r}))"),
			// Giac's own `or` makes `false or y>2` true, its `xor` answers for open sides.
			Or => format!("or__({l},{r})"),
			With | Convert | Store | Assign | Xor | Nor | Nand | Implies | Iff => return Err(CasError::ti(450)),
		})
	}

	/// `expr|cond`: TI evaluates first, then substitutes. Equalities substitute; other conditions are the
	/// engine's business (assumptions), so here they are rejected.
	fn with(&mut self, lhs: &MathNode, rhs: &MathNode) -> Res {
		let mut eqs = Vec::new();
		collect_and(rhs, &mut eqs);
		// Numbers put into an odd root keep it real: root(b,3)|b=−8 is −2 in Real mode, as in TI.
		let held = self.real_roots;
		self.real_roots |= self.settings.complex == ComplexFormat::Real
			&& eqs
				.iter()
				.all(|c| matches!(c, MathNode::Binary { op: BinaryOp::Eq, rhs, .. } if !has_symbol(rhs)));
		let body = self.expr(lhs);
		self.real_roots = held;
		let body = body?;
		let mut subs = Vec::new();
		for c in eqs {
			match c {
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs: var,
					rhs: value,
				} => subs.push(format!("{}={}", self.expr(var)?, self.expr(value)?)),
				_ => return Err(unsupported("constraint")),
			}
		}
		// Giac leaves a substituted when() as an unevaluated `? :`.
		let mut branches = false;
		crate::engine::visit(
			lhs,
			&mut |c| branches |= matches!(c, MathNode::Call { name, .. } if name.eq_ignore_ascii_case("when") || name.eq_ignore_ascii_case("piecewise")),
		);
		let sub = format!("subst({body},[{}])", subs.join(","));
		// TI simplifies after substituting (√(3)^3-2*√(3) is √(3)); sb__ keeps the shorter form.
		Ok(if branches {
			format!("sb__(eval({sub}))")
		} else {
			format!("sb__({sub})")
		})
	}

	/// A condition of `when` and `piecewise`: TI leaves `x=2` open while x has no value, Giac's `==` is false then.
	pub(crate) fn condition(&mut self, c: &MathNode) -> Res {
		Ok(match c {
			// 1≤x<3 is 1≤x and x<3.
			MathNode::Binary { op, lhs, rhs } if is_relation_op(*op) && is_relation(lhs) => {
				let MathNode::Binary { rhs: middle, .. } = lhs.as_ref() else {
					return Err(CasError::ti(40));
				};
				let second = MathNode::binary(*op, middle.as_ref().clone(), rhs.as_ref().clone());
				format!("(({}) and ({}))", self.condition(lhs)?, self.condition(&second)?)
			}
			MathNode::Binary { op, lhs, rhs } => match op {
				BinaryOp::And => format!("(({}) and ({}))", self.condition(lhs)?, self.condition(rhs)?),
				BinaryOp::Or => format!("or__({},{})", self.condition(lhs)?, self.condition(rhs)?),
				BinaryOp::Eq | BinaryOp::Ne if self.solving > 0 => self.expr(c)?,
				BinaryOp::Eq => format!("qe__({},{})", self.expr(lhs)?, self.expr(rhs)?),
				BinaryOp::Ne => format!("qn__({},{})", self.expr(lhs)?, self.expr(rhs)?),
				// Giac takes abs(x)>0 and x^2>0 as true, also where both sides are equal.
				op if is_relation_op(*op) && self.solving == 0 => format!(
					"cr__({},{},{},{})",
					self.expr(c)?,
					self.expr(lhs)?,
					self.expr(rhs)?,
					order_code(*op)
				),
				_ => self.expr(c)?,
			},
			MathNode::Prefix { op: PrefixOp::Not, arg } => match arg.as_ref() {
				MathNode::Binary { op, .. } if is_relation_op(*op) => {
					self.condition(&super::conditions::negated(arg))?
				}
				_ => format!("(not({}))", self.condition(arg)?),
			},
			c => self.expr(c)?,
		})
	}

	/// A TI function call.
	pub(crate) fn call(&mut self, name: &str, args: &[MathNode]) -> Res {
		// The engine works out a piecewise in the last value twice, so each level doubles its time. The answer lists
		// pieces along one variable in one row in any case.
		if name.eq_ignore_ascii_case("piecewise")
			&& args.len() % 2 == 1
			&& let Some((
				MathNode::Call {
					name: inner,
					args: rest,
				},
				first,
			)) = args.split_last()
			&& inner.eq_ignore_ascii_case("piecewise")
			&& rest.len() > 1
		{
			let conditions = first.iter().chain(rest).skip(1).step_by(2);
			let mut names: Vec<String> = conditions.flat_map(crate::engine::free_names).collect();
			names.sort();
			names.dedup();
			if names.len() < 2 {
				return self.call(name, &[first, rest].concat());
			}
		}
		let lower = name.to_lowercase();
		let inverse = '\u{F005}';
		if let Some(base) = lower.strip_suffix(inverse).or_else(|| lower.strip_suffix("⁻¹")) {
			return self.inverse_trig(name, base, args);
		}
		// sinh(sinh⁻¹(u)) is u (the prelude keeps sinh⁻¹ of a number unevaluated).
		if let [
			MathNode::Call {
				name: inner,
				args: inner_args,
			},
		] = args
			&& let [u] = inner_args.as_slice()
			&& matches!(lower.as_str(), "sinh" | "cosh" | "tanh")
		{
			let inner = inner.to_lowercase();
			if inner.strip_suffix(inverse).or_else(|| inner.strip_suffix("⁻¹")) == Some(lower.as_str()) {
				return Ok(format!("({})", self.expr(u)?));
			}
		}
		// Forms that need the argument trees, not just their text.
		match lower.as_str() {
			"system" => {
				let parts = args
					.iter()
					.map(|a| Ok(format!("({})", self.expr(a)?)))
					.collect::<Result<Vec<_>, CasError>>()?;
				return Ok(format!("({})", parts.join(" and ")));
			}
			// A vertical line is `x=a`. The derivative is taken here: Giac 1.9 gives 0 for diff(f__,x__) inside tl__.
			"tangentline" | "normalline" => {
				let (f, x, a) = self.point_args(args)?;
				return Ok(format!(
					"tl__({f},diff({f},{x}),{x},{a},{})",
					u8::from(lower == "normalline")
				));
			}
			// polyEval(coefficients, list): each value separately.
			"polyeval" if matches!(args, [_, MathNode::List(_)]) => {
				let MathNode::List(xs) = &args[1] else {
					return Err(CasError::ti(40));
				};
				let c = self.expr(&args[0])?;
				let parts = xs
					.iter()
					.map(|x| Ok(format!("expand(polyEval({c},{}))", self.expr(x)?)))
					.collect::<Result<Vec<_>, CasError>>()?;
				return Ok(format!("{{{}}}", parts.join(",")));
			}
			_ => {}
		}
		// TI's matrix functions (sin, exp, … of a square matrix) are Giac's analytic ones, computed numerically.
		if let [m] = args
			&& is_square(m)
		{
			let m = self.expr(m)?;
			match lower.as_str() {
				"sin" | "cos" | "tan" | "sinh" | "cosh" | "tanh" | "exp" | "ln" => {
					return Ok(format!("{lower}(evalf({m}))"));
				}
				"√" | "sqrt" => return Ok(format!("sqrt(evalf({m}))")),
				"log" => return Ok(format!("(ln(evalf({m}))/ln(10))")),
				_ => {}
			}
		}
		if let [MathNode::List(items)] = args
			&& ELEMENTWISE.contains(&lower.trim_end_matches('\u{F005}').trim_end_matches("⁻¹"))
		{
			// Giac's ceil and floor of a decimal are whole numbers; TI's stay decimal (ceiling({1.5,x}) is {2.,…}).
			let decimal = |e: &MathNode| {
				let mut f = false;
				crate::engine::visit(e, &mut |c| f |= matches!(c, MathNode::Number(Number::Float(_))));
				f && matches!(lower.as_str(), "floor" | "ceiling" | "int" | "ipart" | "round")
			};
			let parts = items
				.iter()
				.map(|i| {
					let c = self.call(name, std::slice::from_ref(i))?;
					Ok(if decimal(i) { format!("evalf({c})") } else { c })
				})
				.collect::<Result<Vec<_>, CasError>>()?;
			return Ok(format!("{{{}}}", parts.join(",")));
		}
		// Of a matrix, rounding goes element by element and the statistics column by column, each keeping its own
		// exactness (ceiling([[0,1.3]]) is [0,2.]; Giac's ceil would make 2. exact, its variance all decimal).
		if let [MathNode::Matrix(rows)] = args
			&& let Some(width) = rows.first().map(Vec::len)
		{
			let float = |e: &MathNode| {
				let mut f = false;
				crate::engine::visit(e, &mut |c| f |= matches!(c, MathNode::Number(Number::Float(_))));
				f
			};
			if matches!(
				lower.as_str(),
				"abs" | "floor" | "ceiling" | "int" | "ipart" | "fpart" | "round"
			) {
				let mut out = Vec::new();
				for r in rows {
					let mut cells = Vec::new();
					for e in r {
						let c = self.call(name, std::slice::from_ref(e))?;
						cells.push(if float(e) { format!("evalf({c})") } else { c });
					}
					out.push(format!("[{}]", cells.join(",")));
				}
				return Ok(if out.len() == 1 {
					out.remove(0)
				} else {
					format!("[{}]", out.join(","))
				});
			}
			if matches!(
				lower.as_str(),
				"mean" | "median" | "varsamp" | "varpop" | "stdevsamp" | "stdevpop"
			) {
				let cols = (0..width)
					.map(|j| {
						let col: Vec<MathNode> = rows.iter().filter_map(|r| r.get(j).cloned()).collect();
						self.call(name, &[MathNode::List(col)])
					})
					.collect::<Result<Vec<_>, _>>()?;
				return Ok(format!("[{}]", cols.join(",")));
			}
		}
		if let [MathNode::List(items), k] = args
			&& lower == "root"
		{
			let parts = items
				.iter()
				.map(|i| self.root(i, k))
				.collect::<Result<Vec<_>, CasError>>()?;
			return Ok(format!("{{{}}}", parts.join(",")));
		}
		let desolve = u32::from(lower == "desolve");
		self.desolve += desolve;
		let solving = u32::from(matches!(
			lower.as_str(),
			"solve" | "csolve" | "zeros" | "czeros" | "nsolve"
		));
		self.solving += solving;
		// Giac's when() runs the y=2 of a branch as an assignment.
		let condition = |i: usize, x: &MathNode| match lower.as_str() {
			"when" => i == 0 || matches!(x, MathNode::Binary { op: BinaryOp::Eq, .. }),
			_ => lower == "piecewise" && i % 2 == 1,
		};
		// Between 1. and 1000. the engine makes one fraction of a product, which overflows.
		let bounds = [SUM, "σ", "sumseq", PRODUCT, "π", "prodseq"].contains(&lower.as_str());
		let a = args
			.iter()
			.enumerate()
			.map(|(i, x)| match i {
				_ if condition(i, x) => self.condition(x),
				_ if bounds && i > 1 => self.whole(x),
				_ => self.expr(x),
			})
			.collect::<Result<Vec<String>, _>>();
		self.desolve -= desolve;
		self.solving -= solving;
		let a = a?;
		if let Some(internal) = name.strip_prefix(INTERNAL) {
			let mut a = a;
			// The function of an eigenvalue is code of ours, not a text.
			if let ("mf__", Some(MathNode::Str(code))) = (internal, args.get(1)) {
				a[1].clone_from(code);
			}
			return Ok(format!("{internal}({})", a.join(",")));
		}
		let mut a = a;
		// √(2)*√(8) as a bound is 4, not 3.99….
		if matches!(lower.as_str(), "seq" | "σ" | "sumseq" | "π" | "prodseq")
			|| [SUM, PRODUCT].contains(&lower.as_str())
		{
			for (text, b) in a.iter_mut().zip(args).skip(2) {
				if !matches!(b, MathNode::Number(_) | MathNode::Symbol(_)) {
					*text = format!("nw__({text})");
				}
			}
		}
		let n = a.len();
		let arg = |i: usize| a.get(i).cloned().ok_or_else(|| CasError::ti(930));
		let all = a.join(",");
		let one = |g: &str| -> Res {
			match n {
				1 => Ok(format!("{g}({})", a[0])),
				0 => Err(CasError::ti(930)),
				_ => Err(CasError::ti(940)),
			}
		};
		Ok(match lower.as_str() {
			// TI writes csc(π/3) with a rational denominator: (2*√(3))/3.
			"sec" | "csc" => format!("normal({lower}({}))", self.trig_arg(&arg(0)?)),
			"sin" | "cos" | "tan" => {
				let x = arg(0)?;
				format!("{lower}({})", self.trig_arg(&x))
			}
			"cot" => format!("(1/tan({}))", self.trig_arg(&arg(0)?)),
			// TI treats elements under the tolerance as 0 in a matrix of numbers with a decimal in it.
			"det" => match n {
				1 => format!("dt__({0},5e-14*max(rowdim({0}),coldim({0}))*rownorm({0}))", arg(0)?),
				_ => format!("dt__({},{})", arg(0)?, arg(1)?),
			},
			// TI's ln(0) is undef (Giac: −∞), and ln(8) is 3*ln(2).
			"ln" => one("ln__")?,
			// Never expr: Giac's reads a string as Giac code. The own command parses TI's syntax instead.
			"sinh" | "cosh" | "tanh" | "sech" | "csch" | "coth" | "exp" | "abs" | "conj" | "rref" | "diag"
			| "coldim" | "rowdim" | "colnorm" | "rownorm" => one(&lower)?,
			"zeros" | "czeros" | "csolve" | "solve" if n > 2 => {
				format!("{}({},[{}])", giac_case(&lower), a[0], a[1..].join(","))
			}
			// The proof that a number over 151 digits is prime overflows PARI's thread stack and ends Giac 2: over
			// 100 digits the prelude's fi__ and pm__ take the test without a proof.
			"factor" if matches!(args.first(), Some(MathNode::Number(_))) && n == 1 => {
				format!("fi__({},ifactor)", a[0])
			}
			// With decimals TI factors at the decimal roots; Giac's own answer to x^4-3. is wrong.
			"factor" if self.decimal_polynomial(args).is_some() => {
				let x = self.decimal_polynomial(args).unwrap_or_default();
				format!("ff__(\"{}\",{x})", self.fractions(&args[0])?)
			}
			// In an expression too the zeros have the order of the answer: zeros(x^2-4,x)[1] is -2.
			"zeros" | "czeros" if n == 2 && matches!(args[1], MathNode::Symbol(_)) => {
				format!("zo__({}({all}))", giac_case(&lower))
			}
			// Without a variable TI factors over the rationals: x^2-3 stays (collect does not bring in √3).
			"factor" if n == 1 && crate::engine::free_names(&args[0]).is_empty() => format!("fi__({},co__)", a[0]),
			"factor" if n == 1 => format!("co__({})", a[0]),
			// With a variable TI splits each factor at its real roots: a quadratic over
			// √ of its discriminant when that is a positive number or monomial (`(2*x+√(5)+1)*(2*x-√(5)+1)/4`,
			// `(x+√(a))*(x-√(a))`), x^3-c and x^4-c at their radical roots, degree 5 and up at decimal roots.
			// Other factors keep Giac's own factor (prelude fq__).
			"factor" if n == 2 && matches!(args[1], MathNode::Symbol(_)) => format!("fq__({},{})", a[0], a[1]),
			"expand" if n == 2 => format!("ex__({},{})", a[0], a[1]),
			// TI splits a rational function into partial fractions over the rationals, in each variable: x^2-2 stays
			// whole (prelude ea__); Giac's own expand splits it at √2. Other expressions keep TI mode's expand, which a
			// prelude function (read in Xcas mode) cannot call.
			"expand" if n == 1 => format!("ifte(rq__({0}),ea__({0}),expand({0}))", a[0]),
			// A matrix gives the maximum (minimum) of each column.
			"max" | "min" if n == 1 => format!("mx__({},{})", a[0], u8::from(lower == "min")),
			// TI takes numbers only: gcd(x,2) stays. Two lists pair up element by element.
			"gcd" | "lcm" if n == 2 => format!("gc__({},{all})", u8::from(lower == "lcm")),
			"mean" | "varsamp" | "varpop" | "stdevsamp" | "stdevpop" if n == 2 => {
				let kind = match lower.as_str() {
					"mean" => 0,
					"varsamp" => 1,
					"varpop" => 2,
					"stdevsamp" => 3,
					_ => 4,
				};
				format!("wv__({},{},{kind})", a[0], a[1])
			}
			// TI's ref pivots on the largest element of each column.
			"ref" => one("rf__")?,
			"getnum" => one("numer")?,
			"getdenom" => one("denom")?,
			"polyeval" => format!("expand(polyEval({all}))"),
			// TI multiplies the expansion out: 4*sin(φ)*(cos(φ))^2-sin(φ).
			"texpand" => format!("expand({})", one("texpand")?),
			// Giac ends with a crash on one name for both, and on no name.
			"impdif"
				if (n == 3 || n == 4)
					&& !matches!((&args[1], &args[2]), (MathNode::Symbol(x), MathNode::Symbol(y)) if !x.eq_ignore_ascii_case(y)) =>
			{
				return Err(CasError::ti(40));
			}
			"impdif" if n == 3 => format!("implicitdiff({},{},{})", a[0], a[2], a[1]),
			"series" | "taylor" if n < 3 => return Err(CasError::ti(930)),
			"series" | "taylor" => {
				let point = a.get(3).cloned().unwrap_or_else(|| "0".into());
				// At ±∞ Giac's order counts the remainder term too.
				let infinite = matches!(args.get(3), Some(MathNode::Constant(Constant::Infinity)))
					|| matches!(args.get(3), Some(MathNode::Prefix { op: PrefixOp::Neg, arg }) if **arg == MathNode::Constant(Constant::Infinity));
				let order = if infinite {
					format!("({})+1", a[2])
				} else {
					a[2].clone()
				};
				// A fifth argument is the side (1 or -1) that a condition x>a or x<a picked.
				let side = a.get(4).map(|d| format!(",{d}")).unwrap_or_default();
				let call = format!("{lower}({},{}={point},{order}{side})", a[0], a[1]);
				// TI factors each coefficient of a power series: 2*ℯ*(ℯ+1)*(x-1).
				if infinite {
					call
				} else {
					format!("sf__({call},{},{point})", a[1])
				}
			}
			"linsolve" => {
				let mut eqs = Vec::new();
				if let Some(first) = args.first() {
					collect_equations(first, &mut eqs);
				}
				let eqs = eqs.into_iter().map(|e| self.expr(e)).collect::<Result<Vec<_>, _>>()?;
				let vars = match args.get(1) {
					Some(MathNode::List(_)) => arg(1)?.trim_start_matches('{').trim_end_matches('}').to_owned(),
					Some(_) => a[1..].join(","),
					None => return Err(CasError::ti(930)),
				};
				format!("linsolve([{}],[{vars}])", eqs.join(","))
			}
			// With a variable the coefficients are factored; one that is not in the expression factors it whole.
			"comdenom" if n == 2 && !matches!(args[0], MathNode::List(_)) => format!("cx__({all})"),
			"propfrac" if (1..3).contains(&n) => format!("pf__({},{})", a[0], a.get(1).map_or("0", String::as_str)),
			"cfactor" if (1..3).contains(&n) && !matches!(args[0], MathNode::List(_)) => {
				format!("cf__({},{})", a[0], a.get(1).map_or("0", String::as_str))
			}
			"factor" | "expand" | "gcd" | "lcm" | "max" | "min" | "mean" | "median" | "augment" | "simult"
			| "string" | "zeros" | "czeros" | "csolve" | "solve" | "limit" | "propfrac" | "comdenom" | "fmax"
			| "fmin" | "round" | "rowswap" | "rowadd" | "mrow" | "mrowadd" | "submat" | "newlist" | "newmat"
			| "unitv" | "exact" | "domain" | "dominantterm" | "desolve" | "cfactor" => {
				format!("{}({all})", giac_case(&lower))
			}
			// TI's tCollect answers over one denominator: (cos(2*x)+1)/2.
			"tcollect" => format!("comDenom(tCollect({all}))"),
			"√" | "sqrt" if n == 1 && super::back::has_imaginary(&args[0]) => format!("zp__({all},1/2)"),
			"√" | "sqrt" => one("sqrt")?,
			"root" => match n {
				1 => return self.call(nspire_math::SQRT, args),
				2 => self.root(&args[0], &args[1])?,
				_ => return Err(CasError::ti(930)),
			},
			"log" => match n {
				1 => format!("log10({})", arg(0)?),
				// Of numbers, an exact logarithm comes out (log(8,2) is 3).
				_ => format!("lg__({},{})", arg(0)?, arg(1)?),
			},
			"lim" => format!("limit({all})"),
			"approx" => format!("ap__({all})"),
			// Giac's own floor of √(2)*√(8) is 3: the prelude's functions see that it is 4.
			"floor" | "int" => one("fl__")?,
			"ceiling" => one("ce__")?,
			"ipart" => one("ip__")?,
			"fpart" => format!("fPart(nw__({}))", one("")?),
			"isprime" => one("pm__")?,
			"intdiv" => format!("ip__(({})/({}))", arg(0)?, arg(1)?),
			"mod" => {
				let (x, y) = (arg(0)?, arg(1)?);
				format!("when(({y})==0,{x},mo__({x},{y},fl__(({x})/({y}))))")
			}
			"remain" => {
				let (x, y) = (arg(0)?, arg(1)?);
				format!("when(({y})==0,{x},mo__({x},{y},ip__(({x})/({y}))))")
			}
			"sign" => format!("sign({all})"),
			"real" => format!("re({all})"),
			"imag" => format!("im({all})"),
			// Giac's arg in degrees is a decimal; TI's angle(2*𝒊) is 90.
			"angle" => self.trig_result(format!("ag__({all})")),
			// TI multiplies out nCr(z,k) and nPr(z,k) for a whole k: z*(z-1)*(z-2), 1/((z+1)*(z+2)) for k<0.
			"ncr"
				if n == 2
					&& !matches!(args[0], MathNode::Number(_) | MathNode::List(_) | MathNode::Matrix(_))
					&& small_int(&args[1]).is_some_and(|k| (1..=30).contains(&k)) =>
			{
				let (z, k) = (&a[0], small_int(&args[1]).unwrap_or_default());
				let p = (0..k).map(|j| format!("(({z})-{j})")).collect::<Vec<_>>().join("*");
				format!("({p})/factorial({k})")
			}
			"ncr" if n != 2 || !has_name(&args[0], &args[1]) => format!("comb({all})"),
			"npr"
				if n == 2
					&& !matches!(args[0], MathNode::Number(_) | MathNode::List(_) | MathNode::Matrix(_))
					&& small_int(&args[1]).is_some_and(|k| k != 0 && k.abs() <= 30) =>
			{
				let (z, k) = (&a[0], small_int(&args[1]).unwrap_or_default());
				if k > 0 {
					(0..k).map(|j| format!("(({z})-{j})")).collect::<Vec<_>>().join("*")
				} else {
					format!(
						"1/({})",
						(1..=-k).map(|j| format!("(({z})+{j})")).collect::<Vec<_>>().join("*")
					)
				}
			}
			"ncr" | "npr" if n == 2 && has_name(&args[0], &args[1]) => {
				let factorial = |n: &MathNode| MathNode::postfix(PostfixOp::Factorial, n.clone());
				let (z, k) = (&args[0], &args[1]);
				let left = factorial(&MathNode::binary(BinaryOp::Sub, z.clone(), k.clone()));
				let under = if lower == "ncr" {
					MathNode::binary(BinaryOp::Mul, factorial(k), left)
				} else {
					left
				};
				self.expr(&MathNode::binary(BinaryOp::Div, factorial(z), under))?
			}
			"npr" => format!("perm({all})"),
			// Of a number or a name Giac ends with a crash.
			// With a function in the norm, Giac's sum(…,x,2,4) ends the engine.
			"norm" if n == 1 && matches!(args[0], MathNode::Matrix(_)) => format!("frobenius_norm({all})"),
			"norm" if n == 1 => format!("frobenius_norm(ml__({all}))"),
			"trace" if n == 1 => format!("trace(ml__({all}))"),
			"identity" => format!("idn({all})"),
			"dotp" => format!("dot({all})"),
			"crossp" => format!("cross({all})"),
			"colaugment" => format!("transpose(augment(transpose({}),transpose({})))", arg(0)?, arg(1)?),
			"cumulativesum" => format!("cumSum({all})"),
			"δlist" | "Δlist" | "deltalist" => format!("deltalist({all})"),
			"charpoly" => format!("expand(det(({0})-({1})*idn(rowdim({0}))))", arg(0)?, arg(1)?),
			// TI gives decimals in ascending order (real part, then imaginary).
			"eigvl" => format!("so__(evalf([eigenvals({all})]))"),
			"eigvc" => format!("evalf(eigenvects({all}))"),
			"completesquare" => match n {
				0 | 1 => return Err(CasError::ti(930)),
				2 => format!("cs__({},{})", arg(0)?, arg(1)?),
				_ => format!("cs__({},[{}])", arg(0)?, a[1..].join(",")),
			},
			"polycoeffs" | "polydegree" => {
				let p = args.first().ok_or_else(|| CasError::ti(930))?;
				let p = self.expr(&crate::engine::plain_powers(p))?;
				let x = a.get(1).cloned().unwrap_or_else(|| format!("mv__({p})"));
				let call = if lower == "polycoeffs" { "pc__" } else { "degree" };
				format!("{call}(py__({p},{x},1140),{x})")
			}
			"polyquotient" | "polyremainder" => {
				let (p, q) = (arg(0)?, arg(1)?);
				let x = a.get(2).cloned().unwrap_or_else(|| format!("mv__([{p},{q}])"));
				let kind = u8::from(lower == "polyremainder");
				format!("pl__(py__({p},{x},1150),py__({q},{x},1150),{x},{kind})")
			}
			"polygcd" => format!("gcd({all})"),
			"polyroots" | "cpolyroots" => {
				let complex = u8::from(lower == "cpolyroots");
				let approximate = self.settings.calculation == CalculationMode::Approximate;
				let (p, quote) = match args.first() {
					Some(p) if approximate || crate::engine::contains_float(p) => (self.fractions(p)?, "\""),
					_ => (arg(0)?, ""),
				};
				match n {
					1 => format!("pr__({quote}poly2symb(cl__({p}),x__){quote},x__,{complex})"),
					_ => format!("pr__({quote}{p}{quote},{},{complex})", arg(1)?),
				}
			}
			"nsolve" => match (args.get(1), n) {
				// nSolve(eq,x,low,up) searches the interval.
				(Some(MathNode::Symbol(_)), 4) => format!("fsolve({},{}=({})..({}))", a[0], a[1], a[2], a[3]),
				(Some(MathNode::Symbol(_)), _) => format!("fsolve({},{}=0)", arg(0)?, arg(1)?),
				_ => format!("fsolve({all})"),
			},
			"nint" => format!("romberg({all})"),
			"varpop" | "varsamp" | "stdevpop" | "stdevsamp"
				if n == 1 && !crate::engine::free_names(&args[0]).is_empty() =>
			{
				let x = arg(0)?;
				let sample = if lower.ends_with("samp") {
					format!("*size({x})/(size({x})-1)")
				} else {
					String::new()
				};
				format!("vf__(variance({x}){sample},{})", u8::from(lower.starts_with("st")))
			}
			"stdevpop" => format!("stddev({all})"),
			"stdevsamp" => format!("stdDev({all})"),
			"varpop" => format!("variance({all})"),
			"varsamp" => format!("(variance({0})*size({0})/(size({0})-1))", arg(0)?),
			"list\u{25B6}mat" => match n {
				1 => format!("list2mat({0},size({0}))", arg(0)?),
				_ => format!("list2mat({all})"),
			},
			"mat\u{25B6}list" => format!("flatten({all})"),
			"exp\u{25B6}list" => format!("exp2list({all})"),
			// Giac wants whole steps between whole bounds: seq(k,k,√(2),4) counts its steps.
			"seq"
				if (4..=5).contains(&n)
					&& args[2..].iter().any(|b| small_int(b).is_none())
					&& !args[2..].iter().any(has_symbol)
					&& matches!(args[1], MathNode::Symbol(_)) =>
			{
				let MathNode::Symbol(k) = &args[1] else {
					return Err(CasError::ti(140));
				};
				let step = args.get(4).cloned().unwrap_or(MathNode::int(1));
				let steps = MathNode::binary(BinaryOp::Mul, args[1].clone(), step.clone());
				let at = MathNode::binary(BinaryOp::Add, args[2].clone(), steps);
				let body = self.expr(&crate::engine::substitute(&args[0], k, &at))?;
				let step = self.expr(&step)?;
				format!("seq({body},{},0,fl__((({})-({}))/({step})))", a[1], a[3], a[2])
			}
			"seq" if n < 4 => return Err(CasError::ti(930)),
			"seq" => format!("seq({all})"),
			"sum" | "product" if n == 3 || n == 2 => {
				let l = arg(0)?;
				let first = arg(1)?;
				let len = match n {
					3 => format!("({})-({first})+1", arg(2)?),
					_ => format!("size({l})-({first})+1"),
				};
				format!("{lower}(mid({l},{first},{len}))")
			}
			"sum" | "product" => format!("{lower}({all})"),
			// In a solver the equations of a branch stay as they are.
			"when" if self.solving > 0 && args.iter().skip(1).any(states_equation) => {
				let no = if n > 2 { arg(2)? } else { "no__".into() };
				format!("piecewise({},{},{no})", arg(0)?, arg(1)?)
			}
			"when" => match n {
				// Not undef: Giac's own functions (ts__) fail on a when() that holds it. Back reads no__ as undef.
				2 => format!("when({},{},no__)", arg(0)?, arg(1)?),
				3 => format!("when({all})"),
				// The second when() works out only the branch that its condition picks, so a recursion ends.
				_ => {
					let c = arg(0)?;
					format!("when(uc__({c}),'wu__'({all}),when({c},{},{}))", arg(1)?, arg(2)?)
				}
			},
			"piecewise" => {
				let mut parts = Vec::new();
				// A bare undef empties Giac's piecewise.
				let value = |v: &String| if v == "undef" { "ud__".to_owned() } else { v.clone() };
				for pair in a.chunks(2) {
					match pair {
						[v, c] => parts.push(format!("{c},{}", value(v))),
						[v] => parts.push(value(v)),
						_ => {}
					}
				}
				if n % 2 == 0 {
					parts.push("no__".into());
				}
				// piecewise() works out each value twice, so a piecewise in a value would double its time. The answer
				// has a row of when() along one variable as one piecewise.
				let mut names = Vec::new();
				let nested = condition_names(args, &mut names);
				names.sort();
				names.dedup();
				if nested
					&& (n == 3 || names.len() < 2)
					&& !(self.solving > 0 && args.iter().step_by(2).any(states_equation))
				{
					let last = parts.pop().unwrap_or_default();
					return Ok((parts.iter().rev()).fold(last, |no, part| format!("when({part},{no})")));
				}
				format!("piecewise({})", parts.join(","))
			}
			// A list of functions gives each one's length.
			"arclen" if matches!(args.first(), Some(MathNode::List(_))) => {
				let MathNode::List(fs) = &args[0] else {
					return Err(CasError::ti(40));
				};
				let mut rest = args[1..].to_vec();
				let parts = fs
					.iter()
					.map(|f| {
						rest.insert(0, f.clone());
						let p = self.call(name, &rest);
						rest.remove(0);
						p
					})
					.collect::<Result<Vec<_>, _>>()?;
				format!("{{{}}}", parts.join(","))
			}
			"arclen" => match n {
				// Of an undefined function (its derivative stays diff(…)), TI shows the integral. Inline, as
				// Giac 1.9 differentiates a prelude parameter to 0; ifte picks one branch, so arcLen never sees it.
				4 => format!(
					"ifte(inString(string(diff({0},{1})),\"diff\")>0,ig__(sqrt(diff({0},{1})^2+1),{1},{2},{3}),arcLen({all}))",
					a[0], a[1], a[2], a[3]
				),
				_ => return Err(CasError::ti(if n < 4 { 930 } else { 940 })),
			},
			// Orders above one: the total derivative of the first, with y' put in.
			"impdif" if n == 4 => {
				let (x, y) = (&a[1], &a[2]);
				let k = small_int(&args[3])
					.filter(|k| (1..=10).contains(k))
					.ok_or_else(|| CasError::ti(260))?;
				let first = format!("implicitdiff({},{y},{x})", a[0]);
				(1..k).fold(first.clone(), |d, _| format!("(diff({d},{x})+diff({d},{y})*{first})"))
			}
			"impdif" => format!("implicitdiff({all})"),
			"avgrc" => {
				let h = a.get(2).cloned().unwrap_or_else(|| "0.001".into());
				let (f, x) = (arg(0)?, arg(1)?);
				format!("normal((subst({f},{x}={x}+({h}))-({f}))/({h}))")
			}
			"centraldiff" | "nderiv" => {
				let h = a.get(2).cloned().unwrap_or_else(|| "0.001".into());
				let (f, x) = (arg(0)?, arg(1)?);
				format!("normal((subst({f},{x}={x}+({h}))-subst({f},{x}={x}-({h})))/(2*({h})))")
			}
			// The counters get names of their own: Giac puts a stored value in first.
			"constructmat" => {
				let mut body = args.first().cloned().ok_or(CasError::ti(930))?;
				let mut counters = Vec::new();
				for counter in args.iter().skip(1).take(2) {
					let MathNode::Symbol(v) = counter else {
						return Err(CasError::ti(40));
					};
					let own = MathNode::Symbol(format!("{v}\u{1}"));
					body = crate::engine::substitute(&body, v, &own);
					counters.push(self.expr(&own)?);
				}
				format!(
					"makemat(unapply({},{}),{},{})",
					self.expr(&body)?,
					counters.join(","),
					arg(3)?,
					arg(4)?
				)
			}
			"approxrational" => format!("exact({})", arg(0)?),
			_ if lower == DERIVATIVE || lower == "derivative" || lower == "d" => match n {
				2 => format!("diff({},{})", arg(0)?, arg(1)?),
				// An order below zero integrates: d(x^2,x,−1) is x^3/3.
				3 if matches!(&args[2], MathNode::Prefix { op: PrefixOp::Neg, .. }) => {
					let MathNode::Prefix { arg: k, .. } = &args[2] else {
						return Err(CasError::ti(40));
					};
					let k = small_int(k)
						.filter(|k| (1..=20).contains(k))
						.ok_or_else(|| CasError::ti(260))?;
					(0..k).fold(arg(0)?, |f, _| format!("integrate({f},{})", a[1]))
				}
				3 => format!("diff({},{},{})", arg(0)?, arg(1)?, arg(2)?),
				_ => return Err(CasError::ti(if n < 2 { 930 } else { 940 })),
			},
			// Giac gives a list of both when its exact integral has another value than its numeric one; either can be wrong.
			_ if (lower == INTEGRAL || lower == "integral") && n == 4 && !matches!(args[0], MathNode::List(_)) => {
				// The check of an integral in an integral does not come to an end: only the innermost one has it, and the
				// outermost takes one of the engine's two values.
				const OUTER: &str = "li__(0,0,-infinity,infinity,";
				match a[0].contains("li__(") {
					true => format!("{OUTER}integrate({}))", all.replace(OUTER, "(")),
					false => format!("li__({all},integrate({all}))"),
				}
			}
			_ if lower == INTEGRAL || lower == "integral" => format!("integrate({all})"),
			// A closed form in a symbolic bound comes factored: n*(n+1)*(2*n+1)/6.
			_ if lower == SUM || lower == "σ" || lower == "sumseq" => {
				let range = short_range(args);
				if self.open_conditions && range.is_some() {
					format!("sum(seq({all}))")
				} else if let Some((first, last)) = range
					&& has_root(&args[0])
					&& self.settings.calculation != CalculationMode::Approximate
				{
					// One sum of 1000 terms takes over a second.
					let part = |from: i64| format!("sum(seq({},{},{from},{}))", a[0], a[1], last.min(from + 49));
					let parts: Vec<_> = (first..=last).step_by(50).map(part).collect();
					format!("sum([{}])", parts.join(","))
				} else if args.get(3).is_some_and(|b| !matches!(b, MathNode::Number(_))) {
					// Over the rationals: Σ(k^4,k,1,n) has no √(21).
					format!("sq__(sum({all}))")
				} else {
					format!("sum({all})")
				}
			}
			_ if lower == PRODUCT || lower == "π" || lower == "prodseq" => {
				if short_range(args).is_some() && (self.open_conditions || has_root(&args[0])) {
					format!("product(seq({all}))")
				} else if let [c, MathNode::Symbol(k), from, to] = args
					&& !matches!(c, MathNode::List(_) | MathNode::Matrix(_))
					&& !crate::engine::free_names(c).contains(&nspire_math::name_key(k))
					&& (has_symbol(from) || has_symbol(to))
				{
					// The engine has 2^(n+1)/2 for the 2^n of ∏(2,k,1,n).
					format!("({})^(({})-({})+1)", a[0], a[3], a[2])
				} else {
					format!("product({all})")
				}
			}
			_ if lower == SQRT => one("sqrt")?,
			// What the own command left as it is: left(x,2).
			"left" | "right" | "mid" | "instring" => format!("{}({all})", primed(name)),
			_ if crate::commands::is_own(&lower) && crate::commands::waits(&lower).is_none()
				|| TI_ONLY.contains(&lower.as_str()) =>
			{
				return Err(unsupported(name));
			}
			// A user function (or an unknown one, which TI also shows unevaluated).
			_ => user_call(name, args, a),
		})
	}

	fn inverse_trig(&mut self, name: &str, base: &str, args: &[MathNode]) -> Res {
		let g = match base {
			"sin" | "cos" | "tan" | "sec" | "csc" | "cot" | "sinh" | "cosh" | "tanh" | "sech" | "csch" | "coth" => {
				format!("a{base}")
			}
			_ => return Err(unsupported(name)),
		};
		let [x] = args else {
			return Err(CasError::ti(if args.is_empty() { 930 } else { 940 }));
		};
		// Each list element keeps its own exactness and branch.
		if let MathNode::List(items) = x {
			let parts = items
				.iter()
				.map(|i| self.inverse_trig(name, base, std::slice::from_ref(i)))
				.collect::<Result<Vec<_>, _>>()?;
			return Ok(format!("{{{}}}", parts.join(",")));
		}
		let complex = super::back::has_imaginary(x);
		let x = if is_square(x) {
			format!("evalf({})", self.expr(x)?)
		} else {
			self.expr(x)?
		};
		// Giac leaves acsch, asech, acoth, asec, acsc unevaluated: use the reciprocal identities.
		// TI keeps sinh⁻¹ and cosh⁻¹ of an exact number (sinh⁻¹(3), not Giac's ln form): ah__, ch__.
		let call = match base {
			"sinh" => format!("ah__({x})"),
			"cosh" => format!("ch__({x})"),
			"csch" => format!("ah__(1/({x}))"),
			"sech" => format!("ch__(1/({x}))"),
			"coth" => format!("atanh(1/({x}))"),
			// TI's branch: tanh⁻¹(x) for real |x|>1 has imaginary part −π/2 (x>1), undef at ±1.
			"tanh" => format!("ath__({x})"),
			// Giac's sin⁻¹(sin(2+𝒊)) and tan⁻¹(2*𝒊) are not the principal values.
			"tan" if complex => format!("tc__({x})"),
			"csc" => format!("asin(1/({x}))"),
			"sec" => format!("acos(1/({x}))"),
			_ if complex => format!("{g}(sc__({x}))"),
			_ => format!("{g}({x})"),
		};
		Ok(if base.ends_with('h') {
			call
		} else {
			self.trig_result(call)
		})
	}

	/// `f, x, a` or `f, x=a` (tangentLine, normalLine).
	fn point_args(&mut self, args: &[MathNode]) -> Result<(String, String, String), CasError> {
		match args {
			[
				f,
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs,
					rhs,
				},
			] => Ok((self.expr(f)?, self.expr(lhs)?, self.expr(rhs)?)),
			[f, x, a] => Ok((self.expr(f)?, self.expr(x)?, self.expr(a)?)),
			_ => Err(CasError::ti(if args.len() < 2 { 930 } else { 940 })),
		}
	}
}

/// A square matrix literal of at least 2×2 (a matrix function argument).
fn is_square(n: &MathNode) -> bool {
	matches!(n, MathNode::Matrix(rows) if rows.len() > 1 && rows.iter().all(|r| r.len() == rows.len()))
}

/// Functions TI applies to each element of a list separately (each element keeps its exactness).
pub(crate) const ELEMENTWISE: &[&str] = &[
	"sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "sech", "csch", "coth", "ln", "log", "exp", "√",
	"sqrt", "abs", "floor", "ceiling", "int", "ipart", "fpart", "round",
];

/// The equations of `system(…)`, `a and b`, or a list.
fn collect_equations<'n>(n: &'n MathNode, out: &mut Vec<&'n MathNode>) {
	match n {
		MathNode::Call { name, args } if name.eq_ignore_ascii_case("system") => {
			args.iter().for_each(|a| collect_equations(a, out))
		}
		MathNode::List(items) => items.iter().for_each(|a| collect_equations(a, out)),
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => {
			collect_equations(lhs, out);
			collect_equations(rhs, out);
		}
		other => out.push(other),
	}
}

/// Prefix of call names our own commands use to reach a Giac (or prelude) function directly; TI text cannot
/// contain it.
pub(crate) const INTERNAL: &str = "\u{1}";

/// TI built-ins that are neither translated nor our own yet: refused rather than sent as unknown functions.
const TI_ONLY: &[&str] = &["getlockinfo", "getlanginfo", "seqn", "getkey"];

fn is_relation_op(op: BinaryOp) -> bool {
	matches!(
		op,
		BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
	)
}

fn is_relation(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op, .. } if crate::engine::is_relation(*op))
}

/// `a and b and c` → the conditions.
fn collect_and<'n>(n: &'n MathNode, out: &mut Vec<&'n MathNode>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => {
			collect_and(lhs, out);
			collect_and(rhs, out);
		}
		other => out.push(other),
	}
}

/// A whole number written in the input (`3`, `-3`).
fn small_int(n: &MathNode) -> Option<i64> {
	use num_traits::ToPrimitive;
	match n {
		MathNode::Number(Number::Integer(v)) => v.to_i64(),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => small_int(arg).map(|v| -v),
		_ => None,
	}
}

/// Giac spells a few TI-89 names with other capitals.
fn giac_case(lower: &str) -> String {
	match lower {
		"czeros" => "cZeros",
		"csolve" => "cSolve",
		"propfrac" => "propFrac",
		"tcollect" => "tCollect",
		"texpand" => "tExpand",
		"getnum" => "getNum",
		"getdenom" => "getDenom",
		"comdenom" => "comDenom",
		"fmax" => "fMax",
		"fmin" => "fMin",
		"fpart" => "fPart",
		"ipart" => "iPart",
		"rowswap" => "rowSwap",
		"dominantterm" => "dominantTerm",
		"desolve" => "deSolve",
		"linsolve" => "solve",
		"rowadd" => "rowAdd",
		"mrow" => "mRow",
		"mrowadd" => "mRowAdd",
		"submat" => "subMat",
		"newlist" => "newList",
		"newmat" => "newMat",
		"polyeval" => "polyEval",
		"unitv" => "unitV",
		other => other,
	}
	.to_owned()
}

/// The elements of `{a,void}-{b,c}` one by one: for the engine a void element is a name, and `{void}-{void}` were 0.
fn beside_void(op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> Option<Vec<MathNode>> {
	let items = |n: &MathNode| match n {
		MathNode::List(items) => Some(items.clone()),
		_ => None,
	};
	// A call can answer with a list.
	let mut calls = false;
	for n in [lhs, rhs].into_iter().filter(|n| !matches!(n, MathNode::List(_))) {
		crate::engine::visit(n, &mut |c| calls |= matches!(c, MathNode::Call { .. }));
	}
	if calls {
		return None;
	}
	let one = |a: &MathNode, b: &MathNode| match (a, b) {
		(MathNode::Void, _) | (_, MathNode::Void) => MathNode::Void,
		_ => MathNode::binary(op, a.clone(), b.clone()),
	};
	let all: Vec<MathNode> = match (items(lhs), items(rhs)) {
		(Some(a), Some(b)) if a.len() == b.len() => a.iter().zip(&b).map(|(a, b)| one(a, b)).collect(),
		(Some(a), None) if !matches!(rhs, MathNode::Matrix(_)) => a.iter().map(|a| one(a, rhs)).collect(),
		(None, Some(b)) if !matches!(lhs, MathNode::Matrix(_)) => b.iter().map(|b| one(lhs, b)).collect(),
		_ => return None,
	};
	all.contains(&MathNode::Void).then_some(all)
}

/// Whether one of two arguments has a name in it, and none is a list or a matrix.
fn has_name(a: &MathNode, b: &MathNode) -> bool {
	let several = |n: &MathNode| matches!(n, MathNode::List(_) | MathNode::Matrix(_));
	!several(a) && !several(b) && [a, b].iter().any(|n| !crate::engine::free_names(n).is_empty())
}

/// The whole number of a sum with a name in it when TI takes it out of a factorial: 1 of `(z+1)!`, -2 of `(z-2)!`.
fn offset(n: &MathNode) -> Option<i64> {
	let mut terms = Vec::new();
	crate::engine::signed_terms(n, false, &mut terms);
	let mut k = 0i64;
	for (negative, t) in &terms {
		if let Some(v) = small_int(t) {
			k = k.checked_add(if *negative { -v } else { v })?;
		}
	}
	(k != 0 && k.abs() <= 2 && !crate::engine::free_names(n).is_empty()).then_some(k)
}

/// The two whole numbers of a sum or product between them with at most 1000 terms.
fn short_range(args: &[MathNode]) -> Option<(i64, i64)> {
	let whole = |i: usize| match args.get(i)? {
		MathNode::Number(Number::Integer(v)) => i64::try_from(v).ok(),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => match arg.as_ref() {
			MathNode::Number(Number::Integer(v)) => i64::try_from(v).ok().map(|v| -v),
			_ => None,
		},
		_ => None,
	};
	Some((whole(2)?, whole(3)?)).filter(|(a, b)| (0..1000).contains(&b.saturating_sub(*a)))
}

/// A text with its signs as codes: Giac's reader changes `..`, `≠`, `²`, `\` and others inside quotes too.
fn coded_text(s: &str) -> String {
	s.chars()
		.map(|c| match c {
			' ' | '_' => c.to_string(),
			c if c.is_ascii_alphanumeric() => c.to_string(),
			c => format!("~{:06x}", u32::from(c)),
		})
		.collect()
}

/// The text of [`coded_text`].
pub(super) fn decoded_text(s: &str) -> String {
	let mut parts = s.split('~');
	let mut out = parts.next().unwrap_or_default().to_owned();
	for part in parts {
		let sign = part
			.get(..6)
			.and_then(|hex| u32::from_str_radix(hex, 16).ok())
			.and_then(char::from_u32);
		match sign {
			Some(c) => {
				out.push(c);
				out.push_str(&part[6..]);
			}
			None => {
				out.push('~');
				out.push_str(part);
			}
		}
	}
	out
}

/// A decimal as Giac float text, always with a point: `1.5`, `2.0`, `1.5e-30`.
pub(crate) fn float_text(d: &Decimal) -> String {
	let digits = d.digits.to_string();
	let e = d.exponent + digits.len() as i64 - 1;
	let (head, tail) = digits.split_at(1);
	let tail = if tail.is_empty() { "0" } else { tail };
	if e == 0 {
		format!("{head}.{tail}")
	} else {
		format!("{head}.{tail}e{e}")
	}
}

/// A decimal as an exact Giac rational (Exact mode).
fn exact_decimal(d: &Decimal) -> String {
	if d.exponent >= 0 {
		format!("{}", &d.digits * BigUint::from(10u32).pow(d.exponent as u32))
	} else {
		format!("({}/{})", d.digits, BigUint::from(10u32).pow((-d.exponent) as u32))
	}
}

fn sum_of_rows(op: BinaryOp, l: &str, r: &str) -> String {
	format!("sm__({l},{r},{})", if op == BinaryOp::Add { 1 } else { -1 })
}

fn user_call(name: &str, args: &[MathNode], codes: Vec<String>) -> String {
	// Of an undefined f() Giac 2.0 makes f, and 2.1 an error: it stays as a name of its own.
	if args.is_empty() {
		return format!("zc__({},{})", primed(name), mangle(&format!("{name}()")));
	}
	let codes: Vec<String> = args.iter().zip(codes).map(|(n, code)| as_list(n, code)).collect();
	format!("{}({})", primed(name), codes.join(","))
}

/// A matrix with more rows than columns, or fewer.
pub(crate) fn is_oblong(n: &MathNode) -> bool {
	match n {
		MathNode::Matrix(rows) => rows.first().is_some_and(|r| r.len() != rows.len()),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => is_oblong(arg),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => match (lhs.as_ref(), rhs.as_ref()) {
			(MathNode::Number(_), m) | (m, MathNode::Number(_)) => is_oblong(m),
			_ => false,
		},
		_ => false,
	}
}

/// Functions whose answer is a list.
const LISTS: &[&str] = &[
	"seq",
	"zeros",
	"czeros",
	"polycoeffs",
	"polyroots",
	"cpolyroots",
	"newlist",
	"deltalist",
	"\u{3B4}list",
	"\u{394}list",
	"cumulativesum",
	"mat\u{25B6}list",
	"exp\u{25B6}list",
];

/// The code of `n` for a place that takes a list element by element. A call that can answer with a list gives Giac a
/// vector, and vector+5 is a polynomial there.
pub(crate) fn as_list(n: &MathNode, code: String) -> String {
	let mut found = false;
	if matches!(n, MathNode::Call { .. }) {
		crate::engine::visit(n, &mut |c| {
			found |= match c {
				MathNode::List(_) => true,
				MathNode::Call { name, .. } => LISTS.contains(&name.to_lowercase().as_str()),
				_ => false,
			}
		});
	}
	if found { format!("vl__({code})") } else { code }
}

fn named(n: &MathNode) -> bool {
	!crate::engine::free_names(n).is_empty()
}

/// 0 for `≤`, 1 for `<`, 2 for `≥` and 3 for `>`, as the prelude reads them.
fn order_code(op: BinaryOp) -> u8 {
	u8::from(matches!(op, BinaryOp::Lt | BinaryOp::Gt)) + 2 * u8::from(matches!(op, BinaryOp::Gt | BinaryOp::Ge))
}

/// Whole numbers and what +, −, · and / make of them.
fn numbers_only(n: &MathNode) -> bool {
	match n {
		MathNode::Number(Number::Integer(_)) => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => numbers_only(arg),
		MathNode::Binary { op, lhs, rhs } => {
			matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div)
				&& numbers_only(lhs)
				&& numbers_only(rhs)
		}
		_ => false,
	}
}

/// Whether `x^k` is a list of numbers to the power of a fraction.
fn is_root_of_numbers(x: &MathNode, k: &MathNode) -> bool {
	let fraction = numbers_only(k) && !matches!(k, MathNode::Number(_) | MathNode::Prefix { .. });
	fraction && matches!(x, MathNode::List(items) if !items.is_empty() && items.iter().all(numbers_only))
}

/// Whether a root of a name is in `n`: the engine makes one fraction with huge numbers of Σ(1/√(k),k,1,60).
fn has_root(n: &MathNode) -> bool {
	let mut found = false;
	crate::engine::visit(n, &mut |c| {
		found |= match c {
			MathNode::Call { name, args } if name == SQRT || name.eq_ignore_ascii_case("norm") => {
				args.iter().any(has_symbol)
			}
			MathNode::Binary {
				op: BinaryOp::Pow,
				lhs,
				rhs,
			} => matches!(rhs.as_ref(), MathNode::Binary { op: BinaryOp::Div, .. }) && has_symbol(lhs),
			_ => false,
		}
	});
	found
}

/// Whether a name appears in `n`.
fn has_symbol(n: &MathNode) -> bool {
	let mut found = false;
	crate::engine::visit(n, &mut |c| found |= matches!(c, MathNode::Symbol(_)));
	found
}

/// The names in the conditions of a piecewise and of those in its values; whether there are some of those.
fn condition_names(args: &[MathNode], names: &mut Vec<String>) -> bool {
	names.extend(args.iter().skip(1).step_by(2).flat_map(crate::engine::free_names));
	let mut nested = false;
	for v in args.iter().step_by(2) {
		if let MathNode::Call { name, args } = v
			&& name.eq_ignore_ascii_case("piecewise")
		{
			condition_names(args, names);
			nested = true;
		}
	}
	nested
}

#[cfg(test)]
mod tests {
	use super::*;
	use nspire_math::parse;

	fn tx(text: &str) -> String {
		let s = DisplaySettings::default();
		Translator::new(&s)
			.expr(&parse(text).expect("parses"))
			.expect("translates")
	}

	#[test]
	fn mangling_round_trips() {
		for name in ["x", "L1", "stat.RegEqn", "θ", "a_b", "z_", "x__y", "λ2"] {
			let m = mangle(name);
			assert!(m.chars().all(|c| c.is_ascii_alphanumeric()), "{m}");
			assert_eq!(demangle(&m), Some(name.to_ascii_lowercase()), "{name}");
		}
		assert_eq!(mangle("X"), mangle("x"));
		assert_eq!(demangle("pi"), None);
		assert_eq!(demangle("tZ"), None);
		assert_eq!(demangle("tZaQ"), None);
		assert!(!mangle("f").contains('_'));
	}

	#[test]
	fn texts_keep_their_signs() {
		for s in ["", "a b", "μ ≠ μ0", "{...}", "\\~\"é~", "~00", "sx\u{a0}:= s₋₁x"] {
			assert_eq!(decoded_text(&coded_text(s)), s);
		}
		assert_eq!(decoded_text("a~b"), "a~b");
	}

	#[test]
	fn floats_keep_their_digits() {
		let d = |digits: u32, exponent| Decimal::new(num_bigint::BigUint::from(digits), exponent);
		assert_eq!(float_text(&d(15, -1)), "1.5");
		assert_eq!(float_text(&d(2, 0)), "2.0");
		assert_eq!(float_text(&d(15, -31)), "1.5e-30");
		assert_eq!(float_text(&d(12345, 3)), "1.2345e7");
	}

	#[test]
	fn translates_core_forms() {
		assert_eq!(tx("x^2"), "((tZx)^(2))");
		assert_eq!(tx("{1,2}"), "{1,2}");
		assert_eq!(tx("[[1,2][3,4]]"), "[[1,2],[3,4]]");
		assert_eq!(tx("[1,2]"), "[1,2]");
		assert_eq!(tx("\"a\""), "\"a\"");
		assert_eq!(tx("@i"), "(sqrt(-1))");
		assert_eq!(tx("log(x)"), "log10(tZx)");
		assert!(tx("d(x^3,x,3)|x=3").starts_with("sb__(subst(diff("));
	}
}
