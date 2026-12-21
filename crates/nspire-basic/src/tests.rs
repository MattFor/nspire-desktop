//! Behaviour from TI's reference guide and from programs entered in TI 6.3 (oracle session P), on the numeric
//! engine (no Giac), so every case runs everywhere.

use crate::{Io, compile, run_entry};
use nspire_cas::{Cas, GiacCas};
use nspire_math::format::DisplaySettings;
use nspire_math::{MathNode, parse, to_linear};

#[derive(Default)]
struct Log {
	lines: Vec<String>,
	answers: Vec<Option<String>>,
	texts: Vec<String>,
	/// Keys for getKey, oldest first.
	keys: Vec<&'static str>,
	/// Break after this many checks.
	break_after: Option<std::cell::Cell<usize>>,
	/// Break once set (the desktop's flag, set with the engine's own).
	stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Io for Log {
	fn disp(&mut self, values: &[MathNode]) {
		let parts: Vec<String> = values
			.iter()
			.map(|v| match v {
				MathNode::Str(s) => s.clone(),
				v => to_linear(v),
			})
			.collect();
		self.lines.push(parts.join(" "));
	}

	fn request(&mut self, _: &str, _: bool) -> Option<String> {
		self.answers.remove(0)
	}

	fn text(&mut self, prompt: &str) {
		self.texts.push(prompt.to_owned());
	}

	fn key(&mut self, _wait: bool) -> String {
		if self.keys.is_empty() {
			return String::new();
		}
		self.keys.remove(0).to_owned()
	}

	fn disp_at(&mut self, line: usize, values: &[MathNode]) {
		self.disp(values);
		if let Some(l) = self.lines.last_mut() {
			*l = format!("@{line} {l}");
		}
	}

	fn interrupted(&self) -> bool {
		if self
			.stop
			.as_ref()
			.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
		{
			return true;
		}
		self.break_after.as_ref().is_some_and(|n| {
			let left = n.get();
			n.set(left.saturating_sub(1));
			left == 0
		})
	}
}

fn cas() -> GiacCas {
	GiacCas::with_program(None)
}

/// Enters `text` as in the Calculator; the history line or `Error: …`.
fn enter(cas: &mut GiacCas, io: &mut Log, text: &str) -> String {
	let s = DisplaySettings::default();
	let entry = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
	match run_entry(cas, &entry, &s, io) {
		Ok(o) => to_linear(&o.display),
		Err(e) => e.error.display(),
	}
}

fn define(cas: &mut GiacCas, src: &str) {
	let text = src.replace('\n', "\r:");
	assert_eq!(enter(cas, &mut Log::default(), &text), "Done", "{src}");
}

#[test]
fn oracle_functions() {
	// Oracle session P: TI 6.3 gave 1, 10, 3, 5.
	let mut c = cas();
	define(
		&mut c,
		"Define f(x)=Func\nIf x>0 Then:Return 1:Else:Return −1:EndIf\nEndFunc",
	);
	define(
		&mut c,
		"Define g(n)=Func\nLocal s,k:0→s:For k,1,n:s+k→s:EndFor:Return s\nEndFunc",
	);
	define(
		&mut c,
		"Define h(n)=Func\nLocal k:0→k:While k<n:k+1→k:EndWhile:Return k\nEndFunc",
	);
	define(
		&mut c,
		"Define q(n)=Func\nLocal k:0→k:Loop:k+1→k:If k≥n:Exit:EndLoop:Return k\nEndFunc",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "f(3)"), "1");
	assert_eq!(enter(&mut c, &mut io, "f(−2)"), "−1");
	assert_eq!(enter(&mut c, &mut io, "g(4)"), "10");
	assert_eq!(enter(&mut c, &mut io, "h(3)"), "3");
	assert_eq!(enter(&mut c, &mut io, "q(5)"), "5");
	// Calls inside an expression, and locals that do not leak.
	assert_eq!(enter(&mut c, &mut io, "g(4)+f(1)*10"), "20");
	assert!(c.definition("k").is_none());
}

