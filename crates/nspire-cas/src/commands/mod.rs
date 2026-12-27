//! TI's own commands: the ones Giac lacks or computes differently, implemented from the reference guide's
//! definitions.
//!
//! - [`distributions`]: `normPdf` … `geomCdf`, `invNorm`, `invt`, `invχ²`, `invF`, `invBinom`, `invBinomN`;
//! - [`finance`]: TVM functions, `amortTbl`, `bal`, `ΣInt`, `ΣPrn`, `npv`, `irr`, `mirr`, `eff`, `nom`, `dbd`;
//! - [`stats`]: `OneVar`, `TwoVar`, the regressions, tests, ANOVA, `corrMat` and the `stat.*` result variables;
//! - [`convert`]: `▶` conversions, bases, bitwise operations on 64-bit integers, temperature conversion;
//! - [`lists`]: void handling, `count`, `countIf`, `sumIf`, `frequency`, `shift`, `rotate`, sorting;
//! - [`plain`]: the statistics commands on plain values, without an engine.
//! - [`matrices`]: `sin(M)`, `ln(M)`, `b^M` and the like of a square matrix.
//!
//! Each submodule has plain numeric functions (for Graphs, Lists & Spreadsheet and Data & Statistics too) and the
//! glue here reads TI arguments and builds TI results. A command returns `None` when its arguments are not
//! concrete enough, which leaves the call to Giac where a translation exists.

pub mod convert;
pub mod distributions;
mod elements;
pub mod finance;
pub mod lists;
mod matrices;
pub mod plain;
pub(crate) mod root;
pub mod stats;
mod texts;
mod tolerance;

pub(crate) use elements::{answers_list, gives_list};

use crate::error::CasError;
use nspire_math::eval::{EvalError, Num, Value, decimal_value};
use nspire_math::format::DisplaySettings;
use nspire_math::{BinaryOp, Constant, DERIVATIVE, MathNode, PrefixOp};
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};

/// What an own command may ask of the engine.
pub(crate) trait Host {
	/// The document settings of this evaluation.
	fn settings(&self) -> &DisplaySettings;
	/// A concrete value (number, string, list, matrix) for an argument.
	fn concrete(&mut self, n: &MathNode) -> Result<Value, CasError>;
	/// Full evaluation of an expression (symbolic results allowed).
	fn evaluate(&mut self, n: &MathNode) -> Result<MathNode, CasError>;
	/// The codes of the entry's warnings until now.
	fn warnings(&self) -> Vec<u16> {
		Vec::new()
	}
	/// [`Host::evaluate`] for what a text of the document says, with a bound on the nesting: it can name itself.
	fn evaluate_text(&mut self, n: &MathNode) -> Result<MathNode, CasError>;
	/// A real function of `var` for quick sampling, which knows the defined names.
	fn compiled(&self, f: &MathNode, var: &str) -> Option<nspire_math::eval::CompiledFunction> {
		nspire_math::eval::compile(f, var, &nspire_math::eval::NoEnvironment, self.settings().angle).ok()
	}
	/// Store a variable (`stat.*` results, `SortA`, `Fill`, …).
	fn store(&mut self, name: &str, value: MathNode) -> Result<(), CasError>;
	/// Delete every variable whose name starts with `prefix` (the previous `stat.*` results).
	fn delete_prefixed(&mut self, prefix: &str) -> Result<(), CasError>;
	/// Store a single-expression function (`stat.RegEqn`).
	fn store_function(&mut self, name: &str, params: &[&str], body: MathNode) -> Result<(), CasError>;
	/// A stored variable's value.
	fn recall(&self, name: &str) -> Option<MathNode>;
	/// What a function of the document calculates.
	fn body(&self, name: &str) -> Option<MathNode>;
	/// Lock or unlock a variable or a group (`Lock`, `Unlock`), if it exists.
	fn set_locked(&mut self, name: &str, locked: bool);
	/// Whether a variable is locked.
	fn is_locked(&self, name: &str) -> bool;
	/// TI's type name of a variable for `getType` (`"NONE"` when undefined).
	fn type_of(&self, name: &str) -> &'static str;
	/// Copy a definition (`CopyVar`), functions included.
	fn copy(&mut self, from: &str, to: &str) -> Result<(), CasError>;
	/// Break or the time limit as an error: a loop that asks no engine looks here.
	fn go_on(&self) -> Result<(), CasError>;
	/// Every variable: name, `getType` name, library access (`LibPub `, `LibPriv ` or empty), locked.
	fn variables(&self) -> Vec<(String, &'static str, &'static str, bool)>;
}

/// The most elements a command builds from a number in the document (a frequency, a step count); past it TI's
/// `Low Memory`. shortcut: a fixed count stands in for TI's memory limit, raise it if a real use needs more.
pub(crate) const MAX_ITEMS: f64 = 1e6;

/// The longest list a command builds from a number: TI's software gives 10,000 elements, and `Resource exhaustion`
/// for 65,535.
pub(crate) const MAX_LIST: f64 = 1e4;

/// Whether a function name (lowercase) is one of our own commands.
pub(crate) fn is_own(lower: &str) -> bool {
	OWN.contains(&canonical(lower).as_str())
}

/// Lowercase names of the functions implemented here.
const OWN: &[&str] = &[
	"normpdf",
	"normcdf",
	"invnorm",
	"tpdf",
	"tcdf",
	"invt",
	"χ²pdf",
	"χ²cdf",
	"invχ²",
	"fpdf",
	"fcdf",
	"invf",
	"binompdf",
	"binomcdf",
	"invbinom",
	"invbinomn",
	"poisspdf",
	"poisscdf",
	"geompdf",
	"geomcdf",
	"tvmfv",
	"tvmi",
	"tvmn",
	"tvmpmt",
	"tvmpv",
	"amorttbl",
	"bal",
	"σint",
	"σprn",
	"npv",
	"irr",
	"mirr",
	"eff",
	"nom",
	"dbd",
	"dbd_mdy",
	"dbd_dmy",
	"tmpcnv",
	"δtmpcnv",
	"r▶pr",
	"r▶pθ",
	"p▶rx",
	"p▶ry",
	"shift",
	"rotate",
	"count",
	"countif",
	"sumif",
	"frequency",
	"freqtable▶list",
	"delvoid",
	"isvoid",
	"iffn",
	"expr",
	"string",
	"gettype",
	"getmode",
	"getlanginfo",
	"getlockinfo",
	"libshortcut",
	"format",
	"nderivative",
	"nfmax",
	"nfmin",
	"seqn",
	"seqgen",
	"getvarinfo",
	"sign",
	"cumulativesum",
	"approxrational",
	"exp\u{25B6}list",
	"euler",
	"rk23",
	"corrmat",
	"getplatform",
	"warncodes",
	"interpolate",
	"eigvc",
	"nint",
	"mean",
	"median",
	"varsamp",
	"varpop",
	"stdevsamp",
	"stdevpop",
	"sum",
	"product",
	"δlist",
	"list▶mat",
	"mat▶list",
	"unitv",
	"dotp",
	"rref",
	"ref",
	"det",
	"simult",
	"nsolve",
	"avgrc",
	"centraldiff",
	"nderiv",
	"left",
	"right",
	"mid",
	"instring",
	"ord",
	"char",
	"dim",
];

/// The own functions that keep an argument with a name in it, as TI writes them: `normPdf(x)`, `eff(a,12)`.
const WAITING: &[&str] = &[
	"normPdf",
	"normCdf",
	"invNorm",
	"tPdf",
	"tCdf",
	"invt",
	"χ²Pdf",
	"χ²Cdf",
	"invχ²",
	"FPdf",
	"FCdf",
	"invF",
	"binomPdf",
	"binomCdf",
	"invBinom",
	"invBinomN",
	"poissPdf",
	"poissCdf",
	"geomPdf",
	"geomCdf",
	"tvmFV",
	"tvmI",
	"tvmN",
	"tvmPmt",
	"tvmPV",
	"amortTbl",
	"bal",
	"ΣInt",
	"ΣPrn",
	"npv",
	"irr",
	"mirr",
	"eff",
	"nom",
	"dbd",
];

/// TI's spelling of a function (in lower case) that waits for its numbers. Giac gets it as one that it does not know.
pub(crate) fn waits(lower: &str) -> Option<&'static str> {
	let name = canonical(lower);
	WAITING
		.iter()
		.find(|w| is_own(&name) && canonical(&w.to_lowercase()) == name)
		.copied()
}

/// Whether `n` holds an own function that waited for the numbers it has now: Giac puts them in `seq(normPdf(x),x,0,3)`.
pub(crate) fn has_waited(n: &MathNode) -> bool {
	let mut found = false;
	crate::engine::visit(n, &mut |c| {
		if let MathNode::Call { name, .. } = c {
			found |= waits(&name.to_lowercase()).is_some() && crate::engine::free_names(c).is_empty();
		}
	});
	found
}

/// One spelling per name: `χ2` and `χ²`, `Σ` and `∑`, `Δ` folded to the forms in [`OWN`].
fn canonical(lower: &str) -> String {
	// U+F021 is TI's F in FPdf, FCdf, invF.
	lower
		.replace("χ2", "χ²")
		.replace(['∑', 'Σ'], "σ")
		.replace('Δ', "δ")
		.replace('\u{F021}', "f")
}

