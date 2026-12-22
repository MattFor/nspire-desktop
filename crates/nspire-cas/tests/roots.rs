//! Solutions put back into their equations: each root is a root, none is missing, and the numeric commands of the same
//! session stay right. Without Giac the tests pass.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::eval::{NoEnvironment, Value, evaluate};
use nspire_math::format::{CalculationMode, ComplexFormat, DisplaySettings};
use nspire_math::{BinaryOp, Constant, MathNode, PrefixOp, SQRT, parse, to_linear};

type C = (f64, f64);

struct Random(u64);

impl Random {
	fn below(&mut self, n: u64) -> u64 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(self.0 >> 33) % n
	}
	fn coefficient(&mut self) -> f64 {
		self.below(19) as f64 - 9.0
	}
}

fn settings(calculation: CalculationMode) -> DisplaySettings {
	DisplaySettings {
		calculation,
		..DisplaySettings::default()
	}
}

fn run(cas: &mut GiacCas, entry: &str, s: &DisplaySettings) -> MathNode {
	let node = parse(entry).unwrap_or_else(|e| panic!("{entry}: {e}"));
	match cas.evaluate(&node, s) {
		Ok(o) => o.value,
		Err(e) => panic!("{entry}: {}", e.display()),
	}
}

fn mul(a: C, b: C) -> C {
	(a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

/// The value of a root; a real part comes from the numeric engine.
fn value(n: &MathNode) -> Option<C> {
	if *n == MathNode::Constant(Constant::I) {
		return Some((0.0, 1.0));
	}
	if let Ok(Value::Number(v)) = evaluate(n, &NoEnvironment, &settings(CalculationMode::Approximate)) {
		return Some((v.to_f64(), 0.0));
	}
	match n {
		MathNode::Prefix {
			op: PrefixOp::Neg, arg, ..
		} => value(arg).map(|a| (-a.0, -a.1)),
		MathNode::Binary { op, lhs, rhs } => {
			let (a, b) = (value(lhs)?, value(rhs)?);
			match op {
				BinaryOp::Add => Some((a.0 + b.0, a.1 + b.1)),
				BinaryOp::Sub => Some((a.0 - b.0, a.1 - b.1)),
				BinaryOp::Mul => Some(mul(a, b)),
				BinaryOp::Div if b.1 == 0.0 => Some((a.0 / b.0, a.1 / b.0)),
				_ => None,
			}
		}
		MathNode::Call { name, args } if name == SQRT => {
			let a = value(args.first()?)?;
			(a.1 == 0.0 && a.0 < 0.0).then(|| (0.0, (-a.0).sqrt()))
		}
		_ => None,
	}
}

/// The alternatives of a solution, each with its `name=value` pairs; a list is one alternative for each element.
fn alternatives(n: &MathNode) -> Vec<Vec<(String, MathNode)>> {
	match n {
		MathNode::Constant(Constant::False) => Vec::new(),
		MathNode::List(items) => items.iter().map(|v| vec![("x".into(), v.clone())]).collect(),
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => [alternatives(lhs), alternatives(rhs)].concat(),
		MathNode::Binary {
			op: BinaryOp::And,
			lhs,
			rhs,
		} => vec![[alternatives(lhs).concat(), alternatives(rhs).concat()].concat()],
		MathNode::Binary {
			op: BinaryOp::Eq,
			lhs,
			rhs,
		} if matches!(lhs.as_ref(), MathNode::Symbol(_)) => vec![vec![(to_linear(lhs), rhs.as_ref().clone())]],
		other => panic!("not a solution: {}", to_linear(other)),
	}
}

/// Σ c·x^k, and Σ |c|·|x|^k as its scale.
fn at(p: &[f64], x: C) -> (f64, f64) {
	let sum = p.iter().fold((0.0, 0.0), |acc, c| {
		let m = mul(acc, x);
		(m.0 + c, m.1)
	});
	let size = x.0.hypot(x.1);
	(sum.0.hypot(sum.1), p.iter().fold(0.0, |acc, c| acc * size + c.abs()))
}

/// Sign changes on a grid inside the bound of the roots: a lower limit for the number of real roots.
fn sign_changes(p: &[f64]) -> usize {
	let bound = 1.0 + p.iter().map(|c| (c / p[0]).abs()).fold(0.0, f64::max);
	let signs: Vec<bool> = (0..=4000)
		.map(|k| -bound + 2.0 * bound * f64::from(k) / 4000.0 + 1e-7)
		.map(|x| p.iter().fold(0.0, |acc, c| acc * x + c) > 0.0)
		.collect();
	signs.windows(2).filter(|w| w[0] != w[1]).count()
}

#[test]
fn roots_solve_their_polynomial_and_none_is_missing() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut random = Random(20);
	for case in 0..60 {
		let degree = 1 + random.below(5) as usize;
		let decimals = case % 3 == 1;
		let s = settings(if case % 3 == 2 {
			CalculationMode::Approximate
		} else {
			CalculationMode::Auto
		});
		let mut p: Vec<f64> = (0..=degree).map(|_| random.coefficient()).collect();
		p[0] = p[0].abs() + 1.0;
		if decimals {
			p[degree] += 0.5;
		}
		let text = p
			.iter()
			.enumerate()
			.map(|(k, c)| format!("({c})*x^{}", degree - k))
			.collect::<Vec<_>>()
			.join("+");
		for (command, complex) in [
			(format!("solve({text}=0,x)"), false),
			(format!("zeros({text},x)"), false),
			(format!("polyRoots({text},x)"), false),
			(format!("cSolve({text}=0,x)"), true),
			(format!("cPolyRoots({text},x)"), true),
		] {
			let answer = run(&mut cas, &command, &s);
			let shown = format!("{command} is {}", to_linear(&answer));
			let mut roots: Vec<C> = alternatives(&answer)
				.iter()
				.map(|a| value(&a[0].1).unwrap_or_else(|| panic!("{shown}")))
				.collect();
			for r in &roots {
				let (rest, scale) = at(&p, *r);
				assert!(rest <= 1e-8 * scale, "{shown}: {r:?} leaves {rest}");
			}
			if command.contains("oly") && complex {
				assert_eq!(roots.len(), degree, "{shown}");
			}
			roots.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-9);
			let least = if complex {
				usize::from(roots.len() < degree) + sign_changes(&p)
			} else {
				sign_changes(&p)
			};
			assert!(roots.len() >= least.max(degree % 2).min(degree), "{shown}");
		}
		if case % 10 == 9 {
			let area = run(&mut cas, "nInt(x^2,x,0,1)", &s);
			assert!(
				value(&area).is_some_and(|v| (v.0 - 1.0 / 3.0).abs() < 1e-9),
				"{}",
				to_linear(&area)
			);
		}
	}
}

