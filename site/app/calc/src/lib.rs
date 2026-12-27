//! The Calculator of Nspire Desktop in a web worker: entries run as in the program, and Giac answers in a WebAssembly
//! module of its own through `askGiac`, a function of `../worker.js`.

use std::cell::RefCell;
use std::path::PathBuf;

use nspire_basic::{Io, NoIo, output_lines, output_tree, run_entry};
use nspire_cas::{Cas, Definition, GiacCas, error::WARNINGS};
use nspire_math::chars::to_unicode;
use nspire_math::eval::{Environment, NoEnvironment, Num, UserFunction, Value, compile, evaluate as number};
use nspire_math::format::{CalculationMode, DisplaySettings};
use nspire_math::mathml::to_mathml;
use nspire_math::{MathNode, parse, to_linear};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
	#[wasm_bindgen(js_name = askGiac)]
	fn ask_giac(line: &str) -> String;
	#[wasm_bindgen(js_namespace = Date)]
	fn now() -> f64;
}

struct Problem {
	cas: GiacCas,
	ans: Option<MathNode>,
}

thread_local! {
	static PROBLEM: RefCell<Problem> = {
		nspire_math::clock::set(|| now());
		nspire_cas::set_giac(|line| ask_giac(line));
		let cas = GiacCas::with_program(Some(PathBuf::from("giac")));
		RefCell::new(Problem { cas, ans: None })
	};
}

/// The lines that a program shows. The page has no dialogs: `Request` is cancelled.
#[derive(Default)]
struct Page(nspire_basic::Shown);

impl Io for Page {
	fn disp(&mut self, values: &[MathNode]) {
		self.0.push(values);
	}

	fn disp_at(&mut self, line: usize, values: &[MathNode]) {
		self.0.set(line, values);
	}

	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		None
	}

	fn text(&mut self, prompt: &str) {
		self.0.push_echo(&[prompt.to_owned()]);
	}
}

/// The answer to an entry.
#[wasm_bindgen(getter_with_clone)]
#[derive(Default)]
pub struct Answer {
	pub ok: bool,
	pub linear: String,
	pub mathml: String,
	pub warnings: Vec<String>,
	pub error: String,
	/// What `Disp` and `Text` showed.
	pub output: Vec<String>,
}

/// `modes`: pairs of a mode and its value, as in `setMode`.
fn settings(modes: &[u8]) -> DisplaySettings {
	let mut s = DisplaySettings::default();
	for pair in modes.chunks_exact(2) {
		s.set_mode(pair[0], pair[1]);
	}
	s
}

fn shown(n: &MathNode) -> String {
	to_unicode(&to_linear(n))
}

/// Loads the prelude into Giac: the worker keeps that state for a new start.
#[wasm_bindgen]
pub fn prepare() {
	let entry = MathNode::call("expand", vec![MathNode::sym("x")]);
	PROBLEM.with_borrow_mut(|p| drop(p.cas.evaluate(&entry, &DisplaySettings::default())));
}

/// Runs an entry.
#[wasm_bindgen]
pub fn evaluate(text: &str, modes: &[u8]) -> Answer {
	let s = settings(modes);
	let entry = match parse(text) {
		Ok(n) => n,
		Err(e) => {
			return Answer {
				error: format!("Error: {e}"),
				..Answer::default()
			};
		}
	};
	PROBLEM.with_borrow_mut(|p| {
		let mut page = Page::default();
		p.cas.set_ans(p.ans.clone());
		p.cas.show_warnings(true);
		let result = run_entry(&mut p.cas, &entry, &s, &mut page);
		p.cas.show_warnings(false);
		let left = page.0.left();
		let output = output_tree(&page.0.into_lines(), left).map_or_else(Vec::new, |t| output_lines(&t));
		match result {
			Ok(o) => {
				let warning = |c: &u16| WARNINGS.iter().find(|w| w.0 == *c).map(|w| w.1.to_owned());
				let answer = Answer {
					ok: true,
					linear: shown(&o.display),
					mathml: to_mathml(&o.display),
					warnings: o.warnings.iter().filter_map(warning).collect(),
					error: String::new(),
					output,
				};
				if o.value != MathNode::sym("Done") {
					p.ans = Some(o.value);
				}
				answer
			}
			Err(e) => Answer {
				error: e.error.display(),
				output,
				..Answer::default()
			},
		}
	})
}

/// MathML of an entry as typed; empty while it cannot be read.
#[wasm_bindgen]
pub fn typeset(text: &str) -> String {
	parse(text).map_or_else(|_| String::new(), |n| to_mathml(&n))
}

/// An entry in the program's spelling; empty when it cannot be read.
#[wasm_bindgen]
pub fn spelled(text: &str) -> String {
	parse(text).map_or_else(|_| String::new(), |n| shown(&n))
}