/// Evaluate `n` if it is a call of one of our own functions, a `▶` conversion or a bitwise operation on integers;
/// `None` leaves it to the fast path or Giac.
pub(crate) fn call(host: &mut dyn Host, n: &MathNode) -> Result<Option<MathNode>, CasError> {
	if let Some(r) = matrices::function(host, n)? {
		return Ok(Some(r));
	}
	match n {
		MathNode::Binary {
			op: BinaryOp::Convert,
			lhs,
			rhs,
		} => convert::convert(host, lhs, rhs),
		MathNode::Binary {
			op: op @ (BinaryOp::And | BinaryOp::Or | BinaryOp::Xor),
			lhs,
			rhs,
		} => convert::bitwise(host, *op, lhs, rhs),
		MathNode::Prefix { op: PrefixOp::Not, arg } => convert::bitwise_not(host, arg),
		// A vector written with ∠ components is evaluated in rectangular form.
		MathNode::Matrix(_) if convert::has_angle_element(n) => convert::rect(host, n).map(Some),
		MathNode::Call { name, args } => {
			if let Some(answer) = elements::each(host, name, args)? {
				return Ok(Some(answer));
			}
			let lower = canonical(&name.to_lowercase());
			// exact(x, tolerance) is approxRational.
			if lower == "exact" && args.len() == 2 {
				return function(host, "approxrational", args);
			}
			// The engine makes 1234567890 of exact(1234567890.1234).
			if lower == "exact"
				&& let [x] = args.as_slice()
				&& let whole = convert::with_fractions(x)
				&& whole != *x
			{
				return host.evaluate(&MathNode::call(name, vec![whole])).map(Some);
			}
			if !OWN.contains(&lower.as_str()) {
				return Ok(None);
			}
			if waits(&lower).is_some() {
				let value = |a: &MathNode| match a {
					a if *a == MathNode::Missing || is_infinite(a) => Ok(a.clone()),
					a => host.evaluate(a),
				};
				let args = args.iter().map(value).collect::<Result<Vec<_>, _>>()?;
				if args.iter().any(|a| !crate::engine::free_names(a).is_empty()) {
					return Ok(Some(MathNode::call(name, args)));
				}
				return function(host, &lower, &args);
			}
			function(host, &lower, args)
		}
		_ => Ok(None),
	}
}

/// A value as the text that `string` gives.
fn shown(v: &MathNode, s: &nspire_math::format::DisplaySettings) -> String {
	nspire_math::to_linear_with(
		&nspire_math::format::format_result(v, s),
		&nspire_math::PrintOptions {
			notation: nspire_math::Notation::Ti,
			explicit_fractions: false,
		},
	)
}

fn function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	match lower {
		"expr" => {
			let [a] = args else { return Err(arity(args, 1)) };
			let Some(Value::Str(text)) = known(host, a)? else {
				return Err(CasError::ti(130));
			};
			if text.trim().is_empty() {
				return Ok(Some(crate::engine::done()));
			}
			let parsed = nspire_math::parse(&text).map_err(|_| CasError::ti(910))?;
			Ok(Some(host.evaluate_text(&parsed)?))
		}
		"string" => {
			let [a] = args else { return Err(arity(args, 1)) };
			let v = crate::engine::public_names(host.evaluate(a)?, a)?;
			Ok(Some(MathNode::Str(shown(&v, host.settings()))))
		}
		"sign" => {
			// TI's sign(0) is ±1; everything else is Giac's.
			let [a] = args else { return Ok(None) };
			// √(2)-1 is exact, though its value here is a decimal. Worked out once: rand() gives a new number each time.
			let Ok(written) = host.evaluate(a) else { return Ok(None) };
			if let MathNode::List(items) = &written
				&& (crate::engine::contains_float(&written) || items.contains(&MathNode::int(0)))
				&& items.len() > 1
			{
				let each = items.iter().map(|i| {
					let sign = function(host, lower, std::slice::from_ref(i))?;
					Ok(sign.unwrap_or_else(|| MathNode::call("sign", vec![i.clone()])))
				});
				return Ok(Some(MathNode::List(each.collect::<Result<_, CasError>>()?)));
			}
			let Ok(v) = host.concrete(&written) else {
				return Ok(None);
			};
			let decimal = crate::engine::contains_float(&written);
			Ok(map_values(&v, &mut |x| match x {
				Value::Number(Num::Exact(r)) if r.is_zero() => {
					Some(MathNode::prefix(PrefixOp::PlusMinus, MathNode::int(1)))
				}
				Value::Number(n) => Some(if matches!(n, Num::Approx(0.0)) {
					MathNode::prefix(PrefixOp::PlusMinus, MathNode::int(1))
				} else if decimal {
					float(if n.is_negative() { -1.0 } else { 1.0 })
				} else if !n.is_negative() {
					MathNode::int(1)
				} else {
					MathNode::negate(MathNode::int(1))
				}),
				_ => None,
			}))
		}
		"gettype" => {
			let [a] = args else { return Err(arity(args, 1)) };
			match a {
				MathNode::Symbol(name) => Ok(Some(MathNode::Str(host.type_of(name).into()))),
				MathNode::Unit(name) => Ok(Some(MathNode::Str(host.type_of(&format!("_{name}")).into()))),
				_ => Err(CasError::ti(140)),
			}
		}
		"getmode" => {
			let [a] = args else { return Err(arity(args, 1)) };
			let s = *host.settings();
			let mode = int_arg(host, a).map_err(|_| CasError::ti(260))?;
			if mode == 0 {
				return Ok(Some(MathNode::List(
					s.all_modes().into_iter().map(|m| MathNode::int(u64::from(m))).collect(),
				)));
			}
			let m = u8::try_from(mode)
				.ok()
				.and_then(|m| s.mode(m))
				.ok_or_else(|| CasError::ti(260))?;
			Ok(Some(MathNode::int(u64::from(m))))
		}
		"libshortcut" => Err(CasError::ti(if args.len() < 2 { 930 } else { 1190 })),
		"getlanginfo" => Ok(Some(MathNode::Str("en".into()))),
		// The desktop software's answer ("hh" on a handheld).
		"getplatform" => Ok(Some(MathNode::Str("dt".into()))),
		"warncodes" => {
			let [e, MathNode::Symbol(var)] = args else {
				return Err(if args.len() == 2 {
					CasError::ti(140)
				} else {
					arity(args, 2)
				});
			};
			let v = host.evaluate(e)?;
			let codes = host.warnings().into_iter().map(|c| MathNode::int(c.into()));
			host.store(var, MathNode::List(codes.collect()))?;
			Ok(Some(v))
		}
		"interpolate" => {
			let [x, xs, ys, ds] = args else {
				return Err(arity(args, 4));
			};
			let (xs, ys, ds) = (num_list(host, xs)?, num_list(host, ys)?, num_list(host, ds)?);
			if xs.len() < 2 || ys.len() != xs.len() || ds.len() != xs.len() {
				return Err(CasError::ti(240));
			}
			// Cubic Hermite through (x, y) with slopes y' on the interval holding x (the end ones outside).
			let at = |v: f64| {
				let k = xs.windows(2).position(|w| v <= w[1]).unwrap_or(xs.len() - 2);
				let (h, t) = (xs[k + 1] - xs[k], (v - xs[k]) / (xs[k + 1] - xs[k]));
				let (t2, t3) = (t * t, t * t * t);
				(2.0 * t3 - 3.0 * t2 + 1.0) * ys[k]
					+ (t3 - 2.0 * t2 + t) * h * ds[k]
					+ (-2.0 * t3 + 3.0 * t2) * ys[k + 1]
					+ (t3 - t2) * h * ds[k + 1]
			};
			Ok(Some(match host.concrete(x)? {
				Value::List(_) => MathNode::List(num_list(host, x)?.into_iter().map(|v| float(at(v))).collect()),
				_ => float(at(num_arg(host, x)?)),
			}))
		}
		"eigvc" => {
			let [m] = args else { return Err(arity(args, 1)) };
			let Ok(Value::Matrix(rows)) = host.concrete(m) else {
				return Ok(None);
			};
			let cells: Option<Vec<f64>> = rows
				.iter()
				.flatten()
				.map(|v| match v {
					Value::Number(x) => Some(x.to_f64()),
					_ => None,
				})
				.collect();
			match cells
				.as_deref()
				.and_then(|c| if rows.len() == 2 { eigvc2(c) } else { None })
			{
				Some(v) => Ok(Some(MathNode::Matrix(
					v.iter().map(|r| r.iter().map(|x| float(*x)).collect()).collect(),
				))),
				// Other sizes, and complex eigenvalues, go to Giac; it refuses a matrix with too few eigenvectors.
				None => {
					let values = host.concrete(&MathNode::call("eigVl", vec![m.clone()]));
					let (Some(cells), Ok(Value::List(values))) = (cells, values) else {
						return Ok(None);
					};
					let values: Option<Vec<f64>> = values
						.iter()
						.map(|v| match v {
							Value::Number(x) => Some(x.to_f64()),
							_ => None,
						})
						.collect();
					let vectors = values.and_then(|v| repeated_eigenvectors(&cells, v));
					Ok(vectors.map(|columns| {
						let row = |i: usize| columns.iter().map(|c| float(c[i])).collect();
						MathNode::Matrix((0..rows.len()).map(row).collect())
					}))
				}
			}
		}
		"getlockinfo" => {
			let [MathNode::Symbol(name)] = args else {
				return Err(CasError::ti(140));
			};
			Ok(Some(MathNode::int(u64::from(host.is_locked(name)))))
		}
		"format" => {
			let (value, spec) = match args {
				[v] => (v, None),
				[v, spec] => (v, Some(spec)),
				_ => return Err(arity(args, 1)),
			};
			let value = match host.concrete(value) {
				Ok(Value::Number(x)) if x.to_f64().is_finite() => x.to_f64(),
				Ok(Value::Void) => return Ok(Some(MathNode::Void)),
				Err(CasError::Ti(e)) if ![210, 1060].contains(&e.code) => return Err(CasError::Ti(e)),
				_ => return Err(CasError::ti(70)),
			};
			let spec = match spec.map(|a| host.concrete(a)).transpose()? {
				Some(Value::Str(s)) => s,
				None => String::new(),
				_ => return Err(CasError::ti(130)),
			};
			let general = shown(&float(value), host.settings());
			let text = convert::format_number(value, &spec, &general).ok_or_else(|| CasError::ti(260))?;
			Ok(Some(MathNode::Str(text)))
		}
		"nderivative" => numeric_derivative(host, args),
		"approxrational" => {
			let (x, tol) = match args {
				[x] => (x, 5e-14),
				[x, t] => (x, num_arg(host, t)?),
				_ => return Err(arity(args, 1)),
			};
			let target = MathNode::call("approxFraction", vec![float(tol)]);
			convert::convert(host, x, &target)
		}
		"cumulativesum" => {
			let [x] = args else { return Err(arity(args, 1)) };
			let v = host.evaluate(x)?;
			let mut running = |items: &[MathNode]| -> Result<Vec<MathNode>, CasError> {
				let mut acc = MathNode::int(0);
				items
					.iter()
					.map(|i| match i {
						MathNode::Void => Ok(MathNode::Void),
						other => {
							acc = host.evaluate(&MathNode::binary(BinaryOp::Add, acc.clone(), other.clone()))?;
							Ok(acc.clone())
						}
					})
					.collect()
			};
			Ok(Some(match &v {
				MathNode::List(items) => MathNode::List(running(items)?),
				MathNode::Matrix(rows) => {
					let cols = rows.first().map_or(0, Vec::len);
					let columns: Vec<Vec<MathNode>> = (0..cols)
						.map(|j| running(&rows.iter().map(|r| r[j].clone()).collect::<Vec<_>>()))
						.collect::<Result<_, _>>()?;
					MathNode::Matrix(
						(0..rows.len())
							.map(|i| columns.iter().map(|c| c[i].clone()).collect())
							.collect(),
					)
				}
				_ => return Err(CasError::ti(90)),
			}))
		}
		"nfmax" | "nfmin" => numeric_extremum(host, args, lower == "nfmax"),
		"seqn" => lists::seqn(host, args),
		"seqgen" => lists::seq_gen(host, args),
		"exp\u{25B6}list" => {
			let [e, MathNode::Symbol(var)] = args else {
				return Err(CasError::ti(40));
			};
			let mut rhs = Vec::new();
			alternatives_of(&host.evaluate(e)?, var, &mut rhs);
			Ok(Some(MathNode::List(rhs)))
		}
		"euler" => euler(host, args).map(Some),
		"rk23" => rk23(host, args).map(Some),
		// Void elements do not count, also beside a name: sum({1,void,a}) is a+1.
		"mean" | "sum" | "product"
			if matches!(args, [MathNode::List(items)] if items.contains(&MathNode::Void)
				&& !crate::engine::free_names(&args[0]).is_empty()) =>
		{
			let MathNode::List(items) = &args[0] else {
				return Ok(None);
			};
			let items = items.iter().filter(|i| **i != MathNode::Void).cloned().collect();
			host.evaluate(&MathNode::call(lower, vec![MathNode::List(items)]))
				.map(Some)
		}
		"mean" | "median" | "varsamp" | "varpop" | "stdevsamp" | "stdevpop" => lists::summary(host, lower, args),
		"sum" | "product" => lists::partial(host, lower, args),
		"δlist" => lists::differences(host, args),
		"list▶mat" | "mat▶list" | "unitv" | "dotp" => lists::sizes(host, lower, args),
		"rref" | "ref" | "det" | "simult" => tolerance::function(host, lower, args),
		"nsolve" => root::nsolve(host, args),
		// avgRC(f,x=a,h) and centralDiff(f,x=a,h) (nDeriv is its other name) are the value at a.
		"avgrc" | "centraldiff" | "nderiv" => {
			let ([_, at] | [_, at, _]) = args else {
				return Err(arity(args, 2));
			};
			if args.get(2) == Some(&MathNode::int(0)) {
				return Ok(Some(MathNode::Constant(Constant::Undef)));
			}
			match at {
				MathNode::Symbol(_) => Ok(None),
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs: x,
					..
				} => {
					let mut free = args.to_vec();
					free[1] = x.as_ref().clone();
					let value = MathNode::binary(BinaryOp::With, MathNode::call(lower, free), at.clone());
					host.evaluate(&value).map(Some)
				}
				_ => Err(CasError::ti(140)),
			}
		}
		"corrmat" => stats::corr_mat(host, args).map(Some),
		"getvarinfo" => {
			match args.first() {
				None => {}
				// No library documents are read here.
				Some(MathNode::Str(_)) => return Err(CasError::ti(1190)),
				// Reference Guide: getVarInfo(tmp3) is `Argument must be a string`.
				Some(_) => return Err(CasError::ti(130)),
			}
			let mut vars = host.variables();
			// TI's statistics commands also leave their internal helper stat.stat, a function.
			if let Some(k) = vars
				.iter()
				.position(|(n, _, _, _)| n.eq_ignore_ascii_case("stat.results"))
			{
				let at = k + vars[k..].partition_point(|(n, _, _, _)| n.to_ascii_lowercase().as_str() < "stat.stat");
				vars.insert(at, ("stat.stat".into(), "FUNC", "", false));
			}
			if vars.is_empty() {
				return Ok(Some(MathNode::Str("NONE".into())));
			}
			Ok(Some(MathNode::Matrix(
				vars.into_iter()
					.map(|(name, t, access, locked)| {
						vec![
							MathNode::Symbol(name),
							MathNode::Str(t.into()),
							MathNode::Str(access.into()),
							MathNode::int(u64::from(locked)),
						]
					})
					.collect(),
			)))
		}
		// With a unit it never comes here.
		"tmpcnv" | "δtmpcnv" if args.len() == 2 => Err(CasError::ti(345)),
		"tmpcnv" | "δtmpcnv" => Err(arity(args, 2)),
		"r▶pr" | "r▶pθ" | "p▶rx" | "p▶ry" => convert::function(host, lower, args),
		"left" | "right" | "mid" | "instring" | "ord" | "char" | "dim" => texts::function(host, lower, args).map(Some),
		"shift" | "rotate" | "count" | "countif" | "sumif" | "frequency" | "freqtable▶list" | "delvoid" | "isvoid"
		| "iffn" => lists::function(host, lower, args),
		_ if lower.starts_with("tvm")
			|| matches!(
				lower,
				"amorttbl"
					| "bal"
					| "σint"
					| "σprn"
					| "npv"
					| "irr"
					| "mirr"
					| "eff"
					| "nom"
					| "dbd"
					| "dbd_mdy"
					| "dbd_dmy"
			) =>
		{
			finance_function(host, lower, args)
		}
		_ => distribution(host, lower, args),
	}
}

