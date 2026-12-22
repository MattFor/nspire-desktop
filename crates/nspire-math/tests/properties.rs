//! Property tests: every printable tree round-trips through linear text (both notations) and r2dtotree, printing
//! is canonical, and no input makes any part of the crate panic.

use nspire_math::edit::Editor;
use nspire_math::eval::{NoEnvironment, compile, evaluate};
use nspire_math::format::{DisplaySettings, format_float, format_full, format_result};
use nspire_math::layout::{FontMetrics, TextExtent, TextStyle, layout, layout_edit};
use nspire_math::{
	BinaryOp, Constant, DERIVATIVE, Decimal, INTEGRAL, MathNode, Notation, Number, PRODUCT, PostfixOp, PrefixOp,
	PrintOptions, Radix, SQRT, SUM, parse, r2d, to_linear, to_linear_with,
};
use num_bigint::BigUint;
use proptest::prelude::*;

const NAMES: &[&str] = &[
	"x",
	"y",
	"ab",
	"θ",
	"x₁",
	"v₂",
	"stat.RegEqn",
	"lib\\fn",
	"z_",
	"y'",
	"y''",
	"Ans",
	"ñ",
	"Δx",
	"\u{F041}1",
	"\u{F042}2",
	"?",
	"'x",
	"r²",
	"list▶mat",
	"sin\u{F005}",
	"e",
	"i",
	"E5",
	"D",
];
const FUNCTIONS: &[&str] = &[
	"f",
	"sin",
	"solve",
	"abs",
	"root",
	"log",
	"piecewise",
	"system",
	"limit",
	"seq",
	"R▶Pθ",
	"tan\u{F005}",
	SQRT,
	INTEGRAL,
	SUM,
	PRODUCT,
	DERIVATIVE,
	"mat▶list",
	"y'",
];
const UNITS: &[&str] = &["m", "km", "°C", "s2", "Ω", "c", "Mm"];

fn leaf() -> impl Strategy<Value = MathNode> {
	prop_oneof![
		(0u64..1_000_000).prop_map(MathNode::int),
		"[1-9][0-9]{20,40}".prop_map(|s| MathNode::Number(Number::Integer(
			BigUint::parse_bytes(s.as_bytes(), 10).unwrap_or_default()
		))),
		(0u64..10_000_000, -30i64..30, prop::option::of(-40i64..40)).prop_map(|(d, e, k)| {
			let digits = BigUint::from(d);
			MathNode::Number(Number::Float(match k {
				Some(k) => Decimal::with_e_notation(digits, e, k),
				None => Decimal::new(digits, e),
			}))
		}),
		(prop::bool::ANY, 0u64..u64::MAX).prop_map(|(hex, v)| MathNode::Number(Number::Based {
			radix: if hex { Radix::Hex } else { Radix::Binary },
			value: BigUint::from(v),
		})),
		prop::sample::select(NAMES).prop_map(MathNode::sym),
		prop::sample::select(vec![
			Constant::Pi,
			Constant::E,
			Constant::I,
			Constant::Infinity,
			Constant::Undef,
			Constant::True,
			Constant::False
		])
		.prop_map(MathNode::Constant),
		"[ -~äπ√∠\"]{0,8}".prop_map(MathNode::Str),
		prop::sample::select(UNITS).prop_map(|u| MathNode::Unit(u.to_owned())),
		Just(MathNode::Void),
		(0u64..360, prop::option::of(0u64..60), prop::option::of(0u64..60))
			.prop_filter("minutes or seconds", |(_, m, s)| m.is_some() || s.is_some())
			.prop_map(|(d, m, s)| MathNode::Dms {
				degrees: Number::Integer(d.into()),
				minutes: m.map(|v| Number::Integer(v.into())),
				seconds: s.map(|v| Number::Integer(v.into())),
			}),
	]
}

