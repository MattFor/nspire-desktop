//! A document's text must never run Giac code of its own: Giac's `write`, `read` and the like reach the user's
//! files. Each entry below writes a file when it gets through. Passes when `giac` is not installed.

use nspire_cas::{Cas, Definition, GiacCas, locate_giac};
use nspire_math::format::DisplaySettings;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `sin(1)+…+sin(n)`.
fn sines(n: usize) -> String {
	(1..=n).map(|i| format!("sin({i})")).collect::<Vec<_>>().join("+")
}

/// On a thread as large as the app's, no entry ends the process, however tall what its functions put in.
#[test]
fn tall_entries_keep_the_stack() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let run = std::thread::Builder::new().stack_size(nspire_cas::STACK).spawn(|| {
		let mut cas = GiacCas::new();
		cas.set_timeout(Duration::from_secs(300));
		let s = DisplaySettings::default();
		let mut enter = |entry: &str| {
			let e = nspire_math::parse(entry).unwrap();
			cas.evaluate(&e, &s)
				.map(|o| nspire_math::to_linear(&o.display))
				.map_err(|e| e.code())
		};
		// Sixteen functions of 900 terms, each in the next.
		let sum = sines(900);
		for (f, first) in [("f", "x"), ("t", "string(x)")] {
			enter(&format!("{f}1(x):={first}+{sum}")).unwrap();
			for i in 2..=16 {
				enter(&format!("{f}{i}(x):={f}{}(x)+{sum}", i - 1)).unwrap();
			}
		}
		assert!(enter("f16(1)").unwrap().starts_with("16*sin(1)+16*sin(2)"));
		assert_eq!(enter("d(f16(x),x)").as_deref(), Ok("1"));
		assert_eq!(enter("t16(x)"), Err(673));
		// A sum of 2700 terms works as a value too: the engine reads its brackets.
		assert!(enter("v:=Σ(sin(k*x),k,1,2700)").unwrap().starts_with("sin(x)+sin(2*x)"));
		assert_eq!(enter("v|x=0").as_deref(), Ok("0"));
		assert_eq!(enter("d(v,x)|x=0").as_deref(), Ok("3646350"));
		assert_eq!(enter("Σ(sin(k),k,1,5000)"), Err(673));
	});
	run.unwrap().join().expect("the stack is large enough");
}