/// A command statement (`LinRegMx l1,l2`, `SortA l1`, …); `None` if unknown.
pub(crate) fn command(host: &mut dyn Host, name: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let lower = name.to_lowercase();
	match lower.as_str() {
		"sorta" | "sortd" => lists::sort(host, args, lower == "sorta").map(Some),
		// Without a hub TI's Get and GetStr end at once and store nothing.
		"get" | "getstr" => Ok(Some(done())),
		// No hub is attached: Send only builds its string (eval(…) parts filled in) into iostr.SendAns.
		"send" => {
			let mut text = String::new();
			for a in args {
				match host.evaluate(a)? {
					MathNode::Str(s) => text.push_str(&fill_evals(host, &s)?),
					other => text.push_str(&send_text(&other)),
				}
			}
			host.store("iostr.SendAns", MathNode::Str(text))?;
			Ok(Some(done()))
		}
		"fill" => {
			let [value, MathNode::Symbol(target)] = args else {
				return Err(CasError::ti(40));
			};
			let v = host.evaluate(value)?;
			let filled = match host.recall(target) {
				Some(MathNode::List(items)) => MathNode::List(vec![v; items.len()]),
				Some(MathNode::Matrix(rows)) => {
					MathNode::Matrix(rows.iter().map(|r| vec![v.clone(); r.len()]).collect())
				}
				_ => return Err(CasError::ti(40)),
			};
			host.store(target, filled)?;
			Ok(Some(done()))
		}
		"copyvar" => {
			let [MathNode::Symbol(from), MathNode::Symbol(to)] = args else {
				return Err(CasError::ti(140));
			};
			host.copy(from, to)?;
			Ok(Some(done()))
		}
		"lock" | "unlock" => {
			for a in args {
				let MathNode::Symbol(n) = a else {
					return Err(CasError::ti(140));
				};
				let key = nspire_math::name_key(n);
				if ["stat.", "tvm.", "iostr."].iter().any(|g| key.starts_with(g)) {
					return Err(CasError::ti(871));
				}
				// TI 6.3 answers Done to a name that is not defined, and locks nothing.
				host.set_locked(n, lower == "lock");
			}
			Ok(Some(done()))
		}
		"lu" | "qr" => {
			let (count, helper) = if lower == "lu" { (3, "lu__") } else { (2, "qr__") };
			let [m, targets @ ..] = args else {
				return Err(CasError::ti(930));
			};
			if targets.len() < count {
				return Err(CasError::ti(930));
			}
			let m = host.evaluate(m)?;
			if lower == "lu"
				&& let Ok(Value::Matrix(rows)) = host.concrete(&m)
				&& let Some((l, u, p)) = lu_decomposition(&rows)
			{
				for (t, v) in targets.iter().zip([l, u, p]) {
					let MathNode::Symbol(name) = t else {
						return Err(CasError::ti(140));
					};
					host.store(name, v)?;
				}
				return Ok(Some(done()));
			}
			for (k, t) in targets.iter().take(count).enumerate() {
				let MathNode::Symbol(name) = t else {
					return Err(CasError::ti(140));
				};
				let call = MathNode::call(
					&format!("{}{helper}", crate::giac::translate::INTERNAL),
					vec![m.clone(), MathNode::int(k as u64)],
				);
				let v = host.evaluate(&call)?;
				host.store(name, v)?;
			}
			Ok(Some(done()))
		}
		// `OneVar a,`
		_ if args.last() == Some(&MathNode::Missing) => Err(CasError::ti(930)),
		_ => stats::command(host, &lower, args),
	}
}

/// The right sides of the `var=…` equations in `a or b or …`.
fn alternatives_of(n: &MathNode, var: &str, out: &mut Vec<MathNode>) {
	match n {
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => {
			alternatives_of(lhs, var, out);
			alternatives_of(rhs, var, out);
		}
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Symbol(v) if v.eq_ignore_ascii_case(var)) => out.push(rhs.as_ref().clone()),
		_ => {}
	}
}

/// The arguments that `euler` and `rk23` share: `f, t, y, {t0,tmax}, y0, step`, also with lists (or `system`) of
/// equations and unknowns.
struct InitialValue {
	exprs: Vec<MathNode>,
	t: String,
	names: Vec<String>,
	t0: f64,
	tmax: f64,
	y: Vec<f64>,
	step: f64,
	/// Whole steps from t0 to tmax.
	steps: f64,
}