const BINARY: &[BinaryOp] = &[
	BinaryOp::Add,
	BinaryOp::Sub,
	BinaryOp::Mul,
	BinaryOp::Div,
	BinaryOp::Pow,
	BinaryOp::DotAdd,
	BinaryOp::DotSub,
	BinaryOp::DotMul,
	BinaryOp::DotDiv,
	BinaryOp::DotPow,
	BinaryOp::Concat,
	BinaryOp::Eq,
	BinaryOp::Ne,
	BinaryOp::Lt,
	BinaryOp::Le,
	BinaryOp::Gt,
	BinaryOp::Ge,
	BinaryOp::Angle,
	BinaryOp::And,
	BinaryOp::Or,
	BinaryOp::Xor,
	BinaryOp::Nor,
	BinaryOp::Nand,
	BinaryOp::Implies,
	BinaryOp::Iff,
	BinaryOp::With,
	BinaryOp::Assign,
];

fn target() -> impl Strategy<Value = MathNode> {
	prop_oneof![
		prop::sample::select(NAMES).prop_map(MathNode::sym),
		prop::sample::select(UNITS).prop_map(|u| MathNode::Unit(u.to_owned())),
		// A compound unit: `_m*_s^2/_kg`.
		(
			prop::sample::select(UNITS),
			prop::collection::vec((any::<bool>(), prop::sample::select(UNITS), 1u64..4), 1..3)
		)
			.prop_map(|(first, rest)| {
				let unit = |u: &str| MathNode::Unit(u.to_owned());
				rest.into_iter().fold(unit(first), |n, (times, u, e)| {
					let op = if times { BinaryOp::Mul } else { BinaryOp::Div };
					let power = match e {
						1 => unit(u),
						e => MathNode::binary(BinaryOp::Pow, unit(u), MathNode::int(e)),
					};
					MathNode::binary(op, n, power)
				})
			}),
		(prop::sample::select(&["f", "approxFraction"][..]), 0u64..9)
			.prop_map(|(f, n)| MathNode::call(f, vec![MathNode::int(n)])),
	]
}

fn tree() -> impl Strategy<Value = MathNode> {
	leaf().prop_recursive(5, 48, 4, |inner| {
		prop_oneof![
			prop::collection::vec(inner.clone(), 0..4)
				.prop_filter("TI reads a list of equal lists as a matrix", |items| {
					let lens: Vec<usize> = items
						.iter()
						.filter_map(|i| match i {
							MathNode::List(r) => Some(r.len()),
							_ => None,
						})
						.collect();
					lens.len() != items.len() || lens.first().is_none_or(|&w| w == 0 || lens.iter().any(|&l| l != w))
				})
				.prop_map(MathNode::List),
			(1usize..3, 1usize..3)
				.prop_flat_map({
					let inner = inner.clone();
					move |(r, c)| prop::collection::vec(prop::collection::vec(inner.clone(), c..=c), r..=r)
				})
				.prop_map(MathNode::Matrix),
			(
				prop::sample::select(FUNCTIONS),
				prop::collection::vec(inner.clone(), 0..4),
				any::<bool>(),
				any::<prop::sample::Index>()
			)
				.prop_map(|(f, mut args, omit, hole)| {
					// An omitted argument needs a neighbour: `f()` is a call without arguments.
					if omit && args.len() >= 2 {
						let i = hole.index(args.len());
						args[i] = MathNode::Missing;
					}
					MathNode::call(f, args)
				}),
			(inner.clone(), prop::collection::vec(inner.clone(), 1..3))
				.prop_filter("a number before [ multiplies", |(b, _)| !matches!(
					b,
					MathNode::Number(_)
				))
				.prop_map(|(b, i)| MathNode::Index {
					base: Box::new(b),
					indices: i
				}),
			(
				prop::sample::select(vec![
					PrefixOp::Neg,
					PrefixOp::PlusMinus,
					PrefixOp::Not,
					PrefixOp::Indirection,
					PrefixOp::Angle
				]),
				inner.clone()
			)
				.prop_map(|(op, a)| MathNode::prefix(op, a)),
			(
				prop::sample::select(vec![
					PostfixOp::Factorial,
					PostfixOp::Percent,
					PostfixOp::Degree,
					PostfixOp::Radian,
					PostfixOp::Gradian,
					PostfixOp::Transpose,
					PostfixOp::Prime
				]),
				inner.clone()
			)
				.prop_map(|(op, a)| MathNode::postfix(op, a)),
			(prop::sample::select(BINARY), inner.clone(), inner.clone())
				.prop_map(|(op, a, b)| MathNode::binary(op, a, b)),
			(
				prop::sample::select(vec![BinaryOp::Store, BinaryOp::Convert]),
				inner,
				target()
			)
				.prop_map(|(op, a, t)| MathNode::binary(op, a, t)),
		]
	})
}

