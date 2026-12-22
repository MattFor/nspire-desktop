//! TI's result display: how a result tree is shown under the document settings.
//!
//! Number rules, from TI's own displays (oracle runs and the reference guide):
//!
//! - **Float n** (default Float6): a value of magnitude ≥ 1 is rounded to n significant digits and shown in fixed
//!   notation while it has at most n integer digits (`77641.1`, `−3426.7`), else in E notation (`1.14336ᴇ7`). A
//!   value below 1 is rounded to n decimal places (`0.212493`, `0.009241`, `0.000033`) and switches to E notation
//!   only when that rounds to zero (`2.812ᴇ−10`). Trailing zeros go; whole numbers keep the point (`2.`, `−3.`).
//! - **Fix n**: n decimal places, trailing zeros kept; E notation from 10¹² up and when the value rounds to zero
//!   **\[inferred\]**.
//! - **Scientific / Engineering**: one (or one to three, exponent a multiple of 3) integer digits and an
//!   exponent, which is always written, even `ᴇ0`.
//! - `sp:full` uses 14 significant digits ([`format_full`]), in E notation below 0.001.
//! - Base Hex/Binary shows integer results as `0h…`/`0b…`, negative ones in 64-bit two's complement.
//! - Approximate mode shows exact integers and integer fractions as decimals; Auto keeps them exact.
//! - Complex results: rectangular `a+b·𝒊` with `𝒊` last; polar `ℯ^(θ·𝒊)·r` in Radian mode, `(r∠θ)` otherwise.

use crate::node::{BinaryOp, Constant, Decimal, MathNode, Number, PrefixOp, Radix};
use num_bigint::{BigInt, BigUint, Sign};
use num_traits::{ToPrimitive, Zero};

/// Display Digits (getMode 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayDigits {
	/// "Float": up to 12 significant digits.
	Float,
	/// "Float1" … "Float12": up to n significant digits.
	FloatN(u8),
	/// "Fix0" … "Fix12": exactly n decimal places.
	Fix(u8),
}

/// Angle (getMode 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngleMode {
	/// Radian.
	Radian,
	/// Degree.
	Degree,
	/// Gradian.
	Gradian,
}

/// Exponential Format (getMode 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExponentFormat {
	/// Fixed notation where it fits.
	Normal,
	/// Always `m.mmmᴇk`.
	Scientific,
	/// Always E notation with an exponent that is a multiple of 3.
	Engineering,
}

/// Real or Complex Format (getMode 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComplexFormat {
	/// Real: non-real results are an error (the engine's decision).
	Real,
	/// Rectangular `a+b·𝒊`.
	Rectangular,
	/// Polar.
	Polar,
}

/// Auto or Approximate (getMode 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalculationMode {
	/// Exact unless a decimal number appears.
	Auto,
	/// Always decimal.
	Approximate,
	/// Always exact.
	Exact,
}

/// Vector Format (getMode 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorFormat {
	/// `[x,y,z]`
	Rectangular,
	/// `[r,∠θ,z]`
	Cylindrical,
	/// `[ρ,∠θ,∠φ]`
	Spherical,
}

/// Base (getMode 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
	/// Decimal.
	Decimal,
	/// Hexadecimal `0h…`.
	Hex,
	/// Binary `0b…`.
	Binary,
}

/// Unit System (getMode 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSystem {
	/// SI.
	Si,
	/// Eng/US.
	EngUs,
}

/// CAS Mode (document setting `casAndExactMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CasMode {
	/// CAS on.
	On,
	/// Exact arithmetic without symbolic algebra.
	ExactArithmetic,
	/// CAS off: numeric only.
	Off,
}

/// The document settings that affect calculation and display (`Document.xml/settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplaySettings {
	/// Display Digits (`ddig`).
	pub digits: DisplayDigits,
	/// Angle (`angf`).
	pub angle: AngleMode,
	/// Exponential Format (`expf`).
	pub exponent: ExponentFormat,
	/// Real or Complex Format (`cplxf`).
	pub complex: ComplexFormat,
	/// Calculation Mode (`exapp`).
	pub calculation: CalculationMode,
	/// Vector Format (`vectf`).
	pub vector: VectorFormat,
	/// Base (`base`).
	pub base: Base,
	/// Unit System (`unit`).
	pub unit_system: UnitSystem,
	/// CAS Mode (`casAndExactMode`).
	pub cas: CasMode,
}

impl Default for DisplaySettings {
	/// TI's defaults: Float6, Radian, Normal, Real, Auto, Rectangular, Decimal, SI, CAS on.
	fn default() -> Self {
		DisplaySettings {
			digits: DisplayDigits::FloatN(6),
			angle: AngleMode::Radian,
			exponent: ExponentFormat::Normal,
			complex: ComplexFormat::Real,
			calculation: CalculationMode::Auto,
			vector: VectorFormat::Rectangular,
			base: Base::Decimal,
			unit_system: UnitSystem::Si,
			cas: CasMode::On,
		}
	}
}

