//! Text that names itself in `expr` or `#`, or that nests deep, ends with an error and not with the app.

use nspire_basic::{Io, run_entry};
use nspire_cas::{Cas, Definition, GiacCas};
use nspire_math::format::DisplaySettings;
use nspire_math::{MathNode, parse, to_linear};

struct Quiet;

impl Io for Quiet {
	fn disp(&mut self, _: &[MathNode]) {}
	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		None
	}
	fn text(&mut self, _: &str) {}
	fn key(&mut self, _: bool) -> String {
		String::new()
	}
	fn disp_at(&mut self, _: usize, _: &[MathNode]) {}
	fn interrupted(&self) -> bool {
		false
	}
}

/// What each entry answers, on a stack as large as the app gives its engine.
fn answers(entries: Vec<String>) -> Vec<String> {
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return Vec::new();
	}
	let run = move || {
		let mut cas = GiacCas::new();
		let s = DisplaySettings::default();
		let mut out = Vec::new();
		for text in entries {
			eprintln!("entry {}", text.chars().take(80).collect::<String>());
			let entry = parse(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
			let r = match run_entry(&mut cas, &entry, &s, &mut Quiet) {
				Ok(o) => to_linear(&o.display),
				Err(e) => e.error.display(),
			};
			eprintln!("  = {}", r.chars().take(80).collect::<String>());
			out.push(r);
		}
		out
	};
	let thread = std::thread::Builder::new()
		.stack_size(nspire_basic::STACK)
		.spawn(run)
		.expect("a thread");
	thread.join().expect("the engine ends in order")
}

fn block(name: &str, body: &str) -> String {
	format!("Define {name}={body}").replace('\n', "\r:")
}

#[test]
fn an_entry_whose_text_names_itself_ends() {
	answers(vec!["s:=\"expr(s)\"".into(), "expr(s)".into(), "1+expr(s)".into()]);
}

/// Values a file can hold but no entry stores: a circle, and a chain of names.
#[test]
fn values_that_name_each_other_end() {
	if nspire_cas::locate_giac().is_none() {
		return;
	}
	let run = || {
		let mut cas = GiacCas::new();
		let s = DisplaySettings::default();
		let mut define = |name: String, value: String| {
			let v = parse(&value).expect("a value");
			cas.define(&name, Definition::Value(v), &s).ok();
		};
		define("a".into(), "b+1".into());
		define("b".into(), "a+1".into());
		define("l".into(), "{1,l}".into());
		define("m".into(), "l[1]+m".into());
		for i in 0..5000 {
			define(format!("v{i}"), format!("v{}+1", i + 1));
		}
		for text in [
			"a",
			"a+1.5",
			"l",
			"l[2]",
			"m",
			"sum(l)",
			"v0",
			"v0*1.5",
			"a=b",
			"expr(\"a\")",
			"v4000|v4999=1",
		] {
			let n = parse(text).expect("an entry");
			let t = std::time::Instant::now();
			let r = match run_entry(&mut cas, &n, &s, &mut Quiet) {
				Ok(o) => to_linear(&o.display),
				Err(e) => e.error.display(),
			};
			let ms = t.elapsed().as_millis();
			eprintln!("  {text} = {} [{ms} ms]", r.chars().take(80).collect::<String>());
		}
	};
	let thread = std::thread::Builder::new()
		.stack_size(nspire_basic::STACK)
		.spawn(run)
		.expect("a thread");
	thread.join().expect("the engine ends in order");
}

#[test]
fn a_text_that_evaluates_itself_in_a_function_ends() {
	answers(vec![
		"s:=\"expr(s)\"".into(),
		block("ok()", "Func\nReturn expr(\"1+1\")\nEndFunc"),
		"ok()".into(),
		block("again()", "Func\nReturn expr(s)\nEndFunc"),
		"again()".into(),
	]);
}