#[test]
fn programs_disp_and_store_globals() {
	let mut c = cas();
	define(
		&mut c,
		"Define p(n)=Prgm\n©Counts down\nFor i,n,1,−1\n  Disp \"i=\",i\nEndFor\nn*2→twice\nDisp \"done\"\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "p(3)"), "Done");
	assert_eq!(io.lines, ["i= 3", "i= 2", "i= 1", "done"]);
	// The loop variable and the store are globals of the problem.
	assert_eq!(enter(&mut c, &mut io, "twice"), "6");
	assert_eq!(enter(&mut c, &mut io, "i"), "0");
	assert_eq!(enter(&mut c, &mut io, "Disp 1+1,\"x\""), "Done");
	assert_eq!(io.lines.last().map(String::as_str), Some("2 x"));
	// Disp shows values as the history does: display digits, not the stored 14.
	assert_eq!(enter(&mut c, &mut io, "Disp 1/3."), "Done");
	assert_eq!(io.lines.last().map(String::as_str), Some("0.333333"));
}

#[test]
fn branches_labels_and_cycle() {
	let mut c = cas();
	define(
		&mut c,
		"Define s(n)=Func\nLocal t,k\n0→t\nFor k,1,n\nIf mod(k,2)=0 Then\nCycle\nElseIf k=7 Then\nExit\nElse\nt+k→t\nEndIf\nEndFor\nReturn t\nEndFunc",
	);
	define(
		&mut c,
		"Define cnt()=Func\nLocal k\n0→k\nLbl top\nk+1→k\nIf k<4\nGoto top\nReturn k\nEndFunc",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "s(5)"), "9");
	assert_eq!(enter(&mut c, &mut io, "s(10)"), "9");
	assert_eq!(enter(&mut c, &mut io, "cnt()"), "4");
}

#[test]
fn try_else_and_errcode() {
	let mut c = cas();
	define(
		&mut c,
		"Define t(x)=Func\nLocal r\nTry\n  r:={1,2}+x\nElse\n  r:=errCode\n  ClrErr\nEndTry\nReturn r\nEndFunc",
	);
	define(
		&mut c,
		"Define u()=Prgm\nTry\n{1}+{1,2}\nElse\nPassErr\nEndTry\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "t({1,1})"), "{2,3}");
	assert_eq!(enter(&mut c, &mut io, "t({1,2,3})"), "240");
	assert_eq!(enter(&mut c, &mut io, "u()"), "Error: Dimension mismatch");
}

#[test]
fn function_rules() {
	let mut c = cas();
	define(&mut c, "Define bad(x)=Func\nx→glob\nReturn x\nEndFunc");
	define(&mut c, "Define cond(x)=Func\nIf x Then\nReturn 1\nEndIf\nEndFunc");
	define(&mut c, "Define deep(n)=Func\nReturn deep(n+1)\nEndFunc");
	define(
		&mut c,
		"Define fact(n)=Func\nIf n≤1 Then\nReturn 1\nEndIf\nReturn n*fact(n-1)\nEndFunc",
	);
	define(&mut c, "Define last(x)=Func\nx+1\nEndFunc");
	let mut io = Log::default();
	assert_eq!(
		enter(&mut c, &mut io, "bad(1)"),
		"Error: Invalid in a function or current expression"
	);
	let e = run_entry(&mut c, &parse("bad(1)").unwrap(), &DisplaySettings::default(), &mut io).unwrap_err();
	assert_eq!((e.line, e.program.as_deref()), (Some(0), Some("bad")));
	assert_eq!(
		enter(&mut c, &mut io, "cond(2)"),
		"Error: A conditional statement did not resolve to TRUE or FALSE"
	);
	// On a stack as large as the desktop's CAS thread: 63 nested calls run (TI runs 101, session S4).
	define(
		&mut c,
		"Define zzr(n)=Func\nIf n=0:Return 0\nReturn zzr(n-1)+1\nEndFunc",
	);
	let (deep, zzr) = std::thread::scope(|s| {
		std::thread::Builder::new()
			.stack_size(16 << 20)
			.spawn_scoped(s, || {
				let mut io = Log::default();
				(enter(&mut c, &mut io, "deep(1)"), enter(&mut c, &mut io, "zzr(63)"))
			})
			.unwrap()
			.join()
			.unwrap()
	});
	assert_eq!((deep.as_str(), zzr.as_str()), ("Error: Recursion too deep", "63"));
	assert_eq!(enter(&mut c, &mut io, "fact(10)"), "3628800");
	assert_eq!(enter(&mut c, &mut io, "last(1)"), "2");
	assert_eq!(enter(&mut c, &mut io, "fact(1,2)"), "Error: Too many arguments");
}

#[test]
fn locals_lists_and_stop() {
	let mut c = cas();
	define(
		&mut c,
		"Define l()=Func\nLocal v\n{1,2,3}→v\n9→v[2]\n4→v[4]\nReturn v\nEndFunc",
	);
	define(&mut c, "Define st()=Prgm\nDisp 1\nStop\nDisp 2\nEndPrgm");
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "l()"), "{1,9,3,4}");
	assert_eq!(enter(&mut c, &mut io, "st()"), "Done");
	assert_eq!(io.lines, ["1"]);
}