/// The variables as `Define` lines in TI's spelling, then `Ans`: [`restore`] reads them into a new worker.
#[wasm_bindgen]
pub fn state() -> Vec<String> {
	PROBLEM.with_borrow(|p| {
		let mut out = Vec::new();
		for (name, definition, access, locked) in p.cas.variables() {
			let with = |params: Vec<String>| MathNode::call(&name, params.iter().map(|p| MathNode::sym(p)).collect());
			let (target, body) = match definition {
				Definition::Value(v) => (MathNode::sym(&name), v),
				Definition::Function { params, body } => (with(params), body),
				Definition::Program { kind, params, lines } => (with(params), MathNode::Block { kind, lines }),
			};
			out.push(to_linear(&MathNode::Define {
				access,
				target: Box::new(target),
				body: Box::new(body),
			}));
			if locked {
				out.push(format!("Lock {name}"));
			}
		}
		out.extend(p.ans.as_ref().map(|a| format!("Ans={}", to_linear(a))));
		out
	})
}

/// Puts the lines of [`state`] into this worker.
#[wasm_bindgen]
pub fn restore(lines: Vec<String>) {
	let s = DisplaySettings::default();
	PROBLEM.with_borrow_mut(|p| {
		for line in lines {
			if let Some(ans) = line.strip_prefix("Ans=") {
				p.ans = parse(ans).ok();
				continue;
			}
			let Ok(node) = parse(&line) else { continue };
			let MathNode::Define { access, target, body } = node else {
				let _ = p.cas.evaluate(&node, &s);
				continue;
			};
			let (name, params) = match *target {
				MathNode::Call { name, args } => (name, Some(args.iter().map(to_linear).collect())),
				other => (to_linear(&other), None),
			};
			let definition = match (*body, params) {
				(MathNode::Block { kind, lines }, params) => Definition::Program {
					kind,
					params: params.unwrap_or_default(),
					lines,
				},
				(body, Some(params)) => Definition::Function { params, body },
				(body, None) => Definition::Value(body),
			};
			let _ = p.cas.restore((name, definition, access, false), &s);
		}
	});
}

/// The name (with the parameters of a function) and the value of each variable, one after the other.
#[wasm_bindgen]
pub fn variables() -> Vec<String> {
	let pair = |(name, definition): (String, Definition)| {
		let head = |params: Vec<String>| format!("{name}({})", params.join(","));
		match definition {
			Definition::Value(v) => [name, shown(&v)],
			Definition::Function { params, body } => [head(params), shown(&body)],
			Definition::Program { kind, params, lines } => [head(params), shown(&MathNode::Block { kind, lines })],
		}
	};
	PROBLEM.with_borrow(|p| p.cas.definitions().into_iter().flat_map(pair).collect())
}

/// The variables for the numbers of a graph.
struct Names<'a>(&'a GiacCas, DisplaySettings);

impl Environment for Names<'_> {
	fn variable(&self, name: &str) -> Option<Value> {
		let Definition::Value(v) = self.0.definition(name)? else {
			return None;
		};
		number(v, &NoEnvironment, &self.1).ok()
	}

	fn formula(&self, name: &str) -> Option<MathNode> {
		match self.0.definition(name)? {
			Definition::Value(v) => Some(v.clone()),
			_ => None,
		}
	}

	fn function(&self, name: &str) -> Option<UserFunction> {
		match self.0.definition(name)? {
			Definition::Function { params, body } => Some(UserFunction {
				params: params.clone(),
				body: body.clone(),
			}),
			_ => None,
		}
	}
}

/// `name(x)` for each `x`, NaN where it has no real value: the points of a graph.
#[wasm_bindgen(js_name = functionValues)]
pub fn function_values(name: &str, xs: &[f64], modes: &[u8]) -> Vec<f64> {
	let s = DisplaySettings {
		calculation: CalculationMode::Approximate,
		..settings(modes)
	};
	let call = |x: MathNode| MathNode::call(name, vec![x]);
	PROBLEM.with_borrow_mut(|p| {
		if let Ok(f) = compile(&call(MathNode::sym("x")), "x", &Names(&p.cas, s), s.angle) {
			return xs.iter().map(|x| f.eval(*x)).collect();
		}
		// A `Func … EndFunc` block, or a body that needs the engine.
		let mut at = |x: &f64| {
			let entry = call(Value::Number(Num::Approx(*x)).to_node());
			let y = run_entry(&mut p.cas, &entry, &s, &mut NoIo).ok()?;
			match number(&y.value, &NoEnvironment, &s).ok()? {
				Value::Number(n) => Some(n.to_f64()),
				_ => None,
			}
		};
		xs.iter().map(|x| at(x).unwrap_or(f64::NAN)).collect()
	})
}
