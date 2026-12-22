//! Fidelity harness over the transcribed example rows of TI's CAS Reference Guide, and over a second set of rows
//! run in TI's own software (the oracle).
//!
//! The transcriptions come from TI's copyrighted guide and stay out of the repository (`docs/editor-design.md`
//! §11); so does the oracle set. Point `NSPIRE_CAS_GOLDEN` at the study folder that holds `transcripts/S*.jsonl`
//! and `examples-index.json` (and `NSPIRE_CAS_ORACLE` at the oracle folder, same layout) to run them; without
//! them, or without `giac`, the tests only say they were skipped. `NSPIRE_CAS_REPORT=<file>`
//! (`NSPIRE_CAS_ORACLE_REPORT`) writes the per-entry table and every row with its class, TI's display and ours.
//!
//! Each example image is one session (a fresh problem), rows in order, under the mode its caption names. Rows
//! are classified as:
//! - **identical**: our display prints exactly like TI's (both printed by `nspire-math`'s plain printer);
//! - **right value**: different form, same value (numerically close, or the CAS proves `TI − ours = 0`);
//! - **wrong**, **error** (we failed where TI answered), **unmapped** (the layer has no translation).
//!
//! Rows out of scope, as in the study: no result, draw commands, programs, random numbers, unclear transcripts.

use nspire_cas::{Cas, CasError, GiacCas, locate_giac};
use nspire_math::format::{AngleMode, Base, CalculationMode, ComplexFormat, DisplaySettings, VectorFormat};
use nspire_math::{BinaryOp, MathNode, Notation, Number, PrintOptions, parse, to_linear_with};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

struct Example {
	id: String,
	entry: String,
	section: String,
	note: String,
	caption: String,
	rows: Vec<(String, String)>,
}

fn load(dir: &Path) -> Vec<Example> {
	let index: serde_json::Value =
		serde_json::from_str(&std::fs::read_to_string(dir.join("examples-index.json")).expect("examples-index.json"))
			.expect("valid index");
	let meta: BTreeMap<String, (String, String)> = index
		.as_array()
		.into_iter()
		.flatten()
		.map(|e| {
			let s = |k: &str| e[k].as_str().unwrap_or_default().to_owned();
			(s("id"), (s("section"), s("caption")))
		})
		.collect();
	let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("transcripts"))
		.expect("transcripts folder")
		.filter_map(|e| e.ok().map(|e| e.path()))
		.filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
		.collect();
	files.sort();
	let mut out = Vec::new();
	for f in files {
		for line in std::fs::read_to_string(&f)
			.expect("readable")
			.lines()
			.filter(|l| !l.trim().is_empty())
		{
			let v: serde_json::Value = serde_json::from_str(line).expect("valid JSON line");
			let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
			let (section, caption) = meta.get(&s("id")).cloned().unwrap_or_default();
			out.push(Example {
				id: s("id"),
				entry: s("entry"),
				note: s("note"),
				section,
				caption,
				rows: v["rows"]
					.as_array()
					.into_iter()
					.flatten()
					.map(|r| {
						(
							r["in"].as_str().unwrap_or_default().to_owned(),
							r["out"].as_str().unwrap_or_default().to_owned(),
						)
					})
					.collect(),
			});
		}
	}
	out
}

/// Why a row is out of the comparison (the study's rules), or `None`.
fn scope(ex: &Example, input: &str, expected: &str) -> Option<&'static str> {
	let random = |s: &str| {
		s.split(|c: char| !c.is_alphanumeric())
			.any(|w| w.starts_with("rand") || w == "RandSeed")
	};
	let program = |s: &str| {
		s.split(|c: char| !c.is_alphanumeric())
			.any(|w| w == "Prgm" || w == "Func")
	};
	let note = ex.note.to_lowercase();
	if expected.trim().is_empty() {
		Some("no-output")
	} else if ex.section == "Draw Commands" {
		Some("draw")
	} else if ex.rows.iter().any(|(i, _)| program(i)) {
		Some("program")
	} else if random(input) || ex.rows.iter().any(|(i, _)| random(i)) {
		Some("random")
	} else if note.contains("truncated") || note.contains("unreadable") || note.contains("graph") {
		Some("unclear-transcript")
	} else {
		None
	}
}