impl DisplaySettings {
	/// Settings from `Document.xml` `settings` children (name, value), as `nspire_tns::Document::settings` lists
	/// them. Values use getMode's numbering (`ddig` 7 = Float6, `angf` 1 = Radian); unknown names and values keep
	/// the default. `cplxf` 4, found in documents from older versions, is read as Real **\[inferred\]**.
	pub fn from_document<'a>(settings: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
		let mut s = DisplaySettings::default();
		for (name, value) in settings {
			let Ok(v) = value.trim().parse::<u8>() else { continue };
			let mode = match name {
				"ddig" => 1,
				"angf" => 2,
				"expf" => 3,
				"cplxf" if v == 4 => {
					s.complex = ComplexFormat::Real;
					continue;
				}
				"cplxf" => 4,
				"exapp" => 5,
				"vectf" => 6,
				"base" => 7,
				"unit" => 8,
				"casAndExactMode" => {
					s.cas = match v {
						2 => CasMode::ExactArithmetic,
						3 => CasMode::Off,
						_ => CasMode::On,
					};
					continue;
				}
				_ => continue,
			};
			let _ = s.set_mode(mode, v);
		}
		s
	}

	/// The integer `getMode(mode)` returns (modes 1–8, reference guide p. 85); `None` for other modes.
	pub fn mode(&self, mode: u8) -> Option<u8> {
		Some(match mode {
			1 => match self.digits {
				DisplayDigits::Float => 1,
				DisplayDigits::FloatN(n) => 1 + n,
				DisplayDigits::Fix(n) => 14 + n,
			},
			2 => self.angle as u8 + 1,
			3 => self.exponent as u8 + 1,
			4 => self.complex as u8 + 1,
			5 => self.calculation as u8 + 1,
			6 => self.vector as u8 + 1,
			7 => self.base as u8 + 1,
			8 => self.unit_system as u8 + 1,
			_ => return None,
		})
	}

	/// `setMode(mode, value)`; `false` (nothing changed) for an unknown mode or value.
	pub fn set_mode(&mut self, mode: u8, value: u8) -> bool {
		let pick3 = |v: u8| (1..=3).contains(&v).then(|| v - 1);
		match mode {
			1 => match value {
				1 => self.digits = DisplayDigits::Float,
				2..=13 => self.digits = DisplayDigits::FloatN(value - 1),
				14..=26 => self.digits = DisplayDigits::Fix(value - 14),
				_ => return false,
			},
			2 => match pick3(value) {
				Some(i) => self.angle = [AngleMode::Radian, AngleMode::Degree, AngleMode::Gradian][usize::from(i)],
				None => return false,
			},
			3 => match pick3(value) {
				Some(i) => {
					self.exponent = [
						ExponentFormat::Normal,
						ExponentFormat::Scientific,
						ExponentFormat::Engineering,
					][usize::from(i)]
				}
				None => return false,
			},
			4 => match pick3(value) {
				Some(i) => {
					self.complex =
						[ComplexFormat::Real, ComplexFormat::Rectangular, ComplexFormat::Polar][usize::from(i)]
				}
				None => return false,
			},
			5 => match pick3(value) {
				Some(i) => {
					self.calculation = [
						CalculationMode::Auto,
						CalculationMode::Approximate,
						CalculationMode::Exact,
					][usize::from(i)]
				}
				None => return false,
			},
			6 => match pick3(value) {
				Some(i) => {
					self.vector = [
						VectorFormat::Rectangular,
						VectorFormat::Cylindrical,
						VectorFormat::Spherical,
					][usize::from(i)]
				}
				None => return false,
			},
			7 => match pick3(value) {
				Some(i) => self.base = [Base::Decimal, Base::Hex, Base::Binary][usize::from(i)],
				None => return false,
			},
			8 => match value {
				1 => self.unit_system = UnitSystem::Si,
				2 => self.unit_system = UnitSystem::EngUs,
				_ => return false,
			},
			_ => return false,
		}
		true
	}

	/// `getMode(0)`: `{1,v1,2,v2,…,8,v8}`.
	pub fn all_modes(&self) -> Vec<u8> {
		(1..=8).flat_map(|m| [m, self.mode(m).unwrap_or(0)]).collect()
	}
}

/// A result tree as TI displays it (`sp:disp`).
pub fn format_result(node: &MathNode, settings: &DisplaySettings) -> MathNode {
	Formatter {
		s: settings,
		significant: None,
	}
	.node(node)
}

/// A result tree at full precision (`sp:full`): 14 significant digits, otherwise as displayed.
pub fn format_full(node: &MathNode, settings: &DisplaySettings) -> MathNode {
	Formatter {
		s: settings,
		significant: Some(14),
	}
	.node(node)
}

/// One approximate real number as displayed (negative values come back as negation).
pub fn format_float(value: f64, settings: &DisplaySettings) -> MathNode {
	Formatter {
		s: settings,
		significant: None,
	}
	.float(value)
}

/// One numeric complex value `re + im·𝒊` as displayed in the settings' complex format (Real shows like
/// Rectangular: whether a non-real result is an error is the engine's decision).
pub fn format_complex(re: f64, im: f64, settings: &DisplaySettings) -> MathNode {
	Formatter {
		s: settings,
		significant: None,
	}
	.complex(re, im)
}