impl InitialValue {
	fn read(host: &mut dyn Host, args: &[MathNode]) -> Result<Self, CasError> {
		let [exprs, MathNode::Symbol(t), vars, range, inits, step, ..] = args else {
			return Err(CasError::ti(if args.len() < 6 { 930 } else { 40 }));
		};
		let items = |n: &MathNode| match n {
			MathNode::List(items) => items.clone(),
			MathNode::Call { name, args } if name.eq_ignore_ascii_case("system") => args.clone(),
			other => vec![other.clone()],
		};
		let exprs = items(exprs);
		let names: Vec<String> = items(vars)
			.iter()
			.map(|v| match v {
				MathNode::Symbol(n) => Ok(n.clone()),
				_ => Err(CasError::ti(40)),
			})
			.collect::<Result<_, _>>()?;
		let (t0, tmax) = match num_list(host, range)?.as_slice() {
			[a, b] => (*a, *b),
			_ => return Err(CasError::ti(40)),
		};
		let y = num_list(host, inits)?;
		let step = num_arg(host, step)?;
		if exprs.len() != names.len() || y.len() != names.len() {
			return Err(CasError::ti(40));
		}
		if step * (tmax - t0) < 0.0 {
			return Err(CasError::ti(260));
		}
		let steps = if step == 0.0 {
			0.0
		} else {
			((tmax - t0) / step + 1e-9).floor()
		};
		if steps + 1.0 > MAX_LIST {
			return Err(CasError::ti(672));
		}
		Ok(Self {
			exprs,
			t: t.clone(),
			names,
			t0,
			tmax,
			y,
			step,
			steps,
		})
	}

	/// The slopes at a point; one without a number there is NaN, which the answer shows as `undef`.
	fn slope(&self, host: &mut dyn Host, t: f64, y: &[f64]) -> Result<Vec<f64>, CasError> {
		self.exprs
			.iter()
			.map(|e| {
				let mut e = crate::engine::substitute(e, &self.t, &float(t));
				for (n, v) in self.names.iter().zip(y) {
					e = crate::engine::substitute(&e, n, &float(*v));
				}
				match num_arg(host, &e) {
					Err(CasError::Ti(e)) if e.code != 180 => Ok(f64::NAN),
					r => r,
				}
			})
			.collect()
	}

	/// The time of point `k` of the answer.
	fn time(&self, k: usize) -> f64 {
		self.t0 + k as f64 * self.step
	}
}

/// The matrix of an answer: the first row is t, the others are the unknowns.
fn solution_table(points: &[(f64, Vec<f64>)]) -> MathNode {
	let mut rows = vec![points.iter().map(|(t, _)| float(*t)).collect::<Vec<_>>()];
	rows.extend((0..points[0].1.len()).map(|i| points.iter().map(|(_, y)| float(y[i])).collect()));
	MathNode::Matrix(rows)
}

/// `euler(f, t, y, {t0,tmax}, y0, step[, substeps])`.
fn euler(host: &mut dyn Host, args: &[MathNode]) -> Result<MathNode, CasError> {
	let ode = InitialValue::read(host, args)?;
	let sub = opt_num(host, args.get(6), 1.0)?;
	if sub < 1.0 || sub.fract() != 0.0 || ode.step == 0.0 {
		return Err(CasError::ti(260));
	}
	if ode.steps * sub > MAX_ITEMS {
		return Err(CasError::ti(670));
	}
	let mut points = vec![(ode.t0, ode.y.clone())];
	let dh = ode.step / sub;
	let mut y = ode.y.clone();
	for k in 0..ode.steps as usize {
		let mut tk = ode.time(k);
		for _ in 0..sub as usize {
			let d = ode.slope(host, tk, &y)?;
			y.iter_mut().zip(&d).for_each(|(v, dv)| *v += dh * dv);
			tk += dh;
		}
		points.push((ode.time(k + 1), y.clone()));
	}
	Ok(solution_table(&points))
}

/// `rk23(f, t, y, {t0,tmax}, y0, step[, diftol])`: the Bogacki-Shampine 3(2) pair with cubic Hermite output. TI's
/// step rule was fitted to its answers, which it gives to 13 digits: the first step is a hundredth of the range and
/// the largest a fifth; the error, over max(1,|y|), stays under diftol (0.001 at most); the next step is
/// 0.8*(diftol/error)^(1/3) times the last, from a half to twice it (no lower limit after a step whose error is too
/// large). With step 0 the answer has the points of the steps themselves. Past a pole it is `undef`.
fn rk23(host: &mut dyn Host, args: &[MathNode]) -> Result<MathNode, CasError> {
	let ode = InitialValue::read(host, args)?;
	let tol = opt_num(host, args.get(6), 1e-3)?.min(1e-3);
	if tol <= 0.0 {
		return Err(CasError::ti(40));
	}
	let (count, range) = (ode.steps as usize, ode.tmax - ode.t0);
	// h and the time left are counted from t0 towards tmax, so that both are positive.
	let way = range.signum();
	let mut points = vec![(ode.t0, ode.y.clone())];
	let (mut t, mut y, mut h) = (ode.t0, ode.y.clone(), range.abs() / 100.0);
	let mut k1 = ode.slope(host, t, &y)?;
	let along = |y: &[f64], h: f64, k: &[f64]| -> Vec<f64> { y.iter().zip(k).map(|(v, k)| v + h * k).collect() };
	let mut tries = 0.0;
	while points.len() <= count || (ode.step == 0.0 && (ode.tmax - t) * way > 1e-13 * range.abs()) {
		tries += 1.0;
		let size = h.min(range.abs() / 5.0).min((ode.tmax - t) * way);
		h = size * way;
		let k2 = ode.slope(host, t + h / 2.0, &along(&y, h / 2.0, &k1))?;
		let k3 = ode.slope(host, t + 0.75 * h, &along(&y, 0.75 * h, &k2))?;
		let mean: Vec<f64> = (0..y.len())
			.map(|i| (2.0 * k1[i] + 3.0 * k2[i] + 4.0 * k3[i]) / 9.0)
			.collect();
		let next = along(&y, h, &mean);
		let k4 = ode.slope(host, t + h, &next)?;
		let error = (0..y.len())
			.map(|i| {
				let e = h * (k2[i] / 12.0 + k3[i] / 9.0 - k1[i] * 5.0 / 72.0 - k4[i] / 8.0);
				e.abs() / y[i].abs().max(1.0)
			})
			.fold(0.0, f64::max);
		// A solution without bound makes the steps vanish.
		if tries > MAX_ITEMS || size < 1e-13 * range.abs() || error.is_nan() || next.iter().any(|v| !v.is_finite()) {
			points.extend((points.len()..=count).map(|k| (ode.time(k), vec![f64::NAN; y.len()])));
			break;
		}
		let factor = 0.8 * (tol / error).cbrt();
		if error > tol {
			h = size * factor;
			continue;
		}
		while points.len() <= count {
			let at = ode.time(points.len());
			let s = (at - t) / h;
			if s > 1.0 + 1e-9 {
				break;
			}
			let between = (0..y.len())
				.map(|i| {
					let ends = y[i] + (3.0 - 2.0 * s) * s * s * (next[i] - y[i]);
					ends + h * s * (s - 1.0) * ((s - 1.0) * k1[i] + s * k4[i])
				})
				.collect();
			points.push((at, between));
		}
		(t, y, k1) = (t + h, next, k4);
		if ode.step == 0.0 {
			points.push((t, y.clone()));
		}
		h = size * factor.clamp(0.5, 2.0);
	}
	Ok(solution_table(&points))
}

/// A Send string with each `eval(expr)` replaced by the value of `expr`.
fn fill_evals(host: &mut dyn Host, s: &str) -> Result<String, CasError> {
	let mut out = String::new();
	let mut rest = s;
	while let Some(k) = rest.find("eval(") {
		out.push_str(&rest[..k]);
		let inner = &rest[k + 5..];
		let mut depth = 1;
		let end = inner
			.char_indices()
			.find(|&(_, c)| {
				depth += match c {
					'(' => 1,
					')' => -1,
					_ => 0,
				};
				depth == 0
			})
			.map(|(i, _)| i)
			.ok_or_else(|| CasError::ti(40))?;
		let expr = nspire_math::parse(&inner[..end]).map_err(|_| CasError::ti(40))?;
		match host.evaluate(&expr)? {
			MathNode::Str(_) => return Err(CasError::ti(210)),
			v => out.push_str(&send_text(&v)),
		}
		rest = &inner[end + 1..];
	}
	out.push_str(rest);
	Ok(out)
}

/// A value as Send writes it: whole numbers without a decimal point.
fn send_text(v: &MathNode) -> String {
	if let MathNode::Number(nspire_math::Number::Float(d)) = v
		&& d.to_f64().fract() == 0.0
		&& d.to_f64().abs() < 1e15
	{
		return format!("{}", d.to_f64() as i64);
	}
	nspire_math::to_linear(v)
}

pub(crate) fn done() -> MathNode {
	MathNode::Symbol("Done".into())
}

/// Unit eigenvectors (columns) of a real 2×2 matrix with real eigenvalues, as TI gives them: LAPACK's dlanv2
/// Schur rotation fixes their order and signs. `None` for complex eigenvalues.
fn eigvc2(m: &[f64]) -> Option<[[f64; 2]; 2]> {
	let [mut a, mut b, c, mut d] = <[f64; 4]>::try_from(m).ok()?;
	let (cs, sn);
	if c == 0.0 {
		(cs, sn) = (1.0, 0.0);
	} else if b == 0.0 {
		(cs, sn) = (0.0, 1.0);
		std::mem::swap(&mut a, &mut d);
		b = -c;
	} else {
		let p = 0.5 * (a - d);
		let bcmax = b.abs().max(c.abs());
		let bcmis = b.abs().min(c.abs()) * b.signum() * c.signum();
		let scale = p.abs().max(bcmax);
		let z = p / scale * p + bcmax / scale * bcmis;
		if z < 4.0 * f64::EPSILON {
			return None;
		}
		let z = p + (scale.sqrt() * z.sqrt()).copysign(p);
		a = d + z;
		d -= bcmax / z * bcmis;
		let tau = c.hypot(z);
		(cs, sn) = (z / tau, c / tau);
		b -= c;
	}
	// Second vector: back-substitution in the triangular form, rotated back and scaled to length 1.
	// With one eigenvalue only, LAPACK divides by its smallest number: the first vector comes again.
	let least = (f64::EPSILON * d.abs()).max(1e-291);
	let gap = if (a - d).abs() < least { least } else { a - d };
	let x = if b == 0.0 { 0.0 } else { -b / gap };
	let (v0, v1) = (cs * x - sn, sn * x + cs);
	let n = v0.hypot(v1);
	Some([[cs, v0 / n], [sn, v1 / n]])
}