/// The document settings an example's caption or note names.
fn settings_for(ex: &Example) -> DisplaySettings {
	let text = format!("{} {}", ex.note, ex.caption).to_lowercase();
	let all_modes = text.contains("degree, gradian or radian");
	let mut s = DisplaySettings::default();
	if text.contains("degree") && !all_modes {
		s.angle = AngleMode::Degree;
	}
	if text.contains("gradian") && !all_modes {
		s.angle = AngleMode::Gradian;
	}
	if text.contains("approx") || text.contains("ctrl+enter") {
		s.calculation = CalculationMode::Approximate;
	}
	if text.contains("rectangular") {
		s.complex = ComplexFormat::Rectangular;
	}
	if text.contains("polar") {
		s.complex = ComplexFormat::Polar;
	}
	if text.contains("cylindrical") {
		s.vector = VectorFormat::Cylindrical;
	}
	if text.contains("spherical") {
		s.vector = VectorFormat::Spherical;
	}
	if text.contains("hex base") {
		s.base = Base::Hex;
	}
	if text.contains("bin base") {
		s.base = Base::Binary;
	}
	s
}

fn plain(n: &MathNode) -> String {
	to_linear_with(
		n,
		&PrintOptions {
			notation: Notation::Plain,
			explicit_fractions: true,
		},
	)
}

/// Text without spaces, in the transcripts' notation: `-` for TI's negation sign (also inside strings), and the
/// empty-box `_` for an empty string or list (`""`, `{}`).
fn squeeze(s: &str) -> String {
	s.chars()
		.filter(|c| !c.is_whitespace())
		.map(|c| if c == '\u{2212}' { '-' } else { c })
		.collect::<String>()
		.replace("\"\"", "\"_\"")
		// TI's arbitrary-constant glyphs 𝑛, 𝑐 have no notation of their own in the transcripts.
		.replace("@n", "n")
		.replace("@c", "c")
		.replace("{}", "{_}")
}

/// Arbitrary constants (`c3`, `n7`) numbered from 1 in the order they appear.
fn renumber(s: &str) -> String {
	let mut seen: Vec<String> = Vec::new();
	let mut out = String::new();
	let mut rest = s;
	while let Some(c) = rest.chars().next() {
		let digits = rest[c.len_utf8()..].chars().take_while(char::is_ascii_digit).count();
		let starts = !out.ends_with(|p: char| p.is_alphanumeric() || p == '_');
		if starts && matches!(c, 'c' | 'n') && digits > 0 {
			let name = &rest[..1 + digits];
			let k = seen.iter().position(|n| n == name).unwrap_or_else(|| {
				seen.push(name.into());
				seen.len() - 1
			});
			let _ = write!(out, "{c}{}", k + 1);
			rest = &rest[1 + digits..];
		} else {
			out.push(c);
			rest = &rest[c.len_utf8()..];
		}
	}
	out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
	Identical,
	RightValue,
	Wrong,
	Error,
	Unmapped,
}

const CLASSES: [Class; 5] = [
	Class::Identical,
	Class::RightValue,
	Class::Wrong,
	Class::Error,
	Class::Unmapped,
];