#[test]
fn a_statement_text_that_names_itself_ends() {
	answers(vec![
		"t:=\"expr(t)\"".into(),
		block("runs()", "Prgm\nexpr(t)\nEndPrgm"),
		"runs()".into(),
		"u:=\"expr(u)→v\"".into(),
		block("stores()", "Prgm\nexpr(u)\nEndPrgm"),
		"stores()".into(),
	]);
}

/// The x of an integral is its own, beside a local x with a value and the x of a loop.
#[test]
fn an_integral_over_a_variable_of_its_function() {
	let out = answers(vec![
		block("own(b)", "Func\nLocal x\nx:=7\nReturn ∫(x^2,x,0,b)\nEndFunc"),
		"own(c)".into(),
		block("ends(b)", "Func\nLocal x\nx:=7\nReturn ∫(b*x,x,0,x)\nEndFunc"),
		"ends(c)".into(),
		block(
			"sums(b)",
			"Func\nLocal x,s\ns:=0\nFor x,1,3\ns:=s+∫(x^2,x,0,x)+∫(x,x,0,b)\nEndFor\nReturn s\nEndFunc",
		),
		"sums(c)".into(),
		block("param(x)", "Func\nReturn ∫(x^2,x,0,x)\nEndFunc"),
		"param(3)".into(),
		"param(c)".into(),
	]);
	if !out.is_empty() {
		let got: Vec<_> = [1, 3, 5, 7, 8].iter().map(|i| out[*i].as_str()).collect();
		assert_eq!(got, ["c^3/3", "49*c/2", "3*c^2/2+12", "9", "c^3/3"]);
	}
}

/// An integral or a limit without a closed form comes back with its variable, and is not worked out again and again.
#[test]
fn what_has_no_closed_form_stays_over_its_variable() {
	let out = answers(vec![
		block("si(t)", "Func\nLocal z\nReturn ∫(sin(z)/z,z,0,t)\nEndFunc"),
		"si(a)".into(),
		block("cubic(x)", "Func\nReturn ∫(√(x^3+1),x)\nEndFunc"),
		"cubic(a)".into(),
		block("near(t)", "Func\nLocal z\nReturn limit(q(z),z,t)\nEndFunc"),
		"near(3)".into(),
		block("slopes(x)", "Func\nReturn {d(x^2,x),d(p(x),x)-d(p(3),3)}\nEndFunc"),
		"slopes(3)".into(),
		block("both(t)", "Func\nLocal z\nz:=t\nReturn z+∫(sin(z*c)/z,z,0,z)\nEndFunc"),
		"both(c)".into(),
		block("under(x)", "Func\nReturn (p(x)|x>0)+x\nEndFunc"),
		"under(3)".into(),
		block("roots(t)", "Func\nLocal z\nReturn zeros(z^5+z+t,z)\nEndFunc"),
		"roots(a)".into(),
		block(
			"first(p)",
			"Func\nLocal l\nl:=zeros(p,x)\nReturn {l[1],zeros(p,x)[1]}\nEndFunc",
		),
		"first(x^2-4)".into(),
		block("line(x)", "Func\nReturn tangentLine(x^2,x,1)\nEndFunc"),
		"line(3)".into(),
		block(
			"terms(n)",
			"Func\nLocal x\nReturn seq(taylor(ℯ^(x),x,2)-1,x,2,n)\nEndFunc",
		),
		"terms(4)".into(),
		block("terms2(x,n)", "Func\nReturn seq(d(x^3,x,2),x,2,n)\nEndFunc"),
		"terms2(7,4)".into(),
	]);
	if !out.is_empty() {
		let got: Vec<_> = (1..out.len()).step_by(2).map(|i| out[i].as_str()).collect();
		assert_eq!(
			got,
			[
				"∫(sin(z)/z,z,0,a)",
				"2*a*√(a^3+1)/5+∫(3/(5*√(a^3+1)),a)",
				"limit(q(z),z,3)",
				"{6,0}",
				"∫(sin(c*z)/z,z,0,c)+c",
				"p(3)+3",
				"zeros(z^5+z+a,z)",
				"{−2,−2}",
				"5",
				"{4,15/2,12}",
				"{12,18,24}",
			]
		);
	}
}