/// An exact integer as displayed: decimal, or `0h…` / `0b…` in Hex / Binary base (64-bit two's complement).
pub fn format_integer(value: &BigInt, settings: &DisplaySettings) -> MathNode {
	let radix = match settings.base {
		Base::Decimal => {
			let n = MathNode::Number(Number::Integer(value.magnitude().clone()));
			return if value.sign() == Sign::Minus {
				MathNode::negate(n)
			} else {
				n
			};
		}
		Base::Hex => Radix::Hex,
		Base::Binary => Radix::Binary,
	};
	MathNode::Number(Number::Based {
		radix,
		value: BigUint::from(wrap_i64(value) as u64),
	})
}

/// TI's 64-bit range for based integers: a symmetric modulo into −2⁶³ … 2⁶³−1.
fn wrap_i64(value: &BigInt) -> i64 {
	let m = BigInt::from(1u8) << 64;
	let mut r: BigInt = value % &m;
	if r.sign() == Sign::Minus {
		r += &m;
	}
	// Two's complement reinterpretation of the low 64 bits.
	r.to_u64().map_or(0, |u| u as i64)
}

/// Decimal digits of a value: `0.d₁d₂… × 10^point`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Digits {
	digits: Vec<u8>,
	point: i64,
}

impl Digits {
	fn from_decimal(d: &Decimal) -> Self {
		let s = d.digits.to_string();
		let digits: Vec<u8> = s.bytes().map(|b| b - b'0').collect();
		Digits {
			point: digits.len() as i64 + d.exponent,
			digits,
		}
		.trimmed()
	}

	/// Shortest decimal digits of a finite `f64` magnitude.
	fn from_f64(x: f64) -> Self {
		let s = format!("{:e}", x.abs());
		let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
		let exp: i64 = exp.parse().unwrap_or(0);
		let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
		Digits { digits, point: exp + 1 }.trimmed()
	}

	fn trimmed(mut self) -> Self {
		while self.digits.first() == Some(&0) {
			self.digits.remove(0);
			self.point -= 1;
		}
		while self.digits.last() == Some(&0) {
			self.digits.pop();
		}
		if self.digits.is_empty() {
			self.point = 0;
		}
		self
	}

	fn is_zero(&self) -> bool {
		self.digits.is_empty()
	}

	/// Keep `keep` leading digits, rounding half away from zero.
	fn round_to(&self, keep: i64) -> Self {
		if keep >= self.digits.len() as i64 {
			return self.clone();
		}
		if keep < 0 {
			return Digits {
				digits: vec![],
				point: 0,
			};
		}
		let keep = keep as usize;
		let mut digits = self.digits[..keep].to_vec();
		let mut point = self.point;
		if self.digits[keep] >= 5 {
			let mut i = keep;
			loop {
				if i == 0 {
					digits.insert(0, 1);
					point += 1;
					break;
				}
				i -= 1;
				if digits[i] == 9 {
					digits[i] = 0;
				} else {
					digits[i] += 1;
					break;
				}
			}
		}
		Digits { digits, point }.trimmed()
	}

	fn significant(&self, n: u8) -> Self {
		self.round_to(i64::from(n))
	}

	fn decimals(&self, n: u8) -> Self {
		self.round_to(self.point + i64::from(n))
	}

	/// As a [`Decimal`]; `min_decimals` keeps trailing zeros (Fix mode), `e` is the written exponent.
	fn to_decimal(&self, min_decimals: Option<u8>, e: Option<i64>) -> Decimal {
		let mut digits = self.digits.clone();
		let mut exponent = self.point - digits.len() as i64;
		if let Some(min) = min_decimals {
			let shift = e.unwrap_or(0);
			while -(exponent - shift) < i64::from(min) {
				digits.push(0);
				exponent -= 1;
			}
		}
		let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
		let value = BigUint::parse_bytes(text.as_bytes(), 10).unwrap_or_default();
		Decimal {
			digits: value,
			exponent,
			e_notation: e,
		}
	}
}

struct Formatter<'a> {
	s: &'a DisplaySettings,
	/// Overrides the display digits (full precision).
	significant: Option<u8>,
}