/// The value of an argument; `None` for one with a name without a value in it.
pub(crate) fn known(host: &mut dyn Host, n: &MathNode) -> Result<Option<Value>, CasError> {
	match host.concrete(n) {
		Err(e) if e.code() == 1060 => Ok(None),
		r => r.map(Some),
	}
}

/// Unit eigenvectors of a square matrix with these real eigenvalues, when one of them comes twice: a basis of each
/// null space, its last vector again where it is too small, as TI has it. `None` when all differ.
fn repeated_eigenvectors(m: &[f64], mut values: Vec<f64>) -> Option<Vec<Vec<f64>>> {
	let n = values.len();
	let size = m.iter().fold(0.0, |a: f64, x| a.max(x.abs()));
	values.sort_by(f64::total_cmp);
	// The two halves of a double eigenvalue lie about √ε apart.
	let same = |a: f64, b: f64| (a - b).abs() <= 1e-5 * size;
	if n * n != m.len() || !values.windows(2).any(|w| same(w[0], w[1])) {
		return None;
	}
	let mut out = Vec::new();
	for group in values.chunk_by(|a, b| same(*a, *b)) {
		let value = group.iter().sum::<f64>() / group.len() as f64;
		let shifted = (0..n * n).map(|k| m[k] - if k % (n + 1) == 0 { value } else { 0.0 });
		let basis = null_space(shifted.collect(), n, 1e-7 * size);
		let last = basis.last()?.clone();
		out.extend(basis.into_iter().chain(std::iter::repeat(last)).take(group.len()));
	}
	Some(out)
}

/// A basis of unit vectors x with m·x=0, by elimination; what is below `tiny` counts as 0.
fn null_space(mut m: Vec<f64>, n: usize, tiny: f64) -> Vec<Vec<f64>> {
	let mut pivots = Vec::new();
	for column in 0..n {
		let row = pivots.len();
		let Some(best) = (row..n).max_by(|a, b| m[a * n + column].abs().total_cmp(&m[b * n + column].abs())) else {
			break;
		};
		if m[best * n + column].abs() <= tiny {
			continue;
		}
		for k in 0..n {
			m.swap(row * n + k, best * n + k);
		}
		let pivot = m[row * n + column];
		for k in 0..n {
			m[row * n + k] /= pivot;
		}
		for other in (0..n).filter(|r| *r != row) {
			let f = m[other * n + column];
			for k in 0..n {
				m[other * n + k] -= f * m[row * n + k];
			}
		}
		pivots.push(column);
	}
	let free = (0..n).filter(|c| !pivots.contains(c));
	free.map(|c| {
		let mut v = vec![0.0; n];
		v[c] = 1.0;
		for (row, p) in pivots.iter().enumerate() {
			v[*p] = -m[row * n + c];
		}
		let length = v.iter().fold(0.0, |a: f64, x| a.hypot(*x));
		v.iter().map(|x| if *x == 0.0 { 0.0 } else { x / length }).collect()
	})
	.collect()
}

pub(crate) fn arity(args: &[MathNode], want: usize) -> CasError {
	CasError::ti(if args.len() < want { 930 } else { 940 })
}

/// An approximate number as a result node (14 significant digits).
pub(crate) fn float(x: f64) -> MathNode {
	if x.is_nan() {
		return MathNode::Constant(Constant::Undef);
	}
	if x.is_infinite() {
		let inf = MathNode::Constant(Constant::Infinity);
		return if x < 0.0 { MathNode::negate(inf) } else { inf };
	}
	Value::Number(Num::Approx(x)).to_node()
}

/// An exact integer as a result node.
pub(crate) fn integer(v: i64) -> MathNode {
	let n = MathNode::int(v.unsigned_abs());
	if v < 0 { MathNode::negate(n) } else { n }
}

/// A real number argument.
pub(crate) fn num_arg(host: &mut dyn Host, n: &MathNode) -> Result<f64, CasError> {
	// ±∞ bounds (normCdf(−∞,1.96)).
	match n {
		MathNode::Constant(Constant::Infinity) => return Ok(f64::INFINITY),
		MathNode::Prefix { op: PrefixOp::Neg, arg } if **arg == MathNode::Constant(Constant::Infinity) => {
			return Ok(f64::NEG_INFINITY);
		}
		_ => {}
	}
	match host.concrete(n)? {
		Value::Number(x) => Ok(x.to_f64()),
		Value::Void => Ok(f64::NAN),
		_ => Err(CasError::ti(210)),
	}
}

/// An optional real argument (omitted or `Missing` gives `default`).
pub(crate) fn opt_num(host: &mut dyn Host, n: Option<&MathNode>, default: f64) -> Result<f64, CasError> {
	match n {
		None | Some(MathNode::Missing) => Ok(default),
		Some(n) => num_arg(host, n),
	}
}

/// An integer argument.
pub(crate) fn int_arg(host: &mut dyn Host, n: &MathNode) -> Result<i64, CasError> {
	match host.concrete(n)? {
		Value::Number(Num::Exact(r)) if r.is_integer() => r.to_integer().to_i64().ok_or_else(|| CasError::ti(830)),
		Value::Number(Num::Approx(x)) if x.fract() == 0.0 && x.abs() < 9e15 => Ok(x as i64),
		Value::Number(_) => Err(CasError::ti(40)),
		_ => Err(CasError::ti(210)),
	}
}

/// `x` as an `f64`, which commands count with.
fn in_range(x: &Num) -> Result<f64, CasError> {
	match (x, x.to_f64()) {
		(Num::Far(_), v) if v.is_infinite() => Err(CasError::ti(830)),
		(_, v) => Ok(v),
	}
}

/// The numbers of a list argument (a single number counts as a one-element list).
pub(crate) fn num_list(host: &mut dyn Host, n: &MathNode) -> Result<Vec<f64>, CasError> {
	values_to_f64(&host.concrete(n)?)
}

pub(crate) fn values_to_f64(v: &Value) -> Result<Vec<f64>, CasError> {
	match v {
		Value::List(items) => items
			.iter()
			.map(|i| match i {
				Value::Number(x) => in_range(x),
				Value::Void => Ok(f64::NAN),
				_ => Err(CasError::ti(210)),
			})
			.collect(),
		Value::Number(x) => Ok(vec![in_range(x)?]),
		_ => Err(CasError::ti(90)),
	}
}

/// Apply `f` to every element of a list or matrix value (or to the value itself); `None` if `f` declines one.
pub(crate) fn map_values(v: &Value, f: &mut dyn FnMut(&Value) -> Option<MathNode>) -> Option<MathNode> {
	match v {
		Value::List(items) => Some(MathNode::List(
			items.iter().map(|i| map_values(i, f)).collect::<Option<_>>()?,
		)),
		Value::Matrix(rows) => Some(MathNode::Matrix(
			rows.iter()
				.map(|r| r.iter().map(|c| map_values(c, f)).collect::<Option<Vec<_>>>())
				.collect::<Option<_>>()?,
		)),
		Value::Void => Some(MathNode::Void),
		other => f(other),
	}
}

/// TI's `getType` name of a value.
pub fn type_name(n: &MathNode) -> &'static str {
	match n {
		MathNode::List(_) => "LIST",
		MathNode::Matrix(_) => "MAT",
		MathNode::Str(_) => "STR",
		MathNode::Number(_) => "NUM",
		MathNode::Prefix { op: PrefixOp::Neg, arg } => type_name(arg),
		MathNode::Binary {
			op: BinaryOp::Div,
			lhs,
			rhs,
		} if matches!(rhs.as_ref(), MathNode::Number(_)) => match type_name(lhs) {
			"NUM" => "NUM",
			_ => "EXPR",
		},
		_ => "EXPR",
	}
}

/// TI's `getType` name of a definition (`"NONE"` for none).
pub fn type_of_definition(def: Option<&crate::Definition>) -> &'static str {
	match def {
		None => "NONE",
		Some(crate::Definition::Value(v)) => type_name(v),
		Some(crate::Definition::Function { .. }) => "FUNC",
		Some(crate::Definition::Program { kind, .. }) => match kind {
			nspire_math::BlockKind::Func => "FUNC",
			nspire_math::BlockKind::Prgm => "PRGM",
		},
	}
}

/// Broadcast a numeric function over list arguments: lists in any position must have equal lengths.
fn broadcast(
	host: &mut dyn Host,
	args: &[MathNode],
	f: &dyn Fn(&[f64]) -> Result<MathNode, CasError>,
) -> Result<MathNode, CasError> {
	let values: Vec<Value> = args
		.iter()
		.map(|a| match a {
			MathNode::Missing => Ok(Value::Undef),
			MathNode::Constant(Constant::Infinity) | MathNode::Prefix { op: PrefixOp::Neg, .. } if is_infinite(a) => {
				num_arg(host, a).map(|x| Value::Number(Num::Approx(x)))
			}
			other => host.concrete(other),
		})
		.collect::<Result<_, _>>()?;
	let mut lens = values.iter().filter_map(|v| match v {
		Value::List(items) => Some(items.len()),
		_ => None,
	});
	let len = lens.next();
	if lens.any(|n| Some(n) != len) {
		return Err(CasError::ti(240));
	}
	let at = |k: usize| -> Result<MathNode, CasError> {
		let mut xs = Vec::with_capacity(values.len());
		for v in &values {
			xs.push(match v {
				Value::List(items) => &items[k],
				other => other,
			});
		}
		if xs.iter().any(|v| matches!(v, Value::Void)) {
			return Ok(MathNode::Void);
		}
		let number = |v: &Value| match v {
			Value::Number(x) => Ok(x.to_f64()),
			Value::Undef => Ok(f64::NAN),
			_ => Err(CasError::ti(210)),
		};
		f(&xs.into_iter().map(number).collect::<Result<Vec<_>, _>>()?)
	};
	match len {
		None => at(0),
		Some(n) => Ok(MathNode::List((0..n).map(at).collect::<Result<_, _>>()?)),
	}
}

fn is_infinite(n: &MathNode) -> bool {
	match n {
		MathNode::Constant(Constant::Infinity) => true,
		MathNode::Prefix { op: PrefixOp::Neg, arg } => **arg == MathNode::Constant(Constant::Infinity),
		_ => false,
	}
}

fn check_probability(p: f64) -> Result<f64, CasError> {
	if (0.0..=1.0).contains(&p) {
		Ok(p)
	} else {
		Err(CasError::ti(260))
	}
}