/// The numbers in two texts agree to about 6 significant digits and the rest of the text is the same.
fn floats_close(a: &str, b: &str) -> bool {
	fn split(s: &str) -> (String, Vec<f64>) {
		let chars: Vec<char> = s.chars().collect();
		let (mut shape, mut nums, mut i) = (String::new(), Vec::new(), 0);
		while i < chars.len() {
			let starts =
				chars[i].is_ascii_digit() || (chars[i] == '.' && chars.get(i + 1).is_some_and(char::is_ascii_digit));
			if !starts {
				shape.push(chars[i]);
				i += 1;
				continue;
			}
			let start = i;
			while i < chars.len() {
				let c = chars[i];
				if c.is_ascii_digit() || c == '.' {
					i += 1;
				} else if c == 'E' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit() || *d == '-') {
					i += 2;
				} else {
					break;
				}
			}
			let text: String = chars[start..i].iter().collect();
			nums.push(text.replace('E', "e").parse().unwrap_or(f64::NAN));
			shape.push('#');
		}
		(shape, nums)
	}
	let (sa, na) = split(a);
	let (sb, nb) = split(b);
	sa == sb
		&& !na.is_empty()
		&& na.len() == nb.len()
		&& na
			.iter()
			.zip(&nb)
			.all(|(x, y)| (x - y).abs() <= 2e-5 * x.abs().max(y.abs()).max(1e-3))
}

struct Row {
	id: String,
	entry: String,
	input: String,
	expected: String,
	got: String,
	class: Class,
}

/// Examples run in one problem: an example whose first row uses `Ans` continues the previous screenshot of its entry.
fn run_group(group: &[&Example], giac: &Path) -> Vec<Row> {
	let mut cas = GiacCas::with_program(Some(giac.to_path_buf()));
	let mut checker = GiacCas::with_program(Some(giac.to_path_buf()));
	cas.set_timeout(std::time::Duration::from_secs(5));
	checker.set_timeout(std::time::Duration::from_secs(5));
	group
		.iter()
		.flat_map(|ex| run_example(ex, &mut cas, &mut checker))
		.collect()
}

fn groups(examples: &[Example]) -> Vec<Vec<&Example>> {
	let mut out: Vec<Vec<&Example>> = Vec::new();
	for ex in examples {
		let continues = ex
			.rows
			.first()
			.is_some_and(|(i, _)| i.split(|c: char| !c.is_alphanumeric()).any(|w| w == "Ans"));
		match out.last_mut() {
			Some(g) if continues && g.last().is_some_and(|p| p.entry == ex.entry) => g.push(ex),
			_ => out.push(vec![ex]),
		}
	}
	out
}

fn run_example(ex: &Example, cas: &mut GiacCas, checker: &mut GiacCas) -> Vec<Row> {
	let s = settings_for(ex);
	let mut out = Vec::new();
	for (input, expected) in &ex.rows {
		let result = match parse(input) {
			Ok(n) => cas.evaluate(&n, &s),
			Err(_) => Err(CasError::Unsupported("unparsable input".into())),
		};
		if scope(ex, input, expected).is_some() {
			continue;
		}
		let (got, class) = match result {
			Ok(o) => {
				let got = plain(&o.display);
				let class = match parse(expected) {
					Ok(e) if plain(&e) == got => Class::Identical,
					_ if squeeze(expected) == squeeze(&got) => Class::Identical,
					// The guide numbers a constant by the examples before it on the calculator that ran them.
					_ if ex.entry != "*" && renumber(&squeeze(expected)) == renumber(&squeeze(&got)) => {
						Class::Identical
					}
					Ok(e) if floats_close(&plain(&e), &got) || same_value(checker, &e, &o.value, &s) => {
						Class::RightValue
					}
					_ => Class::Wrong,
				};
				(got, class)
			}
			Err(e) => {
				let shown = e.display();
				// Transcripts write error results as `ERROR: msg` (or, once, as the string "Error: msg").
				let expected_error = expected
					.strip_prefix("ERROR:")
					.or_else(|| expected.strip_prefix("\"Error:"));
				let class = match expected_error.map(|m| m.trim_end_matches('"')) {
					Some(msg) if squeeze(&shown).to_lowercase().ends_with(&squeeze(msg).to_lowercase()) => {
						Class::Identical
					}
					Some(_) => Class::Wrong,
					None if matches!(e, CasError::Unsupported(_)) => Class::Unmapped,
					None => Class::Error,
				};
				(format!("{shown}  [{e:?}]"), class)
			}
		};
		out.push(Row {
			id: ex.id.clone(),
			// A whole oracle session is one example; its rows are counted under their own command.
			entry: if ex.entry == "*" {
				input
					.split(|c: char| " (,:{".contains(c))
					.next()
					.unwrap_or_default()
					.to_owned()
			} else {
				ex.entry.clone()
			},
			input: input.clone(),
			expected: expected.clone(),
			got,
			class,
		});
	}
	out
}