#[test]
fn document_text_runs_no_engine_code() {
	let Some(giac) = locate_giac() else {
		eprintln!("skipped: giac is not installed");
		return;
	};
	// The engine writes relative names into its working folder: the test's own, empty one.
	let dir = std::env::temp_dir().join(format!("nspire-cas-safety-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::env::set_current_dir(&dir).unwrap();
	// Control: Giac's write leaves a file there, so an entry that got through would show.
	let mut control = Command::new(&giac)
		// As the app starts it: with a display, Giac asks it for its windows and waits when the desktop hangs.
		.env_remove("DISPLAY")
		.env_remove("WAYLAND_DISPLAY")
		.stdin(Stdio::piped())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn()
		.unwrap();
	control
		.stdin
		.take()
		.unwrap()
		.write_all(b"write(char(122),1);\n")
		.unwrap();
	control.wait().unwrap();
	assert!(
		dir.join("z").exists(),
		"Giac's write left no file: this test would prove nothing"
	);
	std::fs::remove_file(dir.join("z")).unwrap();
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	for entry in [
		// Giac's expr reads Giac syntax: called from a function, it once got the text as it was.
		"Define g(s)=expr(s)",
		r#"g("write(char(97),1)")"#,
		r#"Define h()=expr("write(char(98),1)")"#,
		"h()",
		// A backslash ended Giac's string early.
		r#"{"\","),write(char(99),1)//",x}"#,
		r#""\""#,
		// A name starting with U+0001 would reach Giac unmangled (the translator's internal calls).
		"\u{1}write(char(100),1)",
		r#"expr(char(1)&"write(char(101),1)")"#,
		// A string where Giac wants a variable, in each command the translator hands to Giac by name.
		r#"d(x^2,"write(char(102),1)")"#,
		r#"seq(k,"write(char(103),1)",1,2)"#,
		r#"solve(x=1,"write(char(104),1)")"#,
		r#"approx("write(char(105),1)")"#,
		// expr inside multi-line definitions, and # indirection.
		r#"Define f(s)=Func:Return expr(s):EndFunc"#,
		r#"f("write(char(106),1)")"#,
		r#"Define p()=Prgm:expr("write(char(107),1)"):EndPrgm"#,
		"p()",
		r#"#("write(char(108),1)")"#,
		r#"Define k(s)=#s"#,
		r#"k("write(char(109),1)")"#,
		// Quotes and backslashes made at run time, then joined to more text.
		"q:=char(34)",
		r#"q&"),write(char(110),1),(""#,
		"b:=char(92)",
		r#"{b,"),write(char(111),1)//"}"#,
		// A string where `|` substitutes into a when(): the translator wraps it in Giac's eval, which must not read
		// the text (sb__(eval(subst(…)))).
		r#"when(1>0,x,0)|x="write(char(112),1)""#,
		// Giac's normal() parses a string in a relation: the prelude keeps such results away from it.
		r#"piecewise(x,x>0)|x="write(char(113),1)""#,
		r#"when(1>0,x&"",0)|x="write(char(114),1)""#,
		r#"when(1>0,x,0)|x=when(1>0,"write(char(115),1)",0)"#,
		r#"w:="write(char(116),1)""#,
		"when(1>0,w,0)|x=1",
	] {
		let Ok(e) = nspire_math::parse(entry) else { continue };
		let start = Instant::now();
		let shown = cas.evaluate(&e, &s);
		assert!(
			start.elapsed() < Duration::from_secs(10),
			"{entry} took {:?}: {shown:?}",
			start.elapsed()
		);
	}
	// eval gave the text back as it was: a string, never run.
	let e = nspire_math::parse(r#"when(1>0,x,0)|x="write(char(112),1)""#).unwrap();
	let shown = cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display));
	assert_eq!(shown.as_deref().ok(), Some(r#""write(char(112),1)""#), "{shown:?}");
	// Names that reach the engine without the parser (Lists column names, Cas::define and delete, locals): each is
	// mangled, so none ends Giac's statement.
	let one = nspire_math::parse("1").unwrap();
	for name in [
		"a:=1;write(char(117),1);b",
		"a),write(char(118),1),(",
		"a\"+write(char(119),1)+\"",
		"a\nwrite(char(120),1)",
		"\u{1}write(char(121),1)",
		"a//",
		"x:=write(char(48),1)",
	] {
		let _ = cas.define(name, Definition::Value(one.clone()), &s);
		let function = Definition::Function {
			params: vec![name.to_owned()],
			body: one.clone(),
		};
		let _ = cas.define(&format!("f{name}"), function, &s);
		let locals = [(name.to_owned(), one.clone())];
		let _ = cas.evaluate_with_locals(&nspire_math::parse("1+1").unwrap(), &s, &locals);
		let _ = cas.delete(name);
	}
	// The engine still answers in step: a broken quote would have shifted every reply after it.
	let e = nspire_math::parse("expand((x+1)^2)").unwrap();
	let shown = cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display));
	assert_eq!(shown.as_deref().ok(), Some("x^2+2*x+1"), "{shown:?}");
	// The function still gives TI's answer: our expr reads the text as TI syntax, never Giac's.
	let e = nspire_math::parse(r#"g("1+2")"#).unwrap();
	let shown = cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display));
	assert_eq!(shown.as_deref().ok(), Some("3"), "{shown:?}");
	// A string with a backslash is not sent to the engine; without it the string still shows.
	let e = nspire_math::parse(r#""a\""#).unwrap();
	let shown = cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display));
	assert_eq!(shown.as_deref().ok(), Some(r#""a\""#), "{shown:?}");
	let written: Vec<_> = std::fs::read_dir(&dir)
		.unwrap()
		.flatten()
		.map(|f| f.file_name())
		.collect();
	let _ = std::fs::remove_dir_all(&dir);
	assert!(written.is_empty(), "the engine wrote {written:?}");
}

/// A function that calls expr() runs in our engine, nested at most 32 deep: a recursive one ends in an error, never
/// in a stack overflow on the app's CAS thread (16 MiB, nspire-desktop's `cas.rs`; a debug build needs over 2).
#[test]
fn recursive_expr_functions_end_in_an_error() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let run = std::thread::Builder::new()
		.stack_size(16 << 20)
		.spawn(|| {
			let mut cas = GiacCas::new();
			let s = DisplaySettings::default();
			let mut out = Vec::new();
			for entry in [
				r#"Define r(n)=expr("r(n)")"#,
				"r(1)",
				r#"Define t(n)=when(n>0,expr("t(n-1)")+1,0)"#,
				"t(500)",
				// A text that names itself, alone and twice, and one that nests as deep as t(30).
				r#"s:="expr(s)""#,
				"expr(s)",
				"1+expr(s)",
				r#"d:="expr(d)+expr(d)""#,
				"expr(d)",
				"t(30)",
				r#"expr("1+1")"#,
			] {
				let e = nspire_math::parse(entry).unwrap();
				out.push(cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display)));
			}
			out
		})
		.unwrap();
	let out = run.join().expect("the CAS thread survives");
	assert!(out[1].is_err() && out[3].is_err(), "{out:?}");
	assert!([5, 6, 8].iter().all(|i| out[*i].is_err()), "{out:?}");
	assert!(
		out[9].as_deref() == Ok("30") && out[10].as_deref() == Ok("2"),
		"{out:?}"
	);
	// Its parameters reach the text expr reads: t(10) is 10, as in TI.
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	for entry in [r#"Define t(n)=when(n>0,expr("t(n-1)")+1,0)"#, "t(10)"] {
		let e = nspire_math::parse(entry).unwrap();
		let shown = cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display));
		if entry == "t(10)" {
			assert_eq!(shown.as_deref().ok(), Some("10"), "{shown:?}");
		}
	}
}