#[test]
fn dialogs() {
	let mut c = cas();
	define(
		&mut c,
		"Define rq()=Prgm\nRequest \"Radius: \",r\nDisp \"Area = \",r*2\nRequestStr \"Name\",nm,0\nRequest \"n\",m,1,ok\nText \"bye\"\nEndPrgm",
	);
	let mut io = Log {
		answers: vec![Some("6/2".into()), Some("Ann".into()), None],
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "rq()"), "Done");
	assert_eq!(io.lines, ["Radius: 6/2", "Area =  6", "bye"]);
	assert_eq!(io.texts, ["bye"]);
	assert_eq!(enter(&mut c, &mut io, "nm"), "\"Ann\"");
	assert_eq!(enter(&mut c, &mut io, "ok"), "0");
	// TI 6.3 echoes `Request "Width",wd` as `Width 7` (session S3).
	let mut io = Log {
		answers: vec![Some("7".into())],
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "Request \"Width\",wd"), "Done");
	assert_eq!(io.lines, ["Width 7"]);
	// A function may not ask: TI 6.3 refuses Wait at Define (session S3); Request, RequestStr and Text the same
	// way is inferred.
	for body in [
		"Request \"x\",x",
		"RequestStr \"x\",x",
		"Text \"x\"",
		"If 1=1 Then\rWait 1\rEndIf",
	] {
		let src = format!("Define rf()=Func\r{body}\rReturn 1\rEndFunc").replace('\r', "\r:");
		assert_eq!(
			enter(&mut c, &mut io, &src),
			"Error: Invalid in a function or current expression",
			"{body}"
		);
	}
	let e = crate::check(nspire_math::BlockKind::Func, &["Disp 1".into(), "Wait 1".into()]).unwrap_err();
	assert_eq!((e.line, e.error.code()), (Some(1), 450));
	assert!(crate::check(nspire_math::BlockKind::Prgm, &["Wait 1".into()]).is_ok());
	// A syntax error in a Define is refused at once, as TI's Check Syntax.
	assert_eq!(
		enter(&mut c, &mut io, "Define bad()=Prgm\r:For k,1\r:EndFor\r:EndPrgm"),
		"Error: Too few arguments"
	);
}

#[test]
fn break_stops_endless_loops() {
	let mut c = cas();
	define(&mut c, "Define spin()=Prgm\nWhile true\nEndWhile\nEndPrgm");
	let mut io = Log {
		break_after: Some(std::cell::Cell::new(1000)),
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "spin()"), "Error: Break");
}