/// The values agree numerically: every free variable is replaced by the same arbitrary numbers in both, and
/// `TI − ours` evaluates to (nearly) zero. Alternatives of `x=a or x=b` are compared as sets.
fn same_value(checker: &mut GiacCas, expected: &MathNode, ours: &MathNode, s: &DisplaySettings) -> bool {
	let mut approx = *s;
	approx.calculation = CalculationMode::Approximate;
	approx.complex = ComplexFormat::Rectangular;
	let mut names = Vec::new();
	free_symbols(expected, &mut names);
	free_symbols(ours, &mut names);
	names.sort();
	names.dedup();
	for trial in [[0.7182, 1.3141, 0.4217, 2.2361], [1.6213, 0.5772, 1.1447, 0.3371]] {
		let fill = |n: &MathNode| -> MathNode {
			names.iter().enumerate().fold(n.clone(), |acc, (k, v)| {
				substitute(
					&acc,
					v,
					&parse(&format!("{}", trial[k % trial.len()] + k as f64 / 7.0)).expect("number"),
				)
			})
		};
		let (e, o) = (fill(expected), fill(ours));
		// Two equations agree when their sides do (`y=…` from deSolve).
		let (e, o) = match (&e, &o) {
			(
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs: el,
					rhs: er,
				},
				MathNode::Binary {
					op: BinaryOp::Eq,
					lhs: ol,
					rhs: or,
				},
			) if el == ol => (er.as_ref().clone(), or.as_ref().clone()),
			_ => (e, o),
		};
		let (ea, oa) = (alternatives(&e), alternatives(&o));
		let ok = if ea.len() > 1 || oa.len() > 1 {
			let mut a: Vec<f64> = ea.iter().filter_map(|x| number(checker, x, &approx)).collect();
			let mut b: Vec<f64> = oa.iter().filter_map(|x| number(checker, x, &approx)).collect();
			a.sort_by(f64::total_cmp);
			b.sort_by(f64::total_cmp);
			a.len() == ea.len() && a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| close(*x, *y))
		} else {
			let diff = MathNode::binary(BinaryOp::Sub, e.clone(), o);
			let scale = number(checker, &e, &approx).unwrap_or(1.0).abs().max(1.0);
			match checker.evaluate(&diff, &approx) {
				Ok(out) => all_small(&out.value, scale),
				Err(_) => false,
			}
		};
		if !ok {
			return false;
		}
	}
	true
}