fn count_arg(x: f64) -> Result<u64, CasError> {
	if x >= 0.0 && x.fract() == 0.0 && x <= 1e12 {
		Ok(x as u64)
	} else {
		Err(CasError::ti(260))
	}
}

/// The count of the list elements or table rows to build.
fn length_arg(x: f64) -> Result<u64, CasError> {
	if x > MAX_LIST {
		return Err(CasError::ti(672));
	}
	count_arg(x)
}

fn distribution(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	use distributions as d;
	let n = args.len();
	let need = |lo: usize, hi: usize| -> Result<(), CasError> {
		if n < lo {
			Err(CasError::ti(930))
		} else if n > hi {
			Err(CasError::ti(940))
		} else {
			Ok(())
		}
	};
	let positive = |x: f64| if x > 0.0 { Ok(x) } else { Err(CasError::ti(260)) };
	let whole = |x: f64| {
		if x.fract() == 0.0 {
			positive(x)
		} else {
			Err(CasError::ti(260))
		}
	};
	// The degrees of freedom of t, χ² and F, and the number of trials or the mean.
	let freedom_t = |df: f64| d::check_freedom(df + 1.0).and_then(|()| positive(df));
	let freedom = |df: f64| d::check_freedom(df).and_then(|()| whole(df));
	let freedoms = |d1: f64, d2: f64| {
		d::check_freedom(d1 + d2)?;
		Ok::<_, CasError>((whole(d1)?, whole(d2)?))
	};
	let limited = |x: f64| if x < 1e6 { Ok(x) } else { Err(CasError::ti(260)) };
	let finite = |x: f64| {
		if x.is_infinite() {
			Err(CasError::ti(260))
		} else {
			Ok(float(x))
		}
	};
	let ordered = |lo: f64, hi: f64| if lo > hi { Err(CasError::ti(260)) } else { Ok(()) };
	// The value at x, 0 outside the distribution; x is a whole number.
	let at = |x: f64| {
		if x.fract() == 0.0 {
			Ok(())
		} else {
			Err(CasError::ti(260))
		}
	};
	if matches!(lower, "normcdf" | "tcdf" | "χ²cdf" | "fcdf") && n >= 2 {
		// TI takes two numbers or two lists as the bounds.
		let list = |a: &MathNode| matches!(a, MathNode::List(_));
		if list(&args[0]) != list(&args[1]) {
			return Err(CasError::ti(50));
		}
	}
	let out = match lower {
		"normpdf" => {
			need(1, 3)?;
			broadcast(host, args, &|v| {
				let (mu, s) = (*v.get(1).unwrap_or(&0.0), *v.get(2).unwrap_or(&1.0));
				Ok(float(d::norm_pdf(v[0], mu, positive(s)?)))
			})?
		}
		"normcdf" => {
			need(2, 4)?;
			broadcast(host, args, &|v| {
				let (mu, s) = (*v.get(2).unwrap_or(&0.0), *v.get(3).unwrap_or(&1.0));
				ordered(v[0], v[1])?;
				Ok(float(d::norm_cdf(v[0], v[1], mu, positive(s)?)))
			})?
		}
		"invnorm" => {
			need(1, 3)?;
			broadcast(host, args, &|v| {
				let (mu, s) = (*v.get(1).unwrap_or(&0.0), *v.get(2).unwrap_or(&1.0));
				Ok(float(d::inv_norm(check_probability(v[0])?, mu, positive(s)?)))
			})?
		}
		"tpdf" => {
			need(2, 2)?;
			broadcast(host, args, &|v| Ok(float(d::t_pdf(v[0], freedom_t(v[1])?))))?
		}
		"tcdf" => {
			need(3, 3)?;
			broadcast(host, args, &|v| {
				ordered(v[0], v[1])?;
				Ok(float(d::t_cdf(v[0], v[1], freedom_t(v[2])?)))
			})?
		}
		"invt" => {
			need(2, 2)?;
			broadcast(host, args, &|v| {
				Ok(float(d::inv_t(check_probability(v[0])?, freedom_t(v[1])?)))
			})?
		}
		"χ²pdf" => {
			need(2, 2)?;
			broadcast(host, args, &|v| finite(d::chi2_pdf(v[0], freedom(v[1])?)))?
		}
		"χ²cdf" => {
			need(3, 3)?;
			broadcast(host, args, &|v| {
				ordered(v[0], v[1])?;
				Ok(float(d::chi2_cdf(v[0], v[1], freedom(v[2])?)))
			})?
		}
		"invχ²" => {
			need(2, 2)?;
			broadcast(host, args, &|v| {
				Ok(float(d::inv_chi2(check_probability(v[0])?, freedom(v[1])?)))
			})?
		}
		"fpdf" => {
			need(3, 3)?;
			broadcast(host, args, &|v| {
				let (d1, d2) = freedoms(v[1], v[2])?;
				finite(d::f_pdf(v[0], d1, d2))
			})?
		}
		"fcdf" => {
			need(4, 4)?;
			broadcast(host, args, &|v| {
				ordered(v[0], v[1])?;
				let (d1, d2) = freedoms(v[2], v[3])?;
				Ok(float(d::f_cdf(v[0], v[1], d1, d2)))
			})?
		}
		"invf" => {
			need(3, 3)?;
			broadcast(host, args, &|v| {
				let (d1, d2) = freedoms(v[1], v[2])?;
				Ok(float(d::inv_f(check_probability(v[0])?, d1, d2)))
			})?
		}
		"binompdf" => {
			need(2, 3)?;
			if n == 2 {
				let trials = length_arg(num_arg(host, &args[0])?)?;
				let p = check_probability(num_arg(host, &args[1])?)?;
				MathNode::List((0..=trials).map(|k| float(d::binom_pdf(trials, p, k))).collect())
			} else {
				broadcast(host, args, &|v| {
					let x = v[2];
					let trials = count_arg(limited(v[0])?)?;
					let p = check_probability(v[1])?;
					at(x)?;
					Ok(float(if x >= 0.0 {
						d::binom_pdf(trials, p, x as u64)
					} else {
						0.0
					}))
				})?
			}
		}
		"binomcdf" => {
			need(2, 4)?;
			if n == 2 {
				let trials = length_arg(num_arg(host, &args[0])?)?;
				let p = check_probability(num_arg(host, &args[1])?)?;
				let mut sum = 0.0;
				let mut upto = |k| {
					sum += d::binom_pdf(trials, p, k);
					float(sum.min(1.0))
				};
				MathNode::List((0..=trials).map(&mut upto).collect())
			} else {
				broadcast(host, args, &|v| {
					let trials = count_arg(limited(v[0])?)?;
					let p = check_probability(v[1])?;
					let (lo, hi) = if v.len() == 3 { (0.0, v[2]) } else { (v[2], v[3]) };
					ordered(lo, hi)?;
					Ok(float(d::binom_cdf(trials, p, lo, hi)))
				})?
			}
		}
		"invbinom" | "invbinomn" => {
			need(3, 4)?;
			let area = check_probability(num_arg(host, &args[0])?)?;
			let form = opt_num(host, args.get(3), 0.0)?;
			if lower == "invbinom" {
				let trials = count_arg(limited(num_arg(host, &args[1])?)?)?;
				let p = check_probability(num_arg(host, &args[2])?)?;
				let k = d::inv_binom(area, trials, p);
				if form == 1.0 {
					// The numbers on both sides of the area, or one with the area itself.
					let upto = |k: u64| d::binom_cdf(trials, p, 0.0, k as f64);
					let row = |k: u64| vec![MathNode::int(k), float(upto(k))];
					let exact = k == 0 || upto(k - 1) == 0.0 || (upto(k) - area).abs() <= 1e-14;
					MathNode::Matrix(if exact { vec![row(k)] } else { vec![row(k - 1), row(k)] })
				} else {
					MathNode::int(k)
				}
			} else {
				let p = check_probability(num_arg(host, &args[1])?)?;
				let x = count_arg(num_arg(host, &args[2])?)?;
				let trials = d::inv_binom_n(area, p, x).ok_or_else(|| CasError::ti(780))?;
				if form == 1.0 {
					let row = |t: u64| vec![MathNode::int(t), float(d::binom_cdf(t, p, 0.0, x as f64))];
					MathNode::Matrix(vec![row(trials.saturating_sub(1)), row(trials)])
				} else {
					MathNode::int(trials)
				}
			}
		}
		"poisspdf" => {
			need(2, 2)?;
			broadcast(host, args, &|v| {
				let (mean, x) = (positive(limited(v[0])?)?, v[1]);
				at(x)?;
				Ok(float(if x >= 0.0 { d::poiss_pdf(mean, x as u64) } else { 0.0 }))
			})?
		}
		"poisscdf" => {
			need(2, 3)?;
			broadcast(host, args, &|v| {
				let (lo, hi) = if v.len() == 2 { (0.0, v[1]) } else { (v[1], v[2]) };
				ordered(lo, hi)?;
				Ok(float(d::poiss_cdf(positive(limited(v[0])?)?, lo, hi)))
			})?
		}
		"geompdf" => {
			need(2, 2)?;
			broadcast(host, args, &|v| {
				let x = v[1];
				let p = check_probability(v[0])?;
				at(x)?;
				Ok(float(if x >= 1.0 { d::geom_pdf(p, x as u64) } else { 0.0 }))
			})?
		}
		"geomcdf" => {
			need(2, 3)?;
			broadcast(host, args, &|v| {
				let (lo, hi) = if v.len() == 2 { (1.0, v[1]) } else { (v[1], v[2]) };
				let p = check_probability(v[0])?;
				if p > 0.0 && p < 1.0 {
					ordered(lo, hi)?;
				}
				Ok(float(d::geom_cdf(p, lo, hi)))
			})?
		}
		_ => return Ok(None),
	};
	Ok(Some(out))
}