#[test]
fn plain_entries_go_to_the_cas() {
	let mut c = cas();
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "3→a"), "3");
	assert_eq!(enter(&mut c, &mut io, "a+1"), "4");
	// TI 6.3 refuses to call a program inside an expression.
	define(&mut c, "Define pr()=Prgm\nDisp 1\nEndPrgm");
	assert_eq!(enter(&mut c, &mut io, "pr()+1"), "Error: Invalid program reference");
}

#[test]
fn check_syntax() {
	let lines = |s: &str| s.lines().map(String::from).collect::<Vec<_>>();
	assert!(compile(&lines("Local a\nFor a,1,3\nDisp a\nEndFor")).is_ok());
	let e = compile(&lines("While 1\nDisp 1\nEndIf")).unwrap_err();
	assert_eq!(
		(e.line, e.error.display()),
		(
			Some(2),
			"Error: Expected EndWhile but found a different End statement".into()
		)
	);
	let e = compile(&lines("Disp 1\nExit")).unwrap_err();
	assert_eq!(e.line, Some(1));
	assert!(e.error.display().starts_with("Error: Invalid outside Loop..EndLoop"));
}

#[test]
fn a_thousand_passes_stay_fast() {
	let mut c = cas();
	define(
		&mut c,
		"Define sm(n)=Func\nLocal s,k\n0→s\nFor k,1,n\ns+k^2→s\nEndFor\nReturn s\nEndFunc",
	);
	let t = nspire_test::CpuInstant::now();
	assert_eq!(enter(&mut c, &mut Log::default(), "sm(1000)"), "333833500");
	// Debug build: far under a second on the fast path.
	assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

#[test]
fn engine_keeps_programs() {
	let mut c = cas();
	define(&mut c, "Define LibPub lp(x)=Func\nReturn x^2\nEndFunc");
	assert!(c.definition("lp").is_some());
}

#[test]
fn symbolic_with_giac() {
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac not installed");
		return;
	}
	let mut c = GiacCas::new();
	define(&mut c, "Define sq(x)=Func\nLocal r\nr:=x^2\nReturn r\nEndFunc");
	define(
		&mut c,
		"Define dp()=Prgm\nLocal a\nDisp expand((a+1)^2)\nDefine g(t)=t+1\nDisp g(2)\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "sq(y+1)"), "(y+1)^2");
	assert_eq!(enter(&mut c, &mut io, "sq(3)+sq(√(2))"), "11");
	assert_eq!(enter(&mut c, &mut io, "dp()"), "Done");
	assert_eq!(io.lines, ["a^2+2*a+1", "3"]);
	assert_eq!(enter(&mut c, &mut io, "seq(sq(k),k,1,4)"), "{1,4,9,16}");
	// Σ binds its index over a local's value; d() and solve() take the locals' values (TI 6.3, session S3:
	// zzsm(4) 10, zzdd(2) d(9,3), zzs(4) "Argument must be a variable name"; defect row 26).
	define(&mut c, "Define sm(n)=Func\nLocal k\nk:=2\nReturn Σ(k,k,1,n*k)\nEndFunc");
	assert_eq!(enter(&mut c, &mut io, "sm(2)"), "10");
	define(&mut c, "Define dd(p)=Func\nLocal x\nx:=3\nReturn d(x^p,x)\nEndFunc");
	assert_eq!(enter(&mut c, &mut io, "dd(2)"), "\u{f008}(9,3)");
	define(
		&mut c,
		"Define sv(a)=Prgm\nLocal x,y\nx:=5\ny:=6\nDisp solve(x+y=a and x-y=0,x,y)\nEndPrgm",
	);
	assert_eq!(
		enter(&mut c, &mut io, "sv(4)"),
		"Error: Argument must be a variable name."
	);
	// An unassigned local stays a name.
	define(&mut c, "Define su()=Func\nLocal x\nReturn solve(x+1=0,x)\nEndFunc");
	assert_eq!(enter(&mut c, &mut io, "su()"), "x=\u{2212}1");
	// A long string comes back from the engine (it hung for 30 s and gave Break past about 1000 characters).
	define(
		&mut c,
		"Define dbl()=Prgm\ns:=\"ab\"\nFor i,1,11\ns:=s&s\nEndFor\nDisp dim(s)\nEndPrgm",
	);
	let t = nspire_test::CpuInstant::now();
	assert_eq!(enter(&mut c, &mut io, "dbl()"), "Done");
	assert_eq!(io.lines.last().map(String::as_str), Some("4096"));
	assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}

#[test]
fn library_objects_by_qualified_name() {
	// The desktop defines MyLib objects as `library\name`; programs and functions resolve them like any other.
	let mut c = cas();
	define(&mut c, "Define LibPub mylib\\sq(x)=Func\nReturn x*x\nEndFunc");
	define(&mut c, "Define LibPriv mylib\\hi(n)=Prgm\nDisp \"hi\",n\nEndPrgm");
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "mylib\\sq(3)+1"), "10");
	assert_eq!(enter(&mut c, &mut io, "mylib\\hi(2)"), "Done");
	assert_eq!(io.lines, ["hi 2"]);
	// Objects of one library call each other without the prefix.
	define(&mut c, "Define LibPub mylib\\quad(x)=Func\nReturn sq(x)*sq(x)\nEndFunc");
	define(&mut c, "Define LibPub mylib\\twice(n)=Prgm\nhi(n):hi(n+1)\nEndPrgm");
	assert_eq!(enter(&mut c, &mut io, "mylib\\quad(2)"), "16");
	assert_eq!(enter(&mut c, &mut io, "mylib\\twice(5)"), "Done");
	assert_eq!(io.lines, ["hi 2", "hi 5", "hi 6"]);
}