impl Formatter<'_> {
	fn node(&self, n: &MathNode) -> MathNode {
		if let Some((re, im)) = numeric_complex(n) {
			return self.complex(re, im);
		}
		match n {
			MathNode::Number(num) => self.number(num, false),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => match arg.as_ref() {
				MathNode::Number(num) => self.number(num, true),
				_ => MathNode::negate(self.node(arg)),
			},
			MathNode::Binary {
				op: BinaryOp::Div,
				lhs,
				rhs,
			} if self.s.calculation == CalculationMode::Approximate => match (as_integer(lhs), as_integer(rhs)) {
				(Some(a), Some(b)) if !b.is_zero() => self.float(ratio(&a, &b)),
				_ => self.binary(BinaryOp::Div, lhs, rhs),
			},
			// The power of a unit is part of its name: `_m^2` in Approximate too.
			MathNode::Binary {
				op: BinaryOp::Pow, lhs, ..
			} if matches!(lhs.as_ref(), MathNode::Unit(_)) => n.clone(),
			MathNode::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
			MathNode::Prefix { op, arg } => MathNode::prefix(*op, self.node(arg)),
			MathNode::Postfix { op, arg } => MathNode::postfix(*op, self.node(arg)),
			MathNode::List(items) => MathNode::List(items.iter().map(|i| self.node(i)).collect()),
			MathNode::Matrix(rows) => {
				if let Some(v) = self.vector(rows) {
					return v;
				}
				MathNode::Matrix(rows.iter().map(|r| r.iter().map(|c| self.node(c)).collect()).collect())
			}
			MathNode::Call { name, args } => MathNode::Call {
				name: name.clone(),
				args: args.iter().map(|a| self.node(a)).collect(),
			},
			MathNode::Index { base, indices } => MathNode::Index {
				base: Box::new(self.node(base)),
				indices: indices.iter().map(|i| self.node(i)).collect(),
			},
			other => other.clone(),
		}
	}

	fn binary(&self, op: BinaryOp, lhs: &MathNode, rhs: &MathNode) -> MathNode {
		// The exponent of an exact polar form: ℯ^(𝒊*π/4).
		if op == BinaryOp::Pow && matches!(lhs, MathNode::Constant(Constant::E)) && polar_exponent(rhs) {
			return MathNode::binary(op, lhs.clone(), rhs.clone());
		}
		// ℯ^(1.5708*𝒊)*2. keeps its order, whatever the complex format.
		if let (
			BinaryOp::Pow,
			MathNode::Constant(Constant::E),
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs: t,
				rhs: i,
			},
		) = (op, lhs, rhs)
			&& **i == MathNode::Constant(Constant::I)
		{
			let turn = MathNode::binary(BinaryOp::Mul, self.node(t), i.as_ref().clone());
			return MathNode::binary(op, lhs.clone(), turn);
		}
		let (l, r) = (self.node(lhs), self.node(rhs));
		if op == BinaryOp::Mul && is_turn(&l) {
			return MathNode::binary(op, l, r);
		}
		if op == BinaryOp::Mul {
			return order_product(MathNode::binary(op, l, r));
		}
		MathNode::binary(op, l, r)
	}

	fn number(&self, num: &Number, negative: bool) -> MathNode {
		let sign = |n: MathNode| if negative { MathNode::negate(n) } else { n };
		match num {
			Number::Float(d) => self.digits(&Digits::from_decimal(d), negative),
			Number::Integer(v) | Number::Based { value: v, .. } => {
				if self.s.calculation == CalculationMode::Approximate {
					let d = Decimal::new(v.clone(), 0);
					return self.digits(&Digits::from_decimal(&d), negative);
				}
				if self.s.base != Base::Decimal {
					let signed = BigInt::from_biguint(if negative { Sign::Minus } else { Sign::Plus }, v.clone());
					return format_integer(&signed, self.s);
				}
				sign(MathNode::Number(Number::Integer(v.clone())))
			}
		}
	}

	fn float(&self, x: f64) -> MathNode {
		if x.is_nan() {
			return MathNode::Constant(Constant::Undef);
		}
		if x.is_infinite() {
			let inf = MathNode::Constant(Constant::Infinity);
			return if x < 0.0 { MathNode::negate(inf) } else { inf };
		}
		self.digits(&Digits::from_f64(x), x.is_sign_negative() && x != 0.0)
	}

	/// TI's display of an approximate number with these digits.
	fn digits(&self, d: &Digits, negative: bool) -> MathNode {
		let dec = self.decimal(d);
		let node = MathNode::Number(Number::Float(dec.clone()));
		if negative && !dec.is_zero() {
			MathNode::negate(node)
		} else {
			node
		}
	}

	fn decimal(&self, d: &Digits) -> Decimal {
		let (n, fix) = match (self.significant, self.s.digits) {
			(Some(n), _) => (n, false),
			(None, DisplayDigits::Float) => (12, false),
			(None, DisplayDigits::FloatN(n)) => (n.clamp(1, 14), false),
			(None, DisplayDigits::Fix(n)) => (n.min(12), true),
		};
		if d.is_zero() {
			return match (fix, self.s.exponent) {
				(true, ExponentFormat::Normal) => Digits::default_zero().to_decimal(Some(n), None),
				(false, ExponentFormat::Normal) => Decimal::new(BigUint::zero(), 0),
				(_, _) => Decimal {
					digits: BigUint::zero(),
					exponent: 0,
					e_notation: Some(0),
				},
			};
		}
		match self.s.exponent {
			ExponentFormat::Normal => {
				if fix {
					let r = d.decimals(n);
					if r.is_zero() || r.point > 12 {
						return self.e_notation(d, n, true, 1);
					}
					return r.to_decimal(Some(n), None);
				}
				// Full precision keeps 14 digits of a small number too (`0.0010116770082777`, `1.0313282166025ᴇ−4`).
				if self.significant.is_some() && d.point < -2 {
					return self.e_notation(d, n, false, 1);
				}
				if d.point >= 1 || self.significant.is_some() {
					let r = d.significant(n);
					if r.point > i64::from(n) {
						return self.e_notation(d, n, false, 1);
					}
					r.to_decimal(None, None)
				} else {
					let r = d.decimals(n);
					if r.is_zero() {
						return self.e_notation(d, n, false, 1);
					}
					r.to_decimal(None, None)
				}
			}
			ExponentFormat::Scientific => self.e_notation(d, n, fix, 1),
			ExponentFormat::Engineering => self.e_notation(d, n, fix, 3),
		}
	}

	/// E notation with the exponent a multiple of `step`; `n` significant digits, or `n` decimals in Fix.
	fn e_notation(&self, d: &Digits, n: u8, fix: bool, step: i64) -> Decimal {
		let exp_of = |r: &Digits| (r.point - 1).div_euclid(step) * step;
		let mut r = d.clone();
		let mut e = exp_of(&r);
		for _ in 0..2 {
			r = if fix {
				d.round_to(i64::from(n) + (d.point - e))
			} else {
				d.significant(n)
			};
			let e2 = exp_of(&r);
			if e2 == e {
				break;
			}
			e = e2;
		}
		r.to_decimal(fix.then_some(n), Some(e))
	}

	fn complex(&self, re: f64, im: f64) -> MathNode {
		if im == 0.0 {
			return self.float(re);
		}
		if self.s.complex == ComplexFormat::Polar {
			let r = re.hypot(im);
			let theta = im.atan2(re);
			let i = MathNode::Constant(Constant::I);
			return match self.s.angle {
				AngleMode::Radian => MathNode::binary(
					BinaryOp::Mul,
					MathNode::binary(
						BinaryOp::Pow,
						MathNode::Constant(Constant::E),
						order_product(MathNode::binary(BinaryOp::Mul, self.float(theta), i)),
					),
					self.float(r),
				),
				AngleMode::Degree => MathNode::binary(BinaryOp::Angle, self.float(r), self.float(theta.to_degrees())),
				AngleMode::Gradian => MathNode::binary(
					BinaryOp::Angle,
					self.float(r),
					self.float(theta * 200.0 / std::f64::consts::PI),
				),
			};
		}
		let i = MathNode::Constant(Constant::I);
		let times_i = |v: f64| {
			if v == 1.0 {
				i.clone()
			} else {
				MathNode::binary(BinaryOp::Mul, self.float(v), i.clone())
			}
		};
		if re == 0.0 {
			return if im == -1.0 { MathNode::negate(i) } else { times_i(im) };
		}
		if im < 0.0 {
			MathNode::binary(BinaryOp::Sub, self.float(re), times_i(-im))
		} else {
			MathNode::binary(BinaryOp::Add, self.float(re), times_i(im))
		}
	}

	/// A numeric 2- or 3-element vector in Cylindrical or Spherical vector format.
	fn vector(&self, rows: &[Vec<MathNode>]) -> Option<MathNode> {
		if self.s.vector == VectorFormat::Rectangular {
			return None;
		}
		let cells: Vec<&MathNode> = match rows {
			[row] => row.iter().collect(),
			_ if rows.iter().all(|r| r.len() == 1) => rows.iter().map(|r| &r[0]).collect(),
			_ => return None,
		};
		if !(2..=3).contains(&cells.len()) || !cells.iter().any(|c| has_float(c)) {
			return None;
		}
		let v: Vec<f64> = cells.iter().map(|c| numeric_real(c)).collect::<Option<_>>()?;
		let angle = |rad: f64| {
			MathNode::prefix(
				PrefixOp::Angle,
				self.float(match self.s.angle {
					AngleMode::Radian => rad,
					AngleMode::Degree => rad.to_degrees(),
					AngleMode::Gradian => rad * 200.0 / std::f64::consts::PI,
				}),
			)
		};
		let (x, y, z) = (v[0], v[1], v.get(2).copied());
		let rho_xy = x.hypot(y);
		let out = match (self.s.vector, z) {
			(_, None) => vec![self.float(rho_xy), angle(y.atan2(x))],
			(VectorFormat::Cylindrical, Some(z)) => vec![self.float(rho_xy), angle(y.atan2(x)), self.float(z)],
			(_, Some(z)) => vec![self.float(rho_xy.hypot(z)), angle(y.atan2(x)), angle(rho_xy.atan2(z))],
		};
		Some(if rows.len() == 1 {
			MathNode::Matrix(vec![out])
		} else {
			MathNode::Matrix(out.into_iter().map(|c| vec![c]).collect())
		})
	}
}