/// TVM arguments in TI's order with `skip` (the solved-for variable) left out: N, I, PV, Pmt, FV, PpY, CpY,
/// PmtAt.
fn tvm_args(host: &mut dyn Host, args: &[MathNode], skip: usize) -> Result<finance::Tvm, CasError> {
	if args.len() < 4 {
		return Err(CasError::ti(930));
	}
	if args.len() > 7 {
		return Err(CasError::ti(940));
	}
	let mut v = [0.0; 5];
	let mut k = 0;
	for (slot, value) in v.iter_mut().enumerate() {
		if slot == skip {
			continue;
		}
		*value = opt_num(host, args.get(k), 0.0)?;
		k += 1;
	}
	let ppy = opt_num(host, args.get(4), 1.0)?;
	let cpy = opt_num(host, args.get(5), 1.0)?;
	let at = opt_num(host, args.get(6), 0.0)?;
	if ppy <= 0.0 || cpy <= 0.0 || at != 0.0 && at != 1.0 {
		return Err(CasError::ti(260));
	}
	above_all(v[1] / cpy)?;
	Ok(finance::Tvm {
		n: v[0],
		i: v[1],
		pv: v[2],
		pmt: v[3],
		fv: v[4],
		ppy,
		cpy,
		begin: at == 1.0,
	})
}

/// A rate of −100 % for one period takes all there is, a lower one has no meaning.
fn above_all(rate_percent: f64) -> Result<f64, CasError> {
	if rate_percent <= -100.0 {
		Err(CasError::ti(260))
	} else {
		Ok(rate_percent)
	}
}

/// The cash-flow list and frequencies of `npv`, `irr`, `mirr`.
fn cash_flows(host: &mut dyn Host, list: &MathNode, freq: Option<&MathNode>) -> Result<Vec<(f64, u64)>, CasError> {
	let flows = num_list(host, list)?;
	let freqs = match freq {
		Some(f) if *f != MathNode::Missing => num_list(host, f)?,
		_ => vec![1.0; flows.len()],
	};
	if freqs.len() != flows.len() {
		return Err(CasError::ti(240));
	}
	flows
		.into_iter()
		.zip(freqs)
		.map(|(c, f)| {
			// Reference Guide (npv, irr, mirr): integers < 10,000.
			if (0.0..10_000.0).contains(&f) && f.fract() == 0.0 {
				Ok((c, f as u64))
			} else {
				Err(CasError::ti(260))
			}
		})
		.collect()
}

/// `amortTbl`-style arguments after the leading ones: N, I, PV, [Pmt], [FV], [PpY], [CpY], [PmtAt], [round].
fn amort_args(host: &mut dyn Host, args: &[MathNode]) -> Result<(finance::Tvm, i32), CasError> {
	if args.len() < 3 {
		return Err(CasError::ti(930));
	}
	let n = num_arg(host, &args[0])?;
	let i = num_arg(host, &args[1])?;
	let pv = num_arg(host, &args[2])?;
	let fv = opt_num(host, args.get(4), 0.0)?;
	let ppy = opt_num(host, args.get(5), 1.0)?;
	let cpy = opt_num(host, args.get(6), 1.0)?;
	let at = opt_num(host, args.get(7), 0.0)?;
	if at != 0.0 && at != 1.0 {
		return Err(CasError::ti(260));
	}
	above_all(i / cpy)?;
	let begin = at == 1.0;
	let round = opt_num(host, args.get(8), 2.0)? as i32;
	let mut tvm = finance::Tvm {
		n,
		i,
		pv,
		pmt: 0.0,
		fv,
		ppy,
		cpy,
		begin,
	};
	tvm.pmt = match args.get(3) {
		None | Some(MathNode::Missing) => finance::round_to(tvm.payment(), round),
		Some(p) => num_arg(host, p)?,
	};
	Ok((tvm, round))
}

fn amort_matrix(rows: &[finance::AmortRow]) -> MathNode {
	MathNode::Matrix(
		rows.iter()
			.map(|&(k, i, p, b)| vec![MathNode::int(k), float(i), float(p), float(b)])
			.collect(),
	)
}

/// Rows of an amortization table given either as a matrix or as amortTbl arguments.
fn amort_rows(host: &mut dyn Host, npmt: u64, rest: &[MathNode]) -> Result<Vec<(f64, f64, f64)>, CasError> {
	if let [table] = rest {
		let Value::Matrix(rows) = host.concrete(table)? else {
			return Err(CasError::ti(100));
		};
		return rows
			.iter()
			.map(|r| match r.as_slice() {
				[_, Value::Number(i), Value::Number(p), Value::Number(b)] => Ok((i.to_f64(), p.to_f64(), b.to_f64())),
				_ => Err(CasError::ti(600)),
			})
			.collect();
	}
	let (tvm, round) = amort_args(host, rest)?;
	Ok(finance::amortization(npmt, &tvm, round)
		.into_iter()
		.map(|(_, i, p, b)| (i, p, b))
		.collect())
}

fn finance_function(host: &mut dyn Host, lower: &str, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let out = match lower {
		"tvmfv" => float(tvm_args(host, args, 4)?.future_value()),
		"tvmpv" => float(tvm_args(host, args, 2)?.present_value()),
		"tvmpmt" => {
			let tvm = tvm_args(host, args, 3)?;
			if tvm.n == 0.0 {
				return Err(CasError::ti(780));
			}
			float(tvm.payment())
		}
		"tvmn" => match tvm_args(host, args, 0)?.periods() {
			n if n.is_finite() => float(n),
			_ => return Err(CasError::ti(260)),
		},
		"tvmi" => float(tvm_args(host, args, 1)?.interest().ok_or_else(|| CasError::ti(780))?),
		"amorttbl" => {
			let npmt = length_arg(num_arg(host, args.first().ok_or_else(|| CasError::ti(930))?)?)?;
			let (tvm, round) = amort_args(host, &args[1..])?;
			amort_matrix(&finance::amortization(npmt, &tvm, round))
		}
		"bal" => {
			let npmt = length_arg(num_arg(host, args.first().ok_or_else(|| CasError::ti(930))?)?)?;
			let rows = amort_rows(host, npmt, &args[1..])?;
			float(rows.get(npmt as usize).ok_or_else(|| CasError::ti(230))?.2)
		}
		"σint" | "σprn" => {
			if args.len() < 3 {
				return Err(CasError::ti(930));
			}
			let a = count_arg(num_arg(host, &args[0])?)?;
			let b = length_arg(num_arg(host, &args[1])?)?;
			if a < 1 || b < a {
				return Err(CasError::ti(260));
			}
			let rows = amort_rows(host, b, &args[2..])?;
			let pick = |r: &(f64, f64, f64)| if lower == "σint" { r.0 } else { r.1 };
			let total: f64 = (a..=b)
				.map(|k| rows.get(k as usize).map(pick).ok_or_else(|| CasError::ti(230)))
				.sum::<Result<f64, _>>()?;
			float(finance::round_to(total, 2))
		}
		"npv" => {
			let [rate, cf0, list, rest @ ..] = args else {
				return Err(CasError::ti(930));
			};
			let (rate, cf0) = (above_all(num_arg(host, rate)?)?, num_arg(host, cf0)?);
			let flows = cash_flows(host, list, rest.first())?;
			float(finance::npv(rate, cf0, &flows))
		}
		"irr" => {
			let [cf0, list, rest @ ..] = args else {
				return Err(CasError::ti(930));
			};
			let cf0 = num_arg(host, cf0)?;
			let flows = cash_flows(host, list, rest.first())?;
			float(finance::irr(cf0, &flows).ok_or_else(|| CasError::ti(780))?)
		}
		"mirr" => {
			let [fr, rr, cf0, list, rest @ ..] = args else {
				return Err(CasError::ti(930));
			};
			let (fr, rr) = (above_all(num_arg(host, fr)?)?, above_all(num_arg(host, rr)?)?);
			let cf0 = num_arg(host, cf0)?;
			let flows = cash_flows(host, list, rest.first())?;
			float(finance::mirr(fr, rr, cf0, &flows).ok_or_else(|| CasError::ti(40))?)
		}
		"eff" | "nom" => {
			if args.len() != 2 {
				return Err(arity(args, 2));
			}
			broadcast(host, args, &|v| {
				let (rate, cpy) = (v[0], v[1]);
				if cpy <= 0.0 {
					return Err(CasError::ti(260));
				}
				Ok(float(if lower == "eff" {
					above_all(rate / cpy)?;
					finance::eff(rate, cpy)
				} else {
					finance::nom(above_all(rate)?, cpy)
				}))
			})?
		}
		"dbd" => {
			let [a, b] = args else { return Err(arity(args, 2)) };
			let days = |v: &[f64]| finance::dbd(v[0], v[1]).map(integer).ok_or_else(|| CasError::ti(260));
			broadcast(host, &[a.clone(), b.clone()], &days)?
		}
		"dbd_mdy" | "dbd_dmy" => {
			let [a, b] = args else { return Err(arity(args, 2)) };
			let (a, b) = (num_list(host, a)?, num_list(host, b)?);
			integer(finance::dbd_lists(&a, &b, lower == "dbd_dmy").ok_or_else(|| CasError::ti(260))?)
		}
		_ => return Ok(None),
	};
	Ok(Some(out))
}