#[test]
fn built_in_arguments_see_locals() {
	// Defect row 26: only the variable argument of seq(), solve() and the like binds a name; TI gives 9, 1, "he".
	let mut c = cas();
	define(&mut c, "Define g(a,b)=Func\nReturn max(a,b)\nEndFunc");
	define(
		&mut c,
		"Define m()=Func\nLocal a,b\na:=7\nb:=3\nReturn mod(a,b)\nEndFunc",
	);
	define(&mut c, "Define lf(s,n)=Func\nReturn left(s,n)\nEndFunc");
	define(
		&mut c,
		"Define au()=Func\nLocal q\nq:={1,2}\nq:=augment(q,q)\nReturn q\nEndFunc",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "g(2,9)"), "9");
	assert_eq!(enter(&mut c, &mut io, "m()"), "1");
	assert_eq!(enter(&mut c, &mut io, "lf(\"hello\",2)"), "\"he\"");
	assert_eq!(enter(&mut c, &mut io, "au()"), "{1,2,1,2}");
	// The bound name ignores the local's value; the bounds see it.
	define(
		&mut c,
		"Define sq(n)=Func\nLocal k\nk:=5\nReturn seq(k^2,k,1,n+k-5)\nEndFunc",
	);
	assert_eq!(enter(&mut c, &mut io, "sq(3)"), "{1,4,9}");
}

#[test]
fn later_arguments_of_stored_functions_see_locals() {
	// numtheory's lib_msg passes its parameter on as a later argument; only built-ins like seq() bind names there.
	let mut c = cas();
	define(&mut c, "Define bf(m,b)=Func\nIf b:Return 1\nReturn 2\nEndFunc");
	define(&mut c, "Define bg(m,b)=Func\nReturn bf(m,b)\nEndFunc");
	assert_eq!(enter(&mut c, &mut Log::default(), "bg(\"x\",false)"), "2");
}