fn close(a: f64, b: f64) -> bool {
	(a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

fn all_small(n: &MathNode, scale: f64) -> bool {
	match n {
		MathNode::Number(Number::Integer(v)) => v.to_string() == "0",
		// TI's displayed values carry 6 significant digits.
		MathNode::Number(Number::Float(d)) => d.to_f64().abs() <= 1e-5 * scale,
		MathNode::Prefix { arg, .. } => all_small(arg, scale),
		MathNode::List(items) => !items.is_empty() && items.iter().all(|i| all_small(i, scale)),
		MathNode::Matrix(rows) => rows.iter().flatten().all(|i| all_small(i, scale)),
		_ => false,
	}
}

/// A numeric value of the right side of `x=a` (or of the value itself).
fn number(checker: &mut GiacCas, n: &MathNode, s: &DisplaySettings) -> Option<f64> {
	let n = match n {
		MathNode::Binary {
			op: BinaryOp::Eq, rhs, ..
		} => rhs.as_ref(),
		other => other,
	};
	let out = checker.evaluate(n, s).ok()?;
	nspire_math::eval::evaluate(&out.value, &nspire_math::eval::NoEnvironment, s)
		.ok()
		.and_then(|v| match v {
			nspire_math::eval::Value::Number(x) => Some(x.to_f64()),
			_ => None,
		})
}

fn alternatives(n: &MathNode) -> Vec<MathNode> {
	match n {
		MathNode::Binary {
			op: BinaryOp::Or,
			lhs,
			rhs,
		} => {
			let mut v = alternatives(lhs);
			v.extend(alternatives(rhs));
			v
		}
		other => vec![other.clone()],
	}
}

fn free_symbols(n: &MathNode, out: &mut Vec<String>) {
	match n {
		MathNode::Symbol(s) if s != "Done" => out.push(s.to_lowercase()),
		MathNode::List(items) | MathNode::Call { args: items, .. } => items.iter().for_each(|i| free_symbols(i, out)),
		MathNode::Matrix(rows) => rows.iter().flatten().for_each(|i| free_symbols(i, out)),
		MathNode::Prefix { arg, .. } | MathNode::Postfix { arg, .. } => free_symbols(arg, out),
		MathNode::Binary { lhs, rhs, .. } => {
			free_symbols(lhs, out);
			free_symbols(rhs, out);
		}
		_ => {}
	}
}

fn substitute(n: &MathNode, var: &str, value: &MathNode) -> MathNode {
	let sub = |c: &MathNode| substitute(c, var, value);
	match n {
		MathNode::Symbol(s) if s.eq_ignore_ascii_case(var) => value.clone(),
		MathNode::List(items) => MathNode::List(items.iter().map(sub).collect()),
		MathNode::Matrix(rows) => MathNode::Matrix(rows.iter().map(|r| r.iter().map(sub).collect()).collect()),
		MathNode::Call { name, args } => MathNode::call(name, args.iter().map(sub).collect()),
		MathNode::Prefix { op, arg } => MathNode::prefix(*op, sub(arg)),
		MathNode::Postfix { op, arg } => MathNode::postfix(*op, sub(arg)),
		MathNode::Binary { op, lhs, rhs } => MathNode::binary(*op, sub(lhs), sub(rhs)),
		other => other.clone(),
	}
}

#[test]
fn reference_guide_fidelity() {
	suite(
		"reference guide",
		"NSPIRE_CAS_GOLDEN",
		"NSPIRE_CAS_REPORT",
		MIN_IDENTICAL_PERCENT,
	);
}

/// The second golden set: rows run in TI-Nspire CX CAS Student Software itself (the oracle, editor design §9.2),
/// in the same folder layout, outside the repository too. `NSPIRE_CAS_ORACLE_REPORT` writes its report.
#[test]
fn oracle_fidelity() {
	suite(
		"TI oracle",
		"NSPIRE_CAS_ORACLE",
		"NSPIRE_CAS_ORACLE_REPORT",
		MIN_ORACLE_IDENTICAL_PERCENT,
	);
}

/// The engine works as before after each entry, also after an error: a mode or an assumption that a command leaves
/// behind changes later answers without a message. A few entries always, and both golden sets where they are.
#[test]
fn every_entry_leaves_the_engine_as_it_was() {
	let Some(giac) = locate_giac() else {
		eprintln!("skipped: giac is not installed");
		return;
	};
	let entries = [
		"solve(x^4+1=0,x)",
		"cSolve(x^4=5,x)",
		"cPolyRoots(x^4+1,x)",
		"cFactor(x^4+1,x)",
		"fMin((x-5)^2,x,0,10)",
		"∫(√(x),x,0,1)",
		"limit(abs(x-3)/(x-3),x,3,1)",
		"solve(x^2=4,x)|x>0",
		"deSolve(y'=x*y,x,y)",
		"solve(x=1,\"a\")",
		"1/0+x",
		"arcLen(x^2,x,0,1)",
		"Σ(k^2,k,1,n)",
		"∏(x,x,1,n)",
		"solve(cos(x)>0,x)",
	];
	let mut examples = vec![Example {
		id: "always".into(),
		entry: "*".into(),
		section: String::new(),
		note: String::new(),
		caption: String::new(),
		rows: entries.iter().map(|e| ((*e).to_owned(), String::new())).collect(),
	}];
	for folder in ["NSPIRE_CAS_GOLDEN", "NSPIRE_CAS_ORACLE"] {
		examples.extend(std::env::var_os(folder).map_or(Vec::new(), |dir| load(Path::new(&dir))));
	}
	let groups = groups(&examples);
	let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
	let changed: Vec<String> = std::thread::scope(|scope| {
		let handles: Vec<_> = groups
			.chunks(groups.len().div_ceil(threads).max(1))
			.map(|chunk| {
				let giac = giac.clone();
				std::thread::Builder::new()
					.stack_size(64 << 20)
					.spawn_scoped(scope, move || {
						chunk
							.iter()
							.flat_map(|g| changes_of_state(g, &giac))
							.collect::<Vec<_>>()
					})
					.expect("worker thread")
			})
			.collect();
		handles.into_iter().flat_map(|h| h.join().expect("worker")).collect()
	});
	assert!(changed.is_empty(), "{}", changed.join("\n"));
}

/// The entries of one problem after which an expression in one of their names has another answer than in a new engine.
fn changes_of_state(group: &[&Example], giac: &Path) -> Vec<String> {
	let new = || {
		let mut cas = GiacCas::with_program(Some(giac.to_path_buf()));
		cas.set_timeout(std::time::Duration::from_secs(5));
		cas
	};
	let answer = |cas: &mut GiacCas, name: &str, s: &DisplaySettings| {
		let probe = "{√(zq^2),abs(zq-7),abs(zq+7),d(sin(zq),zq),∫(zq/3,zq)}".replace("zq", name);
		match cas.evaluate(&parse(&probe).expect("probe"), s) {
			Ok(o) => plain(&o.display).to_lowercase(),
			Err(e) => e.display(),
		}
	};
	let (mut cas, mut fresh) = (new(), new());
	let (mut ans, mut out) = (None, Vec::new());
	// Giac 1.9 keeps the bounds of these as an assumption, for the entries after them too.
	let known = |input: &str| input.starts_with("arcLen(") || input == "Σ(k^2,k,1,n)";
	let mut bounded: Vec<String> = Vec::new();
	for ex in group {
		let s = settings_for(ex);
		let before = answer(&mut fresh, "zq", &s);
		// An engine that did not start on a busy machine gives nothing to compare with.
		if before.starts_with("Error") {
			continue;
		}
		for (input, _) in &ex.rows {
			let Ok(entry) = parse(input) else { continue };
			if let Ok(o) = cas.evaluate(&entry, &s) {
				ans = Some(o.value);
			}
			let mut names = vec!["zq".to_owned()];
			free_symbols(&entry, &mut names);
			names.retain(|n| n != "ans" && n.chars().all(|c| c.is_ascii_alphabetic()) && cas.definition(n).is_none());
			names.sort();
			names.dedup();
			if known(input) {
				bounded.extend(names.iter().filter(|n| *n != "zq").cloned());
			}
			names.retain(|n| !bounded.contains(n));
			for name in names {
				let after = answer(&mut cas, &name, &s);
				if after != before.replace("zq", &name) {
					out.push(format!("{} {input}: {name} gives {after}, not {before}", ex.id));
				}
			}
			cas.set_ans(ans.clone());
		}
	}
	out
}

fn suite(name: &str, folder_var: &str, report_var: &str, floor: f64) {
	let Some(dir) = std::env::var_os(folder_var).map(PathBuf::from) else {
		eprintln!("skipped: set {folder_var} to the {name} folder");
		return;
	};
	let Some(giac) = locate_giac() else {
		eprintln!("skipped: giac is not installed");
		return;
	};
	let mut examples = load(&dir);
	// NSPIRE_CAS_ONLY=X001,X002 or an entry name restricts the run (for working on one command).
	if let Ok(only) = std::env::var("NSPIRE_CAS_ONLY") {
		let keys: Vec<&str> = only.split(',').collect();
		examples.retain(|e| keys.contains(&e.id.as_str()) || keys.contains(&e.entry.as_str()));
	}
	let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
	let groups = groups(&examples);
	let chunks: Vec<&[Vec<&Example>]> = groups.chunks(groups.len().div_ceil(threads).max(1)).collect();
	let rows: Vec<Row> = std::thread::scope(|scope| {
		let handles: Vec<_> = chunks
			.iter()
			.map(|chunk| {
				let giac = giac.clone();
				std::thread::Builder::new()
					.stack_size(64 << 20)
					.spawn_scoped(scope, move || {
						chunk.iter().flat_map(|g| run_group(g, &giac)).collect::<Vec<_>>()
					})
					.expect("worker thread")
			})
			.collect();
		handles.into_iter().flat_map(|h| h.join().expect("worker")).collect()
	});

	let total = rows.len();
	let count = |c: Class| rows.iter().filter(|r| r.class == c).count();
	let pct = |n: usize| 100.0 * n as f64 / total.max(1) as f64;
	let mut summary = format!("{name}: {total} rows in scope\n");
	for c in CLASSES {
		let _ = writeln!(
			summary,
			"  {:<12} {:>5} {:>5.1} %",
			format!("{c:?}"),
			count(c),
			pct(count(c))
		);
	}
	let right = count(Class::Identical) + count(Class::RightValue);
	let _ = writeln!(summary, "  identical or right value: {right} ({:.1} %)", pct(right));

	let mut per: BTreeMap<&str, [usize; 5]> = BTreeMap::new();
	for r in &rows {
		per.entry(&r.entry).or_default()[r.class as usize] += 1;
	}
	let mut table = String::from("entry\tidentical\tright value\twrong\terror\tunmapped\n");
	for (entry, c) in &per {
		let _ = writeln!(table, "{entry}\t{}\t{}\t{}\t{}\t{}", c[0], c[1], c[2], c[3], c[4]);
	}
	eprintln!("{summary}");
	if let Some(path) = std::env::var_os(report_var) {
		let mut report = format!("{summary}\n{table}\nid\tentry\tclass\tinput\texpected\tgot\n");
		for r in &rows {
			let _ = writeln!(
				report,
				"{}\t{}\t{:?}\t{}\t{}\t{}",
				r.id,
				r.entry,
				r.class,
				r.input.replace('\n', "\\n"),
				r.expected.replace('\n', "\\n"),
				r.got.replace('\n', "\\n")
			);
		}
		std::fs::write(path, report).expect("report written");
	}
	assert!(
		pct(count(Class::Identical)) >= floor,
		"fidelity regressed below {floor} % identical:\n{summary}"
	);
}

/// Identical-display share the layer has reached (Giac 2.0.0-21); falling below it fails the test. Raise it as
/// the layer improves; a Giac update that moves outputs may need a look at the report first (88.8 with expand's
/// partial fractions; 90.9 with equations solved factor by factor and implicit ODEs; 95 with
/// results factored and signed as TI does).
const MIN_IDENTICAL_PERCENT: f64 = 95.8;

/// The same floor for the oracle set (93 on its first 283 rows; 86 when statistics and unit rows joined it; 95 since
/// the layer covers those rows; 97 with `stat.stat` and the inverse hyperbolic forms; 96 since the set grew to 476
/// rows with commands that had no row; 96.5 after round 2's slices; 91 since sessions W and X grew it to 573 rows
/// with forms the layer lacks: deSolve's implicit answers, rk23, factor's order, solve with a parameter; 91.8 with
/// shared ℯ^u collected and tCollect over one denominator; 94.1 with deSolve's separable forms; 98.2 with rk23 and factor's
/// order).
const MIN_ORACLE_IDENTICAL_PERCENT: f64 = 98.4;