impl Digits {
	fn default_zero() -> Self {
		Digits {
			digits: vec![],
			point: 1,
		}
	}
}

fn as_integer(n: &MathNode) -> Option<BigInt> {
	match n {
		MathNode::Number(Number::Integer(v) | Number::Based { value: v, .. }) => Some(BigInt::from(v.clone())),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => as_integer(arg).map(|v| -v),
		_ => None,
	}
}

fn ratio(a: &BigInt, b: &BigInt) -> f64 {
	num_rational::BigRational::new(a.clone(), b.clone())
		.to_f64()
		.unwrap_or(f64::NAN)
}

fn has_float(n: &MathNode) -> bool {
	match n {
		MathNode::Number(Number::Float(_)) => true,
		MathNode::Prefix { arg, .. } => has_float(arg),
		MathNode::Binary { lhs, rhs, .. } => has_float(lhs) || has_float(rhs),
		_ => false,
	}
}

/// The value of a real number literal, possibly negated or an integer fraction.
fn numeric_real(n: &MathNode) -> Option<f64> {
	match n {
		MathNode::Number(Number::Float(d)) => Some(d.to_f64()),
		MathNode::Number(Number::Integer(v) | Number::Based { value: v, .. }) => v.to_f64(),
		MathNode::Prefix { op: PrefixOp::Neg, arg } => numeric_real(arg).map(|v| -v),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} => Some(numeric_real(lhs)? / numeric_real(rhs)?),
		_ => None,
	}
}