#[test]
fn values_end_in_low_memory() {
	// Defect row 27: a document's program doubles a string 31 times; it ends with TI's memory error, at once.
	let mut c = cas();
	define(
		&mut c,
		"Define dbl()=Prgm\ns:=\"ab\"\nFor i,1,31\ns:=s&s\nEndFor\nEndPrgm",
	);
	define(
		&mut c,
		"Define dl()=Func\nLocal s\ns:={1}\nLoop\ns:=augment(s,s)\nEndLoop\nEndFunc",
	);
	let mut io = Log::default();
	let t = nspire_test::CpuInstant::now();
	assert_eq!(enter(&mut c, &mut io, "dbl()"), "Error: Low Memory");
	assert_eq!(enter(&mut c, &mut io, "dl()"), "Error: Low Memory");
	assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}

#[test]
fn break_stops_an_engine_step_at_once() {
	// Defect row 27: Break must not wait for a long engine step (a double integral takes seconds in Giac).
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac not installed");
		return;
	}
	let mut c = GiacCas::new();
	define(
		&mut c,
		"Define dbl()=Prgm\nLoop\nDisp nInt(nInt(@e^(-x*y)/√(x^2-y^2),y,-x,x),x,0,1)\nEndLoop\nEndPrgm",
	);
	// As the desktop's Break: its own flag, checked between statements, and the engine's.
	let (brk, stop) = (
		c.break_handle(),
		std::sync::Arc::<std::sync::atomic::AtomicBool>::default(),
	);
	let mut io = Log {
		stop: Some(stop.clone()),
		..Log::default()
	};
	let t = std::time::Instant::now();
	let presser = std::thread::spawn(move || {
		std::thread::sleep(std::time::Duration::from_secs(2));
		stop.store(true, std::sync::atomic::Ordering::Relaxed);
		brk.trigger();
	});
	assert_eq!(enter(&mut c, &mut io, "dbl()"), "Error: Break");
	assert!(t.elapsed().as_millis() < 3500, "{:?}", t.elapsed());
	presser.join().unwrap();
}

#[test]
fn wait_and_dispat() {
	// TI's reference guide: Wait takes 0 to 100 seconds, rounded up to 0.1 s, in a program only; DispAt takes a
	// line from 1 to 8 and the values.
	let mut c = cas();
	define(&mut c, "Define w(t)=Prgm\nWait t\nDisp t\nEndPrgm");
	let mut io = Log::default();
	let t = std::time::Instant::now();
	assert_eq!(enter(&mut c, &mut io, "w(0.25)"), "Done");
	let ms = t.elapsed().as_millis();
	assert!((300..5000).contains(&ms), "{ms} ms");
	assert_eq!(enter(&mut c, &mut io, "w(0)"), "Done");
	assert_eq!(enter(&mut c, &mut io, "w(101)"), "Error: Domain error");
	assert_eq!(enter(&mut c, &mut io, "w(-1)"), "Error: Domain error");
	assert_eq!(enter(&mut c, &mut io, "w(\"a\")"), "Error: Invalid Data type");
	// Break ends a long Wait at once.
	let mut io = Log {
		break_after: Some(std::cell::Cell::new(10)),
		..Log::default()
	};
	let t = std::time::Instant::now();
	assert_eq!(enter(&mut c, &mut io, "w(100)"), "Error: Break");
	assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());

	define(
		&mut c,
		"Define z()=Prgm\nFor n,1,2\nDispAt 1,\"N:\",n\nDisp \"Hello\"\nEndFor\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "z()"), "Done");
	assert_eq!(io.lines, ["@1 N: 1", "Hello", "@1 N: 2", "Hello"]);
	define(&mut c, "Define za(k)=Prgm\nDispAt k,\"x\"\nEndPrgm");
	assert_eq!(enter(&mut c, &mut io, "za(8)"), "Done");
	for bad in ["za(0)", "za(9)", "za(1.5)"] {
		assert_eq!(
			enter(&mut c, &mut io, bad),
			"Error: DispAt line number must be between 1 and 8.",
			"{bad}"
		);
	}
	assert_eq!(enter(&mut c, &mut io, "za(\"a\")"), "Error: Invalid Data type");
	let e = compile(&["DispAt 1".to_owned()]).unwrap_err();
	assert_eq!(e.error.display(), "Error: Too few arguments");
}