#[test]
fn a_sum_and_a_product_give_both_pairs() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut random = Random(21);
	for case in 0..12 {
		let s = settings(if case % 2 == 0 {
			CalculationMode::Approximate
		} else {
			CalculationMode::Auto
		});
		let (a, b) = (random.coefficient() + 0.5, random.coefficient());
		let (sum, product) = (a + b, a * b);
		let answer = run(&mut cas, &format!("solve(x+y=({sum}) and x*y=({product}),x,y)"), &s);
		let shown = to_linear(&answer);
		let pairs = alternatives(&answer);
		assert_eq!(pairs.len(), 2, "{sum} {product}: {shown}");
		for pair in pairs {
			let of = |name: &str| {
				pair.iter()
					.find(|(n, _)| n == name)
					.and_then(|(_, v)| value(v))
					.expect(name)
					.0
			};
			let (x, y) = (of("x"), of("y"));
			assert!(
				(x + y - sum).abs() < 1e-9 && (x * y - product).abs() < 1e-8,
				"{sum} {product}: {shown}"
			);
		}
	}
}

/// The displays of one session, as the history shows them.
#[test]
fn everyday_equations_and_the_numeric_commands_after_them() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let mut wrong = Vec::new();
	for (mode, entry, want) in [
		// Giac 1.9 cannot give the roots of the first cubic in one step, Giac 2.1 not those of the second, and no
		// version the exact ones of the third.
		(
			CalculationMode::Auto,
			"polyRoots(6*x^3-7*x^2-3*x+4,x)",
			"{-(√(97)-1)/12,(√(97)+1)/12,1}",
		),
		(CalculationMode::Auto, "polyRoots(4*x^3+3*x^2+6*x-7,x)", "{0.697383}"),
		(
			CalculationMode::Auto,
			"polyRoots(6*x^4-15*x^3+9*x^2+12*x-12,x)",
			"{-0.91082,1}",
		),
		(
			CalculationMode::Auto,
			"polyRoots(x^3-4*x^2+3*x+1,x)",
			"{-0.24698,1.44504,2.80194}",
		),
		(
			CalculationMode::Auto,
			"cFactor(8*x^5+7*x^4+4*x^3-9*x^2+5*x)",
			"x*(8*x^4+7*x^3+4*x^2-9*x+5)",
		),
		(CalculationMode::Auto, "solve(x^2=2.25,x)", "x=-1.5 or x=1.5"),
		(CalculationMode::Auto, "solve(2.*x+1=5,x)", "x=2."),
		(CalculationMode::Auto, "solve(a*x=2.5,x)", "x=2.5/a"),
		(CalculationMode::Auto, "solve(x^2=2.25,x)|x>0", "x=1.5"),
		(CalculationMode::Auto, "solve(x^2>2.25,x)", "x<-1.5 or x>1.5"),
		(
			CalculationMode::Auto,
			"solve(x+y=3.5 and x-y=1,x,y)",
			"x=2.25 and y=1.25",
		),
		(CalculationMode::Auto, "exp▶list(solve(x^2=2.25,x),x)", "{-1.5,1.5}"),
		(
			CalculationMode::Auto,
			"approx(solve(x^2=2,x))",
			"x=-1.41421 or x=1.41421",
		),
		(CalculationMode::Auto, "cSolve(x^2=-2.25,x)", "x=-1.5*𝑖 or x=1.5*𝑖"),
		(CalculationMode::Auto, "nInt(x^2,x,0,1)", "0.333333"),
		(
			CalculationMode::Auto,
			"solve(x^3-3*x+1=0,x)",
			"x=-1.87939 or x=0.347296 or x=1.53209",
		),
		(CalculationMode::Auto, "nInt(x^2,x,0,1)", "0.333333"),
		(CalculationMode::Auto, "nSolve(x^3+x=4,x)", "1.3788"),
		(CalculationMode::Auto, "solve(x^3=x+1,x=1)", "x=1.32472"),
		(CalculationMode::Auto, "zeros(x^3-2*x^2+10*x-4,x)", "{0.428901}"),
		(CalculationMode::Auto, "solve(x^4+x+1=0,x)", "false"),
		(
			CalculationMode::Auto,
			"solve((x-2)*(x^3+x+1)=0,x)",
			"x=-0.682328 or x=2",
		),
		(CalculationMode::Auto, "solve((x^3+x+1)/(x-2)=0,x)", "x=-0.682328"),
		(CalculationMode::Auto, "solve(x^3+x+1=0 or x=2,x)", "x=-0.682328 or x=2"),
		(CalculationMode::Auto, "right(solve(x^3+x+1=0,x))", "-0.682328"),
		(CalculationMode::Auto, "solve(x^3+a*x+1=0,x)", "x^3+a*x+1=0"),
		// Roots that stand more than once, and equations that hold for every x.
		(CalculationMode::Auto, "polyRoots(0.5*x^2-0.1*x+0.005,x)", "{0.1,0.1}"),
		(
			CalculationMode::Auto,
			"polyRoots(x^4-5.0*x^2+6.25,x)",
			"{-1.58114,-1.58114,1.58114,1.58114}",
		),
		(
			CalculationMode::Auto,
			"polyRoots(x^3+3.3*x^2+3.63*x+1.331,x)",
			"{-1.1,-1.1,-1.1}",
		),
		(CalculationMode::Auto, "solve(x^3-x^3=0,x)", "true"),
		(CalculationMode::Auto, "zeros(x^3-x^3,x)", "{\u{f041}1}"),
		// The search for complex roots leaves the real mode on for the next entry.
		(CalculationMode::Auto, "solve(x^4+1=0,x)", "false"),
		(CalculationMode::Auto, "√(x^2)", "abs(x)"),
		(CalculationMode::Auto, "solve(0*x^3=1,x)", "false"),
		(
			CalculationMode::Auto,
			"cSolve(x^4=5,x)",
			"x=5^(1/4)*𝑖 or x=-5^(1/4)*𝑖 or x=-5^(1/4) or x=5^(1/4)",
		),
		(
			CalculationMode::Approximate,
			"solve(x^2+y^2=25 and x-y=1,x,y)",
			"x=-3. and y=-4. or x=4. and y=3.",
		),
		(
			CalculationMode::Approximate,
			"cSolve(x^2+x+1=0,x)",
			"x=-0.5+0.866025*𝑖 or x=-0.5-0.866025*𝑖",
		),
		(CalculationMode::Approximate, "solve(ln(x-1)+ln(x+1)=ln(3),x)", "x=2."),
		(
			CalculationMode::Approximate,
			"solve(x^2-2*x+a=0,x)",
			"x=√(1.-a)+1. or x=1.-√(1.-a)",
		),
	] {
		let s = settings(mode);
		let got = match cas.evaluate(&parse(entry).expect("parses"), &s) {
			Ok(o) => to_linear(&o.display).replace('−', "-").replace('\u{f02f}', "𝑖"),
			Err(e) => e.display(),
		};
		if got != want {
			wrong.push(format!("{entry} gives {got}, not {want}"));
		}
	}
	assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Giac 1.9 drops the curve x*y=1 beside the point (0,0), and ends in an error on the root of a list with −8.
#[test]
fn a_shared_factor_and_a_list_of_roots() {
	if locate_giac().is_none() {
		return;
	}
	let mut cas = GiacCas::new();
	let s = settings(CalculationMode::Auto);
	for entry in [
		"solve(x^2*y=x and x*y^2=y,{x,y})",
		"solve(x^2*y=x and x*y^2=y and z=x,{x,y,z})",
		"cSolve(x^2*y=x and x*y^2=y,{x,y})",
	] {
		let text = to_linear(&run(&mut cas, entry, &s));
		let parts: Vec<&str> = text.split(" or ").collect();
		let point = parts.iter().filter(|p| p.starts_with("x=0 and y=0")).count();
		let curve = parts.iter().filter(|p| p.contains("1/")).count();
		assert_eq!((parts.len(), point, curve), (2, 1, 1), "{entry}: {text}");
	}
	let s = DisplaySettings {
		complex: ComplexFormat::Rectangular,
		..s
	};
	let text = to_linear(&run(&mut cas, "{−8,8}^(1/3)", &s));
	assert_eq!(text, "{1+√(3)*\u{F02F},2}");
}