/// `a+b·𝒊`, `a−b·𝒊`, `b·𝒊`, `𝒊·b`, `𝒊` with at least one approximate part.
fn numeric_complex(n: &MathNode) -> Option<(f64, f64)> {
	fn imaginary(n: &MathNode) -> Option<f64> {
		match n {
			MathNode::Constant(Constant::I) => Some(1.0),
			MathNode::Prefix { op: PrefixOp::Neg, arg } => imaginary(arg).map(|v| -v),
			MathNode::Binary {
				op: BinaryOp::Mul,
				lhs,
				rhs,
			} => match (lhs.as_ref(), rhs.as_ref()) {
				(c, MathNode::Constant(Constant::I)) | (MathNode::Constant(Constant::I), c) => numeric_real(c),
				_ => None,
			},
			_ => None,
		}
	}
	if !has_float(n) {
		return None;
	}
	match n {
		MathNode::Binary {
			op: op @ (BinaryOp::Add | BinaryOp::Sub),
			lhs,
			rhs,
		} => {
			let re = numeric_real(lhs)?;
			let im = imaginary(rhs)?;
			Some((re, if *op == BinaryOp::Sub { -im } else { im }))
		}
		_ => imaginary(n).map(|im| (0.0, im)),
	}
}

/// `ℯ^(𝒊*π/4)`, the first factor of a polar form.
fn is_turn(n: &MathNode) -> bool {
	matches!(n, MathNode::Binary { op: BinaryOp::Pow, lhs, rhs }
		if matches!(lhs.as_ref(), MathNode::Constant(Constant::E))
			&& (polar_exponent(rhs) || matches!(rhs.as_ref(), MathNode::Binary { op: BinaryOp::Mul, rhs, .. } if **rhs == MathNode::Constant(Constant::I))))
}

/// `𝒊*π/4`, `2*𝒊*π/3`, `𝒊*(π/2-tan⁻¹(3/4))`.
fn polar_exponent(n: &MathNode) -> bool {
	match n {
		MathNode::Constant(Constant::I) => true,
		_ if has_float(n) => false,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => polar_exponent(arg),
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => polar_exponent(lhs) || **rhs == MathNode::Constant(Constant::I),
		MathNode::Binary {
			op: BinaryOp::Div, lhs, ..
		} => polar_exponent(lhs),
		_ => false,
	}
}

/// TI's factor order in a product: numbers first, `𝒊` last before the units, the rest as given.
fn order_product(n: MathNode) -> MathNode {
	fn is_unit(f: &MathNode) -> bool {
		match f {
			MathNode::Unit(_) => true,
			MathNode::Binary { lhs, .. } => is_unit(lhs),
			MathNode::Call { args, .. } => args.first().is_some_and(is_unit),
			_ => false,
		}
	}
	let mut factors = Vec::new();
	flatten_product(n, &mut factors);
	let rank = |f: &MathNode| match f {
		MathNode::Number(_) => 0,
		MathNode::Constant(Constant::I) => 2,
		f if is_unit(f) => 3,
		_ => 1,
	};
	// A prime factorization (factor(12) is 2^2*3) keeps its order.
	let prime_power = |f: &MathNode| match f {
		MathNode::Number(Number::Integer(_)) => true,
		MathNode::Binary {
			op: BinaryOp::Pow,
			lhs,
			rhs,
		} => matches!(
			(lhs.as_ref(), rhs.as_ref()),
			(
				MathNode::Number(Number::Integer(_)),
				MathNode::Number(Number::Integer(_))
			)
		),
		_ => false,
	};
	if factors.len() < 2 || factors.iter().all(prime_power) || factors.windows(2).all(|w| rank(&w[0]) <= rank(&w[1])) {
		return rebuild_product(factors);
	}
	factors.sort_by_key(rank);
	rebuild_product(factors)
}

fn flatten_product(n: MathNode, out: &mut Vec<MathNode>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Mul,
			lhs,
			rhs,
		} => {
			flatten_product(*lhs, out);
			flatten_product(*rhs, out);
		}
		other => out.push(other),
	}
}