#[test]
fn get_key_and_hub_commands() {
	let mut c = cas();
	// TI 6.3 gives "" for getKey() on the entry line (session S4).
	assert_eq!(enter(&mut c, &mut Log::default(), "getKey()"), "\"\"");
	define(
		&mut c,
		"Define keys()=Prgm\nLocal k\nLoop\nk:=getKey(1)\nIf k=\"esc\":Exit\nDisp k\nEndLoop\nDisp getKey()\nEndPrgm",
	);
	let mut io = Log {
		keys: vec!["a", "enter", "esc"],
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "keys()"), "Done");
	assert_eq!(io.lines, ["a", "enter", ""]);
	// Waiting for a key ends with Break.
	let mut io = Log {
		break_after: Some(std::cell::Cell::new(3)),
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "keys()"), "Error: Break");
	// With no TI-Innovator Hub, TI runs Send, Get, GetStr and RefreshProbeVars without an error and stores nothing.
	define(
		&mut c,
		"Define hub()=Prgm\nSend \"SET LIGHT ON\"\nGet v\nGetStr s\nRefreshProbeVars\nDisp \"end\"\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "hub()"), "Done");
	assert_eq!(io.lines, ["end"]);
	assert!(c.definition("v").is_none() && c.definition("s").is_none());
	assert_eq!(enter(&mut c, &mut io, "Send \"SET LIGHT ON\""), "Done");
}

#[test]
fn deep_recursion_ends_in_an_error() {
	let mut c = cas();
	let sum = |k: usize| vec!["1"; k].join("+");
	let abs = |inner: &str| format!("{}{inner}{}", "abs(".repeat(60), ")".repeat(60));
	define(
		&mut c,
		&format!(
			"Define zzw(n)=Func\nIf n=0:Return 0\nReturn {}\nEndFunc",
			abs("zzw(n-1)+1")
		),
	);
	// Deeper for each call: the call at the bottom of a sum 900 tall.
	define(
		&mut c,
		&format!(
			"Define zzv(n)=Func\nIf n=0:Return 0\nReturn zzv(n-1)+{}\nEndFunc",
			sum(900)
		),
	);
	// A tall evaluation at the deepest call, for each depth up to the limit.
	define(
		&mut c,
		&format!(
			"Define zzb(n)=Func\nIf n=0:Return {}\nReturn {}\nEndFunc",
			sum(190),
			abs("zzb(n-1)")
		),
	);
	// On a stack smaller than the CAS thread's 16 MiB: no shape may overflow it.
	std::thread::scope(|s| {
		std::thread::Builder::new()
			.stack_size(12 << 20)
			.spawn_scoped(s, || {
				let mut io = Log::default();
				for t in ["zzw(127)", "zzv(127)"] {
					assert_eq!(enter(&mut c, &mut io, t), "Error: Recursion too deep", "{t}");
				}
				// No call: the parser takes 1000 terms, so the sum shows 990; a debug build of stable Rust has frames
				// large enough to stop it in the interpreter first.
				let r = enter(&mut c, &mut io, &format!("Disp {}", sum(990)));
				let shown = r == "Done" && io.lines.last().is_some_and(|l| l == "990");
				assert!(shown || r.starts_with("Error: "), "{r}");
				let all: Vec<String> = (1..=64).map(|n| enter(&mut c, &mut io, &format!("zzb({n})"))).collect();
				assert!(
					all.iter()
						.all(|r| ["190", "Error: Recursion too deep"].contains(&r.as_str())),
					"{all:?}"
				);
				assert_eq!(
					(all[0].as_str(), all[63].as_str()),
					("190", "Error: Recursion too deep")
				);
			})
			.unwrap()
			.join()
			.unwrap();
	});
}