/// A statement around an expression: plain, `Define`, a command, or chained.
fn statement() -> impl Strategy<Value = MathNode> {
	prop_oneof![
		4 => tree(),
		1 => tree().prop_map(|t| MathNode::Define {
			access: None,
			target: Box::new(MathNode::call("f", vec![MathNode::sym("x")])),
			body: Box::new(t),
		}),
		1 => prop::collection::vec(tree(), 0..3).prop_map(|args| MathNode::Command {
			name: "Disp".into(),
			args
		}),
		1 => prop::collection::vec(tree(), 2..4).prop_map(MathNode::Statements),
	]
}

fn plain() -> PrintOptions {
	PrintOptions {
		notation: Notation::Plain,
		explicit_fractions: false,
	}
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(1500))]

	#[test]
	fn ti_text_round_trips(t in statement()) {
		let text = to_linear(&t);
		let back = parse(&text);
		prop_assert_eq!(back.as_ref(), Ok(&t), "text {:?}", text);
	}

	#[test]
	fn plain_text_round_trips(t in statement()) {
		let text = to_linear_with(&t, &plain());
		let back = parse(&text);
		prop_assert_eq!(back.as_ref(), Ok(&t), "text {:?}", text);
		// Explicit fractions only add brackets.
		let explicit = to_linear_with(&t, &PrintOptions { notation: Notation::Plain, explicit_fractions: true });
		let reparsed = parse(&explicit);
		prop_assert_eq!(reparsed.as_ref(), Ok(&t), "text {:?}", explicit);
	}

	#[test]
	fn printing_is_canonical(t in statement()) {
		let once = to_linear(&t);
		let node = parse(&once).expect("printed text parses");
		prop_assert_eq!(to_linear(&node), once);
	}

	#[test]
	fn r2dtotree_round_trips(t in tree()) {
		let xml = r2d::to_r2dtotree(&t);
		prop_assert_eq!(r2d::from_xml(&xml), Ok(Some(t)), "xml {}", xml);
	}

	#[test]
	fn editor_rows_round_trip(t in tree()) {
		let e = Editor::from_node(&t);
		prop_assert_eq!(e.node(), Ok(Some(t.clone())), "rows {:?}", e.row());
		let text = e.text();
		prop_assert_eq!(parse(&text), Ok(t), "text {:?}", text);
	}

	#[test]
	fn displayed_floats_parse_back_close(x in prop::num::f64::NORMAL | prop::num::f64::ZERO) {
		for digits in [6u8, 12] {
			let s = DisplaySettings { digits: nspire_math::format::DisplayDigits::FloatN(digits), ..DisplaySettings::default() };
			let shown = to_linear(&format_float(x, &s));
			let node = parse(&shown).expect("displayed number parses");
			let value = match &node {
				MathNode::Number(Number::Float(d)) => d.to_f64(),
				MathNode::Prefix { op: PrefixOp::Neg, arg } => match arg.as_ref() {
					MathNode::Number(Number::Float(d)) => -d.to_f64(),
					other => panic!("{other:?}"),
				},
				other => panic!("{other:?}"),
			};
			// Float n keeps n significant digits, and n decimal places below 1.
			let n = i32::from(digits);
			let tolerance = (10f64.powi(1 - n) * x.abs()).max(10f64.powi(-n));
			prop_assert!((value - x).abs() <= tolerance, "{} shown as {} = {}", x, shown, value);
		}
	}
}