fn rebuild_product(factors: Vec<MathNode>) -> MathNode {
	let mut it = factors.into_iter();
	let first = it.next().unwrap_or(MathNode::int(1));
	it.fold(first, |acc, f| MathNode::binary(BinaryOp::Mul, acc, f))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{parse, to_linear};

	fn show(x: f64, s: &DisplaySettings) -> String {
		to_linear(&format_float(x, s))
	}

	fn float_n(n: u8) -> DisplaySettings {
		DisplaySettings {
			digits: DisplayDigits::FloatN(n),
			..DisplaySettings::default()
		}
	}

	#[test]
	fn float6_matches_ti() {
		let s = DisplaySettings::default();
		// Values and displays from TI's results in the reference guide (Float6).
		assert_eq!(show(1.0 / 3.0, &s), "0.333333");
		assert_eq!(show(1.0, &s), "1.");
		assert_eq!(show(-3.0, &s), "\u{2212}3.");
		assert_eq!(show(77641.13, &s), "77641.1");
		assert_eq!(show(-3426.6996771353, &s), "\u{2212}3426.7");
		assert_eq!(show(11433600.0, &s), "1.14336\u{F000}7");
		assert_eq!(show(0.0646058, &s), "0.064606");
		assert_eq!(show(0.009240896, &s), "0.009241");
		assert_eq!(show(0.0001 / 3.0, &s), "0.000033");
		assert_eq!(show(0.007090225, &s), "0.00709");
		assert_eq!(show(2.812e-10, &s), "2.812\u{F000}\u{2212}10");
		assert_eq!(show(-1.04144e-12, &s), "\u{2212}1.04144\u{F000}\u{2212}12");
		assert_eq!(show(8e-15, &s), "8.\u{F000}\u{2212}15");
		assert_eq!(show(1.2e19, &s), "1.2\u{F000}19");
		assert_eq!(show(std::f64::consts::E, &s), "2.71828");
		assert_eq!(show(0.0, &s), "0.");
		assert_eq!(show(123456.7, &s), "123457.");
		assert_eq!(show(1234567.8, &s), "1.23457\u{F000}6");
		assert_eq!(show(0.9999999, &s), "1.");
		assert_eq!(show(999999.6, &s), "1.\u{F000}6");
	}

	#[test]
	fn float12_and_full_precision() {
		let s = float_n(12);
		// From a TI document in Float12.
		assert_eq!(show(850.0 / 694.0, &s), "1.22478386167");
		assert_eq!(show(57.7 * 1000.0 / (5.4 * 1000000.0) * 1000.0, &s), "10.6851851852");
		assert_eq!(show(-9.846296296296296, &s), "\u{2212}9.8462962963");
		assert_eq!(show(2600000.0, &s), "2600000.");
		assert_eq!(show(3f64.powi(42), &s), "1.09418989132\u{F000}20");
		let full = |x: f64| to_linear(&format_full(&MathNode::Number(Number::Float(dec(x))), &s));
		assert_eq!(full(1.0 / 3.0), "0.33333333333333");
		assert_eq!(full(3426.6996771353), "3426.6996771353");
		assert_eq!(full(1.1051709180756477), "1.1051709180756");
		// Small numbers of TI's statistics results.
		assert_eq!(full(0.0010116770082777), "0.0010116770082777");
		assert_eq!(full(0.007042535122336), "0.007042535122336");
		assert_eq!(full(1.0313282166025e-4), "1.0313282166025\u{F000}\u{2212}4");
		assert_eq!(full(4.342085225e-5), "4.342085225\u{F000}\u{2212}5");
		assert_eq!(full(1.23456789e-10), "1.23456789\u{F000}\u{2212}10");
		assert_eq!(full(1e-4), "1.\u{F000}\u{2212}4");
	}

	fn dec(x: f64) -> Decimal {
		let d = Digits::from_f64(x);
		d.to_decimal(None, None)
	}

	#[test]
	fn fix_and_exponent_formats() {
		let fix = |n| DisplaySettings {
			digits: DisplayDigits::Fix(n),
			..DisplaySettings::default()
		};
		assert_eq!(show(1.234567, &fix(3)), "1.235");
		assert_eq!(show(2.1, &fix(2)), "2.10");
		assert_eq!(show(-1.1144, &fix(2)), "\u{2212}1.11");
		assert_eq!(show(3.0, &fix(0)), "3.");
		assert_eq!(show(0.0, &fix(2)), "0.00");
		let sci = DisplaySettings {
			exponent: ExponentFormat::Scientific,
			..DisplaySettings::default()
		};
		assert_eq!(show(123.456, &sci), "1.23456\u{F000}2");
		assert_eq!(show(1.0, &sci), "1.\u{F000}0");
		assert_eq!(show(0.00123, &sci), "1.23\u{F000}\u{2212}3");
		let eng = DisplaySettings {
			exponent: ExponentFormat::Engineering,
			..DisplaySettings::default()
		};
		assert_eq!(show(123.456, &eng), "123.456\u{F000}0");
		assert_eq!(show(1234.5, &eng), "1.2345\u{F000}3");
		assert_eq!(show(0.00123, &eng), "1.23\u{F000}\u{2212}3");
		assert_eq!(show(0.000123, &eng), "123.\u{F000}\u{2212}6");
		assert_eq!(show(999999.9, &eng), "1.\u{F000}6");
		let sci_fix = DisplaySettings {
			exponent: ExponentFormat::Scientific,
			digits: DisplayDigits::Fix(2),
			..DisplaySettings::default()
		};
		assert_eq!(show(1.234567, &sci_fix), "1.23\u{F000}0");
	}

	#[test]
	fn bases() {
		let hex = DisplaySettings {
			base: Base::Hex,
			..DisplaySettings::default()
		};
		let bin = DisplaySettings {
			base: Base::Binary,
			..DisplaySettings::default()
		};
		let f = |t: &str, s: &DisplaySettings| to_linear(&format_result(&parse(t).expect("valid"), s));
		assert_eq!(f("27", &hex), "0h1B");
		assert_eq!(f("27", &bin), "0b11011");
		// not 0h7AC36 in Hex mode (reference guide).
		assert_eq!(f("-502839", &hex), "0hFFFFFFFFFFF853C9");
		assert_eq!(
			f("-38", &bin),
			"0b1111111111111111111111111111111111111111111111111111111111011010"
		);
		assert_eq!(f("0h1F", &DisplaySettings::default()), "31");
	}

	#[test]
	fn exact_and_approximate() {
		let approx = DisplaySettings {
			calculation: CalculationMode::Approximate,
			..DisplaySettings::default()
		};
		let f = |t: &str, s: &DisplaySettings| to_linear(&format_result(&parse(t).expect("valid"), s));
		assert_eq!(f("{0.25,2/5,1/2}", &DisplaySettings::default()), "{0.25,2/5,1/2}");
		assert_eq!(f("{0.25,2/5,-1/2}", &approx), "{0.25,0.4,\u{2212}0.5}");
		assert_eq!(f("5", &approx), "5.");
		assert_eq!(f("0.33333333333333", &DisplaySettings::default()), "0.333333");
		assert_eq!(
			f("[[1.4142135623731][−0.5]]", &DisplaySettings::default()),
			"[[1.41421][\u{2212}0.5]]"
		);
	}

	#[test]
	fn complex_formats() {
		let rect = DisplaySettings {
			complex: ComplexFormat::Rectangular,
			..DisplaySettings::default()
		};
		let c = |re, im, s: &DisplaySettings| to_linear(&format_complex(re, im, s));
		assert_eq!(c(0.149606, 4.8919, &rect), "0.149606+4.8919*\u{F02F}");
		assert_eq!(c(-2.0710678, -4.0710678, &rect), "\u{2212}2.07107-4.07107*\u{F02F}");
		assert_eq!(c(0.0, 1.0, &rect), "\u{F02F}");
		assert_eq!(c(0.0, -3.0, &rect), "\u{2212}3.*\u{F02F}");
		assert_eq!(c(2.5, 0.0, &rect), "2.5");
		let polar_deg = DisplaySettings {
			complex: ComplexFormat::Polar,
			angle: AngleMode::Degree,
			..DisplaySettings::default()
		};
		assert_eq!(c(2.0, 2.0 * 3f64.sqrt(), &polar_deg), "(4. ∠ 60.)");
		let polar_rad = DisplaySettings {
			complex: ComplexFormat::Polar,
			..DisplaySettings::default()
		};
		assert_eq!(c(0.0, 2.0, &polar_rad), "\u{F03F}^(1.5708*\u{F02F})*2.");
		// Trees: 𝒊 moves to the end of a product, numeric complex results are re-formatted.
		let f = |t: &str, s: &DisplaySettings| to_linear(&format_result(&parse(t).expect("valid"), s));
		assert_eq!(f("@i*y", &rect), "y*\u{F02F}");
		assert_eq!(f("x*2", &rect), "2*x");
		assert_eq!(f("2^2*3", &rect), "2^2*3");
		assert_eq!(f("0.1496063+4.8919*@i", &rect), "0.149606+4.8919*\u{F02F}");
	}

	#[test]
	fn vector_formats() {
		let cyl = DisplaySettings {
			vector: VectorFormat::Cylindrical,
			..DisplaySettings::default()
		};
		let sph = DisplaySettings {
			vector: VectorFormat::Spherical,
			..DisplaySettings::default()
		};
		let f = |t: &str, s: &DisplaySettings| to_linear(&format_result(&parse(t).expect("valid"), s));
		assert_eq!(f("[2.,2,3]", &cyl), "[[2.82843,∠0.785398,3.]]");
		// [1,2,3]▶Sphere, approximate (reference guide).
		assert_eq!(f("[1.,2,3]", &sph), "[[3.74166,∠1.10715,∠0.640522]]");
		// Exact vectors are the engine's job.
		assert_eq!(f("[1,2,3]", &sph), "[[1,2,3]]");
	}

	#[test]
	fn settings_round_trip() {
		let s = DisplaySettings::default();
		// getMode(0) in TI's defaults (reference guide example).
		assert_eq!(s.all_modes(), vec![1, 7, 2, 1, 3, 1, 4, 1, 5, 1, 6, 1, 7, 1, 8, 1]);
		let mut t = s;
		for mode in 1..=8u8 {
			for value in 1..=26u8 {
				if t.set_mode(mode, value) {
					assert_eq!(t.mode(mode), Some(value));
				}
			}
		}
		assert!(!t.set_mode(9, 1));
		assert!(!t.set_mode(2, 4));
		let doc = DisplaySettings::from_document([
			("ddig", "13"),
			("angf", "2"),
			("exapp", "3"),
			("cplxf", "2"),
			("casAndExactMode", "2"),
			("lang", "en"),
		]);
		assert_eq!(doc.digits, DisplayDigits::FloatN(12));
		assert_eq!(doc.angle, AngleMode::Degree);
		assert_eq!(doc.calculation, CalculationMode::Exact);
		assert_eq!(doc.complex, ComplexFormat::Rectangular);
		assert_eq!(doc.cas, CasMode::ExactArithmetic);
		assert_eq!(
			DisplaySettings::from_document([("cplxf", "4")]).complex,
			ComplexFormat::Real
		);
	}

	#[test]
	fn special_values() {
		let s = DisplaySettings::default();
		assert_eq!(show(f64::NAN, &s), "undef");
		assert_eq!(show(f64::INFINITY, &s), "∞");
		assert_eq!(show(f64::NEG_INFINITY, &s), "\u{2212}∞");
		assert_eq!(show(-0.0, &s), "0.");
		assert_eq!(show(f64::MAX, &s), "1.79769\u{F000}308");
		assert_eq!(show(f64::MIN_POSITIVE, &s), "2.22507\u{F000}\u{2212}308");
	}
}
