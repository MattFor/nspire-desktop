//! A document's text must never run Giac code of its own: Giac's `write`, `read` and the like reach the user's
//! files. Each entry below writes a file when it gets through. Passes when `giac` is not installed.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::format::DisplaySettings;
use std::time::{Duration, Instant};

#[test]
fn document_text_runs_no_engine_code() {
	if locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	// The engine writes relative names into its working folder: the test's own, empty one.
	let dir = std::env::temp_dir().join(format!("nspire-cas-safety-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::env::set_current_dir(&dir).unwrap();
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

/// A function that calls expr() runs in our engine, nested at most 64 deep: a recursive one ends in an error, never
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
			] {
				let e = nspire_math::parse(entry).unwrap();
				out.push(cas.evaluate(&e, &s).map(|o| nspire_math::to_linear(&o.display)));
			}
			out
		})
		.unwrap();
	let out = run.join().expect("the CAS thread survives");
	assert!(out[1].is_err() && out[3].is_err(), "{out:?}");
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