/// `nDerivative(expr, var=value [,order])` / `nDerivative(expr, var [,order]) | var=value`: the value of the derivative,
/// as in TI, and central differences for a function without a formula.
fn numeric_derivative(host: &mut dyn Host, args: &[MathNode]) -> Result<Option<MathNode>, CasError> {
	let order = opt_num(host, args.get(2), 1.0)?;
	if order != 1.0 && order != 2.0 {
		return Err(CasError::ti(1270));
	}
	let derivative = |f: &MathNode, x: &MathNode| {
		let order = MathNode::int(order as u64);
		MathNode::call(DERIVATIVE, vec![f.clone(), x.clone(), order])
	};
	let exact;
	let (f, var, at) = match args {
		[
			f,
			point @ MathNode::Binary {
				op: BinaryOp::Eq,
				lhs,
				rhs,
			},
			..,
		] => match lhs.as_ref() {
			MathNode::Symbol(v) => {
				let whole = MathNode::binary(BinaryOp::With, derivative(f, lhs), point.clone());
				exact = host.evaluate(&whole).ok().filter(is_value);
				match num_arg(host, rhs) {
					Ok(at) => (f, v.clone(), at),
					Err(e) => return exact.map(Some).ok_or(e),
				}
			}
			_ => return Err(CasError::ti(140)),
		},
		// Without a value, that of the name counts, or x in a graph.
		[f, x @ MathNode::Symbol(v), ..] => {
			let d = host.evaluate(&derivative(f, x))?;
			match host.concrete(x) {
				Ok(Value::Number(at)) if is_value(&d) => {
					exact = Some(d);
					(f, v.clone(), at.to_f64())
				}
				_ => return Ok(Some(d)),
			}
		}
		_ => return Ok(None),
	};
	let mut f = f.clone();
	if exact.is_some() {
		// Any number for a name without a value: x²+y has the slope 4 at 2, whatever y is.
		for name in crate::engine::open_names(&f) {
			let symbol = MathNode::Symbol(name.clone());
			if name != nspire_math::name_key(&var) && host.evaluate(&symbol).is_ok_and(|v| v == symbol) {
				f = crate::engine::substitute(&f, &name, &float(0.7310585786));
			}
		}
	}
	let mut value = |x: f64| -> Result<f64, CasError> {
		// Not put in here: `f` can be a name that holds an expression in the variable.
		let point = MathNode::binary(BinaryOp::Eq, MathNode::Symbol(var.clone()), float(x));
		let at = MathNode::binary(BinaryOp::With, f.clone(), point);
		match host.concrete(&MathNode::call("approx", vec![at])) {
			Ok(Value::Number(n)) => in_range(&n),
			Ok(_) => Ok(f64::NAN),
			Err(CasError::Ti(e)) if e.code == 800 || e.code == 250 => Ok(f64::NAN),
			Err(e) => Err(e),
		}
	};
	if let Some(v) = exact {
		// The formula of a piecewise function or of floor has a value at a break too, where TI answers undef.
		let broken = match breaks(&mut value, at, order == 2.0) {
			Err(e) if e.code() == 180 => return Err(e),
			// No value beside the place, as nCr(5,x) at 2: only the formula tells.
			Err(_) => false,
			Ok(broken) => broken,
		};
		return Ok(Some(if broken { MathNode::Constant(Constant::Undef) } else { v }));
	}
	let h = 0.001;
	let (lo, mid, hi) = (value(at - h)?, value(at)?, value(at + h)?);
	let slope = |lo: f64, hi: f64, h: f64| {
		if order == 1.0 {
			(hi - lo) / (2.0 * h)
		} else {
			(hi - 2.0 * mid + lo) / (h * h)
		}
	};
	// Two steps cancel the largest part of the error.
	let near = slope(value(at - h / 2.0)?, value(at + h / 2.0)?, h / 2.0);
	let d = (4.0 * near - slope(lo, hi, h)) / 3.0;
	// Not differentiable there (TI: undef) when the one-sided slopes disagree.
	let (left, right) = ((mid - lo) / h, (hi - mid) / h);
	let kink = order == 1.0 && (left - right).abs() > 1e-2 * left.abs().max(right.abs()).max(1.0);
	Ok(Some(if d.is_finite() && !kink {
		float(d)
	} else {
		MathNode::Constant(Constant::Undef)
	}))
}

/// Whether `f` has no value at `at`, or its slopes on the two sides (`twice`: its second differences too) do not come
/// together there. Those of a smooth function do as the step gets small. At the end of a domain one side decides.
fn breaks(f: &mut dyn FnMut(f64) -> Result<f64, CasError>, at: f64, twice: bool) -> Result<bool, CasError> {
	let mid = match f(at) {
		Err(e) if e.code() == 180 => return Err(e),
		// Too large for a decimal is a number all the same; sign(0) is none.
		Err(e) => return Ok(e.code() != 830),
		Ok(mid) if !mid.is_finite() => return Ok(true),
		Ok(mid) => mid,
	};
	// The difference of the two sides with the step `h`, and the larger side.
	let mut sides = |h: f64, second: bool| -> Result<(f64, f64), CasError> {
		let mut side = |h: f64| -> Result<f64, CasError> {
			let near = f(at + h)?;
			Ok(if second {
				(f(at + 2.0 * h)? - 2.0 * near + mid) / (h * h)
			} else {
				(near - mid) / h
			})
		};
		let (left, right) = (side(-h)?, side(h)?);
		Ok(((left - right).abs(), left.abs().max(right.abs())))
	};
	let mut apart = |unit: f64, second: bool| -> Result<bool, CasError> {
		let (far, close) = if second { (1e-2, 1e-3) } else { (1e-4, 1e-6) };
		let ((wide, before), (narrow, size)) = (sides(far * unit, second)?, sides(close * unit, second)?);
		// What 14 digits of the values leave open.
		let noise = 1e-12 * mid.abs() / (close * unit).powi(if second { 2 } else { 1 });
		// At a jump both slopes grow with 1/h: those of sign at 0 are even equal.
		Ok(size > noise && (narrow > (1e-5 * size).max(noise) && narrow > 0.5 * wide || size > 50.0 * before))
	};
	// The steps have to show in the 14 digits of a large `at`. Near 0 the function can change within them, as 1/x at
	// 1ᴇ−6 does: then steps of its size decide.
	let unit = (at.abs() / 1e6).max(1.0);
	let near_zero = at != 0.0 && at.abs() < 1.0;
	for second in [false, true] {
		if (twice || !second) && apart(unit, second)? && (!near_zero || apart(at.abs(), second)?) {
			return Ok(true);
		}
	}
	Ok(false)
}

/// A number, also one too large for a decimal, or undef.
fn is_value(n: &MathNode) -> bool {
	match decimal_value(n, &DisplaySettings::default()) {
		Ok(v) => matches!(v, Value::Number(_) | Value::Undef),
		Err(e) => matches!(e, EvalError::Ti { code: 830, .. }),
	}
}

/// `nfMax`/`nfMin(expr, var [,lower, upper])`: a dense scan, then golden-section refinement.
fn numeric_extremum(host: &mut dyn Host, args: &[MathNode], max: bool) -> Result<Option<MathNode>, CasError> {
	let (f, var) = match args {
		[f, MathNode::Symbol(v), ..] => (f, v.clone()),
		_ => return Err(CasError::ti(1260)),
	};
	let (lo, hi) = match (args.get(2), args.get(3)) {
		(Some(a), Some(b)) => (num_arg(host, a)?, num_arg(host, b)?),
		_ => (f64::NEG_INFINITY, f64::INFINITY),
	};
	// The scan needs an end: 1000, or 1000 past the other bound.
	let (lo, hi) = match (lo.is_finite(), hi.is_finite()) {
		(true, true) => (lo, hi),
		(true, false) => (lo, (lo + 1e3).max(1e3)),
		(false, true) => ((hi - 1e3).min(-1e3), hi),
		(false, false) => (-1e3, 1e3),
	};
	let compiled = host.compiled(f, &var).ok_or_else(|| CasError::ti(1260))?;
	let g = |x: f64| {
		let y = compiled.eval(x);
		if y.is_nan() {
			f64::NEG_INFINITY
		} else if max {
			y
		} else {
			-y
		}
	};
	let steps = 20_000;
	let mut best = (lo, g(lo));
	for k in 0..=steps {
		let x = lo + (hi - lo) * k as f64 / steps as f64;
		let y = g(x);
		if y > best.1 {
			best = (x, y);
		}
	}
	let step = (hi - lo) / steps as f64;
	let (mut a, mut b) = ((best.0 - step).max(lo), (best.0 + step).min(hi));
	let ratio = (5f64.sqrt() - 1.0) / 2.0;
	for _ in 0..200 {
		let c = b - ratio * (b - a);
		let d = a + ratio * (b - a);
		if g(c) > g(d) {
			b = d;
		} else {
			a = c;
		}
	}
	let x = 0.5 * (a + b);
	let near = 1e-7 * (hi - lo).min(1.0);
	let x = if (x - x.round()).abs() < near { x.round() } else { x };
	Ok(Some(float(x)))
}

/// `LU` of a concrete square matrix with TI's partial pivoting (largest magnitude first): lower, upper, and the
/// permutation matrix with `perm·A = lower·upper`. Exact for exact input; `None` if an element is not a number.
pub fn lu_decomposition(rows: &[Vec<Value>]) -> Option<(MathNode, MathNode, MathNode)> {
	use num_rational::BigRational;
	use num_traits::{One, Signed};
	let n = rows.len();
	let approx = rows
		.iter()
		.flatten()
		.any(|v| matches!(v, Value::Number(Num::Approx(_))));
	let mut a: Vec<Vec<BigRational>> = rows
		.iter()
		.map(|r| {
			r.iter()
				.map(|v| match v {
					Value::Number(Num::Exact(q)) => Some(q.clone()),
					Value::Number(Num::Approx(x)) => BigRational::from_float(*x),
					_ => None,
				})
				.collect::<Option<Vec<_>>>()
		})
		.collect::<Option<_>>()?;
	if a.iter().any(|r| r.len() != n) {
		return None;
	}
	let mut perm: Vec<usize> = (0..n).collect();
	let mut l = vec![vec![BigRational::zero(); n]; n];
	for k in 0..n {
		let pivot = (k..n).max_by(|&i, &j| a[i][k].abs().cmp(&a[j][k].abs()).then(j.cmp(&i)))?;
		a.swap(k, pivot);
		l.swap(k, pivot);
		perm.swap(k, pivot);
		l[k][k] = BigRational::one();
		if a[k][k].is_zero() {
			continue;
		}
		for i in k + 1..n {
			let f = &a[i][k] / &a[k][k];
			for j in k..n {
				let d = &f * &a[k][j];
				a[i][j] -= d;
			}
			l[i][k] = f;
		}
	}
	let cell = |q: &BigRational| {
		if approx {
			float(num_traits::ToPrimitive::to_f64(q).unwrap_or(f64::NAN))
		} else {
			Value::Number(Num::Exact(q.clone())).to_node()
		}
	};
	let matrix = |m: &[Vec<BigRational>]| MathNode::Matrix(m.iter().map(|r| r.iter().map(cell).collect()).collect());
	let p: Vec<Vec<BigRational>> = perm
		.iter()
		.map(|&c| {
			(0..n)
				.map(|j| {
					if j == c {
						BigRational::one()
					} else {
						BigRational::zero()
					}
				})
				.collect()
		})
		.collect();
	Some((
		matrix(&l),
		matrix(&a),
		MathNode::Matrix(
			p.iter()
				.map(|r| {
					r.iter()
						.map(|q| Value::Number(Num::Exact(q.clone())).to_node())
						.collect()
				})
				.collect(),
		),
	))
}

/// Exact rational from a value (for bitwise operations and bases).
pub(crate) fn exact_integer(v: &Value) -> Option<BigInt> {
	match v {
		Value::Number(Num::Exact(r)) if r.is_integer() => Some(r.to_integer()),
		_ => None,
	}
}
