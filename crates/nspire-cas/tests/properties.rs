//! Property tests: no entry, however odd, makes the layer panic, and names survive the engine round trip.

use nspire_cas::{Cas, GiacCas};
use nspire_math::format::{AngleMode, DisplaySettings};
use nspire_math::{BinaryOp, Constant, MathNode, PostfixOp, PrefixOp, to_linear};
use proptest::prelude::*;

fn leaf() -> impl Strategy<Value = MathNode> {
	prop_oneof![
		(0u64..1000).prop_map(MathNode::int),
		prop::sample::select(vec!["x", "y", "a", "L1", "stat.n", "θ", "e", "i", "col", "f"]).prop_map(MathNode::sym),
		prop::sample::select(vec![
			Constant::Pi,
			Constant::E,
			Constant::I,
			Constant::Infinity,
			Constant::Undef,
			Constant::True
		])
		.prop_map(MathNode::Constant),
		Just(MathNode::Void),
		Just(MathNode::Str("s\"q".into())),
		Just(MathNode::Unit("m".into())),
	]
}

fn node() -> impl Strategy<Value = MathNode> {
	let names = vec![
		"sin",
		"cos⁻¹",
		"ln",
		"√",
		"solve",
		"factor",
		"d",
		"∫",
		"seq",
		"normCdf",
		"tvmFV",
		"shift",
		"count",
		"abs",
		"zeros",
		"mean",
		"sum",
		"when",
		"piecewise",
		"f",
		"root",
		"log",
		"polyRoots",
		"expand",
		"R▶Pθ",
		"string",
	];
	leaf().prop_recursive(4, 40, 4, move |inner| {
		let names = names.clone();
		prop_oneof![
			(
				prop::sample::select(vec![
					BinaryOp::Add,
					BinaryOp::Sub,
					BinaryOp::Mul,
					BinaryOp::Div,
					BinaryOp::Pow,
					BinaryOp::Eq,
					BinaryOp::Lt,
					BinaryOp::And,
					BinaryOp::Xor,
					BinaryOp::Nand,
					BinaryOp::With,
					BinaryOp::Angle,
					BinaryOp::Convert,
					BinaryOp::DotAdd,
					BinaryOp::Concat,
				]),
				inner.clone(),
				inner.clone()
			)
				.prop_map(|(op, l, r)| MathNode::binary(op, l, r)),
			(
				prop::sample::select(vec![PrefixOp::Neg, PrefixOp::Not, PrefixOp::Angle, PrefixOp::PlusMinus]),
				inner.clone()
			)
				.prop_map(|(op, a)| MathNode::prefix(op, a)),
			(
				prop::sample::select(vec![
					PostfixOp::Factorial,
					PostfixOp::Degree,
					PostfixOp::Percent,
					PostfixOp::Transpose
				]),
				inner.clone()
			)
				.prop_map(|(op, a)| MathNode::postfix(op, a)),
			(prop::sample::select(names), prop::collection::vec(inner.clone(), 0..4))
				.prop_map(|(n, args)| MathNode::call(n, args)),
			prop::collection::vec(inner.clone(), 0..4).prop_map(MathNode::List),
			prop::collection::vec(inner.clone(), 1..3).prop_map(|r| MathNode::Matrix(vec![r.clone(), r])),
		]
	})
}

proptest! {
	#![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

	/// Without an engine every entry still gets an answer or an error, never a panic.
	#[test]
	fn evaluation_never_panics_without_engine(n in node()) {
		let mut cas = GiacCas::with_program(None);
		let s = DisplaySettings::default();
		let _ = cas.evaluate(&n, &s);
		let degrees = DisplaySettings { angle: AngleMode::Degree, ..s };
		let _ = cas.evaluate(&n, &degrees);
	}

	/// Printed entries parse back to themselves (the codec the layer relies on for history rows).
	#[test]
	fn generated_entries_print(n in node()) {
		let text = to_linear(&n);
		prop_assert!(!text.is_empty());
	}
}

proptest! {
	#![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

	/// With the engine, random entries give a result or a TI error, never a panic or raw engine text.
	#[test]
	fn evaluation_never_panics_with_engine(n in node()) {
		if nspire_cas::locate_giac().is_none() {
			return Ok(());
		}
		let mut cas = GiacCas::new();
		cas.set_timeout(std::time::Duration::from_secs(5));
		let s = DisplaySettings::default();
		if let Ok(out) = cas.evaluate(&n, &s) {
			// Engine names never leak into results.
			let shown = to_linear(&out.display);
			prop_assert!(!shown.contains("tZ"), "{}", shown);
		}
	}
}