/// TI-flavoured random text: the characters and words the lexer and parser care about.
fn ti_text() -> impl Strategy<Value = String> {
	let atoms = prop::sample::select(vec![
		"x", "2", "3.5", ".5", "1E5", "0h1F", "0b101", "(", ")", "[", "]", "{", "}", ",", ":", "\n", "\r:", "+", "-",
		"\u{2212}", "*", "/", "^", ".^", " ", "=", "≠", "<=", "→", "▶", "|", "!", "%", "°", "'", "\"", "\"s\"", "_",
		"_m", "@i", "@e", "@t", "@r", "π", "√(", "∫(", "Σ(", "d(", "and", " or ", "not ", "Define ", "f(x)=", "Func",
		"EndFunc", "Prgm", "EndPrgm", "DelVar ", "©", "∠", "#", "θ", "\u{F000}", "\u{F02F}", "\u{F005}", "30°15'",
		"10\"", ":=", "?", "&", "⇒", "±", "y'",
	]);
	prop::collection::vec(atoms, 0..24).prop_map(|v| v.concat())
}

struct Mono;

impl FontMetrics for Mono {
	fn measure(&self, text: &str, _style: TextStyle, size: f64) -> TextExtent {
		TextExtent {
			width: text.chars().count() as f64 * 0.6 * size,
			ascent: 0.75 * size,
			descent: 0.25 * size,
		}
	}
}

/// The longest answer of the engine, on a stack like that of the window's thread.
#[test]
fn a_sum_of_4000_terms_is_shown_and_edited() {
	let run = || {
		let term = parse("12345*a^3*b^12").unwrap();
		let sum = (1..4000).fold(term.clone(), |sum, _| {
			MathNode::binary(BinaryOp::Add, sum, term.clone())
		});
		assert!(sum == sum.clone());
		assert!(layout(&sum, &Mono, 12.0).width.is_finite());
		let e = Editor::from_node(&sum);
		assert!(layout_edit(e.row(), &Mono, 12.0).width.is_finite());
		let _ = e.node();
		assert_eq!(to_linear(&sum).matches('+').count(), 3999);
		let _ = r2d::from_xml(&r2d::to_r2dtotree(&sum));
	};
	let thread = std::thread::Builder::new().stack_size(8 << 20).spawn(run).unwrap();
	thread.join().expect("no stack overflow");
}

fn exercise(text: &str) {
	// The editor reads any paste; its rows lay out and read back.
	let mut e = Editor::from_text(text);
	let _ = e.node();
	assert!(layout_edit(e.row(), &Mono, 12.0).width.is_finite());
	while e.left(false) {}
	while e.backspace() || e.delete() {}
	let Ok(node) = parse(text) else { return };
	let s = DisplaySettings::default();
	let _ = to_linear(&node);
	let _ = to_linear_with(&node, &plain());
	let _ = r2d::from_xml(&r2d::to_r2dtotree(&node));
	let _ = format_result(&node, &s);
	let _ = format_full(&node, &s);
	let _ = evaluate(&node, &NoEnvironment, &s);
	let _ = compile(&node, "x", &NoEnvironment, s.angle);
	let l = layout(&node, &Mono, 12.0);
	assert!(l.width.is_finite() && l.ascent.is_finite() && l.descent.is_finite());
}

proptest! {
	#![proptest_config(ProptestConfig::with_cases(3000))]

	#[test]
	fn nothing_panics_on_ti_text(text in ti_text()) {
		exercise(&text);
	}

	#[test]
	fn nothing_panics_on_any_text(text in any::<String>()) {
		exercise(&text);
	}

	#[test]
	fn r2d_decoder_never_panics(xml in "<node name=\"0el\">(<leaf name=\"0(text|paren)\"( data=\"[0-9]{1,3}\")?>[ -~√π]{0,6}</leaf>|<node name=\"0(fraction|power|sqrt|list|matrix|mlstatement|prgm)\">[ -~]{0,4}(<node name=\"0el\"><leaf name=\"0text\">[ -~]{0,5}</leaf></node>){0,3}[ -~]{0,3}</node>){0,6}</node>") {
		let _ = r2d::from_xml(&xml);
		let _ = r2d::math_boxes(&xml);
	}
}
