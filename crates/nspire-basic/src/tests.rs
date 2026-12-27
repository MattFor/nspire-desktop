//! Behaviour from TI's reference guide and from programs entered in TI 6.3, on the numeric engine (no Giac), so
//! every case runs everywhere.

use crate::{Draw, Io, STACK, compile, run_entry};
use nspire_cas::{Cas, Definition, GiacCas};
use nspire_math::format::DisplaySettings;
use nspire_math::{BlockKind, MathNode, parse, to_linear};

#[derive(Default)]
struct Log {
	lines: Vec<String>,
	answers: Vec<Option<String>>,
	texts: Vec<String>,
	/// Keys for getKey, oldest first.
	keys: Vec<&'static str>,
	/// The drawing screen, when there is one.
	screen: Option<Vec<Draw>>,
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

	fn draw(&mut self, what: Draw) -> bool {
		let on = self.screen.is_some();
		self.screen.get_or_insert_default().push(what);
		if !on {
			self.screen = None;
		}
		on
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
fn functions_as_ti_gives_them() {
	// TI 6.3 gave 1, 10, 3, 5.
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
		"Define t(x)=Prgm\nLocal r\nTry\n  r:={1,2}+x\nElse\n  r:=errCode\n  ClrErr\nEndTry\nDisp r\nEndPrgm",
	);
	define(
		&mut c,
		"Define u()=Prgm\nTry\n{1}+{1,2}\nElse\nPassErr\nEndTry\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "t({1,1})"), "Done");
	assert_eq!(enter(&mut c, &mut io, "t({1,2,3})"), "Done");
	assert_eq!(io.lines, ["{2,3}", "240"]);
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
	// On a stack as large as the desktop's CAS thread TI's 255 active calls run, and no more.
	define(
		&mut c,
		"Define zzr(n)=Func\nIf n=0:Return 0\nReturn zzr(n-1)+1\nEndFunc",
	);
	let answers = std::thread::scope(|s| {
		std::thread::Builder::new()
			.stack_size(STACK)
			.spawn_scoped(s, || {
				let mut io = Log::default();
				["deep(1)", "zzr(254)", "zzr(255)"].map(|t| enter(&mut c, &mut io, t))
			})
			.unwrap()
			.join()
			.unwrap()
	});
	let refused = "Error: Recursion too deep";
	assert_eq!(answers, [refused, "254", refused]);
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
	// TI 6.3 echoes `Request "Width",wd` as `Width 7`.
	let mut io = Log {
		answers: vec![Some("7".into())],
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut io, "Request \"Width\",wd"), "Done");
	assert_eq!(io.lines, ["Width 7"]);
	// A function may not ask: TI 6.3 refuses Wait at Define; Request, RequestStr and Text the same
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
	let e = run_entry(&mut c, &parse("spin()").unwrap(), &DisplaySettings::default(), &mut io).unwrap_err();
	assert_eq!((e.error.code(), e.program.as_deref()), (180, Some("spin")));
	assert!(e.line.is_some());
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
fn an_element_of_a_local_list_answers_as_the_whole_list_does() {
	let mut c = cas();
	let mut io = Log::default();
	let lists = [
		"{4,−1/3,12}",
		"{2.5,−0.125,3.}",
		"{7,0.5,1/3}",
		"{1.ᴇ300,2.5,3.}",
		"{x,2,3}",
		"{2,_,3}",
		"{\"a\",1,2}",
	];
	let uses = [
		"L[1]",
		"L[2]/7",
		"L[i]+1/3",
		"L[i+1]",
		"L[4]",
		"L[0]",
		"L[1.]",
		"{L[3],L[1]}",
		"L[k]|k=2",
		"string(L[2])",
		"seq(L[k],k,1,3)",
		"L[L[2]]",
	];
	for list in lists {
		for used in uses {
			let local = used.replace('L', "l");
			define(
				&mut c,
				&format!("Define p()=Func\nLocal l,i\nl:={list}\ni:=2\nReturn {local}\nEndFunc"),
			);
			let whole = used.replace('L', list).replace("[i", "[2");
			assert_eq!(
				enter(&mut c, &mut io, "p()"),
				enter(&mut c, &mut io, &whole),
				"{list}: {used}"
			);
		}
	}
	define(
		&mut c,
		"Define m()=Func\nLocal l\nl:=[[1,2,3][4,5,6]]\nReturn l[2,3]*10+l[1,2]\nEndFunc",
	);
	assert_eq!(enter(&mut c, &mut io, "m()"), "62");
	// A definition keeps the list as it was written.
	define(
		&mut c,
		"Define keeps()=Prgm\nLocal l\nl:={4,5,6}\nDefine h(t)=t*l[2]\nEndPrgm",
	);
	assert_eq!(enter(&mut c, &mut io, "keeps()"), "Done");
	let Some(Definition::Function { body, .. }) = c.definition("h") else {
		panic!("h is not a function")
	};
	assert_eq!(to_linear(body), "t*{4,5,6}[2]");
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
	// A program's own Define gives the access too.
	define(
		&mut c,
		"Define mk()=Prgm\nDefine LibPriv lq(x)=x+1\nDefine lr(x)=x\nEndPrgm",
	);
	enter(&mut c, &mut Log::default(), "mk()");
	let access = |c: &GiacCas, n: &str| c.variables().into_iter().find(|v| v.0 == n).map(|v| v.2);
	assert_eq!(access(&c, "lp"), Some(Some(nspire_math::LibraryAccess::Public)));
	assert_eq!(access(&c, "lq"), Some(Some(nspire_math::LibraryAccess::Private)));
	assert_eq!(access(&c, "lr"), Some(None));
	// A refused Define changes nothing.
	enter(&mut c, &mut Log::default(), "Lock lq");
	let refused = enter(&mut c, &mut Log::default(), "Define lq(x)=x");
	assert!(refused.contains("locked"), "{refused}");
	assert_eq!(access(&c, "lq"), Some(Some(nspire_math::LibraryAccess::Private)));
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
		"Define dp()=Prgm\nDisp expand((a+1)^2)\nDefine g(t)=t+1\nDisp g(2)\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "sq(y+1)"), "(y+1)^2");
	assert_eq!(enter(&mut c, &mut io, "sq(3)+sq(√(2))"), "11");
	assert_eq!(enter(&mut c, &mut io, "dp()"), "Done");
	assert_eq!(io.lines, ["a^2+2*a+1", "3"]);
	assert_eq!(enter(&mut c, &mut io, "seq(sq(k),k,1,4)"), "{1,4,9,16}");
	// Σ and d() bind their variable over a local's value; solve() takes the value (TI 6.3: "Argument must be a
	// variable name").
	define(&mut c, "Define sm(n)=Func\nLocal k\nk:=2\nReturn Σ(k,k,1,n*k)\nEndFunc");
	assert_eq!(enter(&mut c, &mut io, "sm(2)"), "10");
	define(&mut c, "Define dd(p)=Func\nLocal x\nx:=3\nReturn d(x^p,x)\nEndFunc");
	assert_eq!(enter(&mut c, &mut io, "dd(2)"), "6");
	define(
		&mut c,
		"Define sv(a)=Prgm\nLocal x,y\nx:=5\ny:=6\nDisp solve(x+y=a and x-y=0,x,y)\nEndPrgm",
	);
	assert_eq!(
		enter(&mut c, &mut io, "sv(4)"),
		"Error: Argument must be a variable name."
	);
	// A local without a value is no free name (TI 6.3: 140).
	define(&mut c, "Define su()=Func\nLocal x\nReturn solve(x+1=0,x)\nEndFunc");
	assert_eq!(
		enter(&mut c, &mut io, "su()"),
		"Error: Argument must be a variable name."
	);
	define(
		&mut c,
		"Define dv()=Prgm\nLocal n\nn:=5\nDelVar n\nDisp n\nDrawLine √(2),π,1,1\nEndPrgm",
	);
	let mut drawn = Log {
		screen: Some(Vec::new()),
		..Log::default()
	};
	assert_eq!(enter(&mut c, &mut drawn, "dv()"), "Done");
	assert_eq!(drawn.lines, ["5"]);
	assert_eq!(drawn.screen, Some(vec![Draw::Line((1, 3), (1, 1))]));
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
	// Only the variable argument of seq(), solve() and the like binds a name; TI gives 9, 1, "he".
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

/// Lines of a program that show one value each, on their own.
fn shows(c: &mut GiacCas, setup: &str, lines: &[&str]) -> Vec<String> {
	let mut io = Log::default();
	let body: Vec<String> = lines
		.iter()
		.map(|l| format!("Try\n{l}\nElse\nDisp \"err\",errCode\nEndTry"))
		.collect();
	define(c, &format!("Define zp()=Prgm\n{setup}\n{}\nEndPrgm", body.join("\n")));
	// A debug build needs more stack than a test thread has.
	std::thread::scope(|s| {
		let run = || enter(c, &mut io, "zp()");
		let answer = std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, run);
		assert_eq!(answer.unwrap().join().unwrap(), "Done");
	});
	io.lines
}

#[test]
fn bound_names_leave_the_locals_alone() {
	// TI 6.3's answers with a local x=2; the problem's own x must not matter.
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac not installed");
		return;
	}
	let mut c = GiacCas::new();
	enter(&mut c, &mut Log::default(), "x:=7");
	enter(&mut c, &mut Log::default(), "k:=9");
	let (cases, expected): (Vec<_>, Vec<_>) = [
		("Disp zeros(x^2-4,x)", "{−2,2}"),
		("Disp zeros(t^2-x,t)", "{−√(2),√(2)}"),
		("Disp nSolve(x^2=9,x)", "3."),
		("Disp taylor(x^2,x,3)", "4"),
		("Disp tangentLine(x^2,x,1)", "3"),
		("Disp factor(x^2-4,x)", "0"),
		("Disp expand((x+1)^2,x)", "9"),
		("Disp solve(x^2=4,x)", "err 140"),
		("Disp fMin(x^2,x)", "err 140"),
		("Disp d(x^3,x),d(x^3,x,2)", "12 12"),
		("Disp nDeriv(x^2,x)", "4."),
		("Disp linSolve(x+y=3 and x-y=1,{x,y})", "{2,1}"),
		("Disp ∫(x^2,x)", "8/3"),
		("Disp ∫(x^2,x,0,3)", "9"),
		("Disp limit(x^2,x,3)", "9"),
		("Disp nInt(x,x,0,x)", "2."),
		("Disp avgRC(x^2,x,1)", "5"),
		("Disp polyRoots(x^2-4,x)", "{−2,2}"),
		("Local x:Disp x", "2"),
		("Disp when(true,1,u),piecewise(2,1>2,x,true,u)", "1 2"),
		("Disp seq(when(k>2,1,0),k,1,3)", "{0,0,1}"),
		("Disp when(x7>0,1,2)|x7=3", "1"),
		("Disp x|x=5", "5"),
		("Disp t|t=x", "2"),
		("Disp x^2|x>0,x^2|x<0", "4 4"),
		("Disp x*u|u=7 and x=1", "7"),
		("Disp k,k|k=x,k^2|k<0", "9 2 undef"),
		("Disp x", "2"),
	]
	.into_iter()
	.unzip();
	assert_eq!(shows(&mut c, "Local x,u\nx:=2", &cases), expected);
	let (cases, expected): (Vec<_>, Vec<_>) = [
		("For i,1,zq:EndFor", "err 260"),
		("For zi,zi,3:EndFor", "err 190"),
		("zj+1→zj", "err 190"),
	]
	.into_iter()
	.unzip();
	assert_eq!(shows(&mut c, "", &cases), expected);
}

#[test]
fn values_and_errors_as_ti_gives_them() {
	let mut c = cas();
	let (cases, expected): (Vec<_>, Vec<_>) = [
		("Disp u+1", "err 960"),
		("u[1]:=3:Disp u", "{3}"),
		("If {true,false}:Disp \"no\"", ""),
		("If [true,true]:Disp \"yes\"", "yes"),
		("Disp getType(u),getType(n),getType(s),getType({1})", "err 140"),
		("Local w:Disp getType(w),getType(n),getType(s)", "NONE NUM STR"),
		("Local m:m:=[[1,2][3,4]]:m[1]:=[7,8]:Disp m", "[[7,8][3,4]]"),
		("m[2]:={7,8}", "err 260"),
		("m[2]:=[7,8,9]", "err 230"),
		("m[1,0]:=2", "err 350"),
		("setMode(5,4)", "err 260"),
		("Disp getMode(9)", "err 260"),
		("Disp expr(\"zz9:=7\")", "err 410"),
		("Disp #s,expr(s),expr(s&\"+1\")", "4 4 5"),
		("#s:=6:Disp n", "6"),
		("expr(\"7→\"&s):Disp n", "7"),
		("For i,1,2,0:EndFor", "err 260"),
		("For i,\"a\",3:EndFor", "err 260"),
		("Disp setMode(5,2)", "1"),
		("setMode(5,1):Disp {1,2}+{1,2,3}", "err 240"),
		("Disp errCode", "0"),
		("n:=5:Disp n(3)", "err 750"),
		("setMode(5,2):Disp setMode({5,1})", "{5,2}"),
	]
	.into_iter()
	.unzip();
	let expected: Vec<&str> = expected.into_iter().filter(|e: &&str| !e.is_empty()).collect();
	assert_eq!(shows(&mut c, "Local n,s,u\nn:=4\ns:=\"n\"", &cases), expected);
}

/// TI's answers of 2026-12-27.
#[test]
fn a_text_names_the_variable_to_store() {
	let mut c = cas();
	for (text, want) in [
		("#(\"a1\"):=5", "5"),
		("a1", "5"),
		("6→#(\"a\"&string(2))", "6"),
		("a2", "6"),
		("#(\"a1\")+#(\"a\"&string(2))", "11"),
	] {
		assert_eq!(enter(&mut c, &mut Log::default(), text), want, "{text}");
	}
	assert!(enter(&mut c, &mut Log::default(), "#(\"1a\"):=5").starts_with("Error: "));
}

#[test]
fn conditions_in_a_function_body() {
	// TI 6.3's answers, in this order in one problem.
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac not installed");
		return;
	}
	let mut c = GiacCas::new();
	for (entry, want) in [
		("zx:=3", "3"),
		("Define zf(a)=Func:Local b:b:=a^2|a=5:Return b+a:EndFunc", "Done"),
		("zf(2)", "27"),
		("Define zg(a)=Func:Return zx^2+a|zx=5:EndFunc", "Done"),
		("zg(2)", "27"),
		("Define zh(a)=Func:Local b:b:=2:Return b^2|b>0:EndFunc", "Done"),
		("zh(1)", "4"),
		("Define zk(a)=Func:Local b:b:=2:Return b^2|b<0:EndFunc", "Done"),
		("zk(1)", "4"),
		("Define zm(a)=Func:Local b:b:=2:Return a*b|b=7 and a=b:EndFunc", "Done"),
		("zm(1)", "14"),
		(
			"Define zn(a)=Func:Local b:b:=2:Return zg(a)+b|zx=5 and b=1:EndFunc",
			"Done",
		),
		("zn(1)", "27"),
		("zx", "3"),
	] {
		assert_eq!(enter(&mut c, &mut Log::default(), entry), want, "{entry}");
	}
}

#[test]
fn a_try_block_and_the_ends_of_programs() {
	let mut c = cas();
	define(&mut c, "Define st()=Prgm\nStop\nEndPrgm");
	let mut io = Log::default();
	define(
		&mut c,
		"Define zp()=Prgm\nTry\nst()\nElse\nDisp \"else\",errCode\nEndTry\nDisp \"end\"\nEndPrgm",
	);
	assert_eq!(enter(&mut c, &mut io, "zp()"), "Done");
	assert_eq!(io.lines, ["else 0", "end"]);
	define(
		&mut c,
		"Define zp()=Prgm\nTry\nGoto a\nElse\nDisp \"else\"\nEndTry\nEndPrgm",
	);
	assert_eq!(enter(&mut c, &mut io, "zp()"), "Error: Invalid in Try..EndTry");
	define(
		&mut c,
		"Define zp()=Prgm\nTry\nGoto a\nElse\nEndTry\nDisp \"no\"\nLbl a\nEndPrgm",
	);
	assert_eq!(enter(&mut c, &mut io, "zp()"), "Error: Invalid in Try..EndTry");
	assert_eq!(io.lines.len(), 2);
	define(
		&mut c,
		"Define zp()=Prgm\nTry\nStop\nElse\nDisp errCode\nGoto a\nEndTry\nDisp \"no\"\nLbl a\nEndPrgm",
	);
	assert_eq!(enter(&mut c, &mut io, "zp()"), "Done");
	assert_eq!(io.lines.split_off(2), ["0"]);
}

#[test]
fn a_function_may_call_itself_in_a_branch_of_when() {
	let mut c = cas();
	define(&mut c, "Define fa(n)=Func\nReturn when(n=0,1,n*fa(n-1))\nEndFunc");
	define(
		&mut c,
		"Define fb(n)=Func\nReturn piecewise(1,n=0,n*fb(n-1),n>0)\nEndFunc",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "fa(5)"), "120");
	assert_eq!(enter(&mut c, &mut io, "fb(5)"), "120");
	assert_eq!(enter(&mut c, &mut io, "fb(−1)"), "undef");
}

#[test]
fn an_index_runs_a_stored_function_for_each_value() {
	let mut c = cas();
	define(&mut c, "Define g(n)=Func\nIf n>2:Return 1\nReturn n\nEndFunc");
	let mut io = Log::default();
	enter(&mut c, &mut io, "k:=9");
	assert_eq!(enter(&mut c, &mut io, "seq(g(k),k,1,4)"), "{1,2,1,1}");
	assert_eq!(enter(&mut c, &mut io, "seq(g(k)+k,k,5,1,−2)"), "{6,4,2}");
	assert_eq!(enter(&mut c, &mut io, "Σ(g(k)/2,k,1,4)"), "5/2");
	assert_eq!(enter(&mut c, &mut io, "seq(seq(g(i*k),i,1,2),k,1,2)"), "[[1,2][2,1]]");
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
	// A document's program doubles a string 31 times; it ends with TI's memory error, at once.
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
	// Break must not wait for a long engine step (a double integral takes seconds in Giac).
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
	// TI 6.3 gives "" for getKey() on the entry line.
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
	// On a smaller stack than an entry gets: no shape may overflow it.
	std::thread::scope(|s| {
		std::thread::Builder::new()
			.stack_size(STACK - (4 << 20))
			.spawn_scoped(s, || {
				let mut io = Log::default();
				for t in ["zzw(255)", "zzv(255)"] {
					assert_eq!(enter(&mut c, &mut io, t), "Error: Recursion too deep", "{t}");
				}
				// No call: the parser takes 1000 terms, so the sum shows 990; a debug build of stable Rust has frames
				// large enough to stop it in the interpreter first.
				let r = enter(&mut c, &mut io, &format!("Disp {}", sum(990)));
				let shown = r == "Done" && io.lines.last().is_some_and(|l| l == "990");
				assert!(shown || r.starts_with("Error: "), "{r}");
				// Sixteen functions of 900 terms, each in the next.
				define(&mut c, &format!("Define zzc1(x)=x+{}", sum(900)));
				for i in 2..=16 {
					define(&mut c, &format!("Define zzc{i}(x)=zzc{}(x)+{}", i - 1, sum(900)));
				}
				define(&mut c, "Define zzg(n)=Func\nReturn zzc16(n)\nEndFunc");
				assert_eq!(enter(&mut c, &mut io, "zzg(1)"), "14401");
				// These tests have no engine for it.
				assert_eq!(enter(&mut c, &mut io, "zzg(y)"), "Error: Internal error");
				let depths = (1..=256).step_by(15);
				let all: Vec<String> = depths.map(|n| enter(&mut c, &mut io, &format!("zzb({n})"))).collect();
				assert!(
					all.iter()
						.all(|r| ["190", "Error: Recursion too deep"].contains(&r.as_str())),
					"{all:?}"
				);
				assert_eq!(
					(all[0].as_str(), all[17].as_str()),
					("190", "Error: Recursion too deep")
				);
			})
			.unwrap()
			.join()
			.unwrap();
	});
}

/// Runs `body` as a program with a drawing screen; what it drew and what it showed.
fn draws(body: &str) -> (Vec<Draw>, Vec<String>, String) {
	let mut c = cas();
	define(&mut c, &format!("Define p()=Prgm\n{body}\nEndPrgm"));
	let mut io = Log {
		screen: Some(Vec::new()),
		..Log::default()
	};
	let r = enter(&mut c, &mut io, "p()");
	(io.screen.unwrap_or_default(), io.lines, r)
}

#[test]
fn drawing_commands_give_pixels() {
	let (d, lines, r) = draws(
		"Local x\nx:={10,20,30.4}\nDrawLine 1/3,1.4,10.5,−3\nFillRect 1,2,3,4\nDrawPoly x,{1,2,3}\nFillPoly 0,0,9,0,9,9\nDrawArc 1,2,30,40,0,90\nSetColor 255,0,7\nSetPen 2,3\nPlotXY 5,6,13\nDrawText 7,8,\"n=\",dim(x)\nDisp \"later\"\nClear\nClear 1,2,3,4\nUseBuffer\nPaintBuffer",
	);
	assert_eq!((r.as_str(), lines), ("Done", vec!["later".to_owned()]));
	assert_eq!(
		d,
		[
			Draw::Line((0, 1), (11, -3)),
			Draw::Rect((1, 2), (3, 4), true),
			Draw::Poly(vec![(10, 1), (20, 2), (30, 3)], false),
			Draw::Poly(vec![(0, 0), (9, 0), (9, 9)], true),
			Draw::Arc((1, 2), (30, 40), (0, 90), false),
			Draw::Color(255, 0, 7),
			Draw::Pen(2, 3),
			Draw::Plot((5, 6), 13),
			Draw::Text((7, 8), vec![MathNode::Str("n=".into()), MathNode::int(3)]),
			Draw::Clear(None),
			Draw::Clear(Some(((1, 2), (3, 4)))),
			Draw::UseBuffer,
			Draw::PaintBuffer,
		]
	);
	// SetWindow puts the origin at the bottom left; four zeros give the pixels back.
	let (d, ..) = draws(
		"SetWindow 0,159,0,106\nDrawLine 0,0,159,106\nFillRect 0,0,1,2\nDrawCircle 1,1,3\nSetWindow 0,0,0,0\nDrawLine 0,0,1,1",
	);
	assert_eq!(
		d,
		[
			Draw::Window,
			Draw::Line((0, 212), (318, 0)),
			Draw::Rect((0, 208), (2, 4), true),
			Draw::Arc((-4, 204), (12, 12), (0, 360), false),
			Draw::Window,
			Draw::Line((0, 0), (1, 1)),
		]
	);
}

#[test]
fn drawing_errors_have_tis_codes() {
	for (body, code) in [
		("Clear 1,2", 1420),
		("DrawRect 1,1,−1,1", 1470),
		("FillCircle 1,1,−1", 1480),
		("PlotXY 1,1,14", 1490),
		("SetColor 256,0,0", 1500),
		("SetPen 1,4", 1510),
		("SetPen 0,1", 1520),
		("DrawPoly {1,2},{1}", 1530),
		("SetWindow 1,0,0,1", 1540),
		("DrawLine 3000000000,1,1,1", 1550),
		("DrawLine \"a\",1,1,1", 210),
		("DrawLine 1,1,1,1\nRequest \"a\",b", 1440),
		("DrawLine 1,1,1,1\nRequestStr \"a\",b", 1450),
		("DrawLine 1,1,1,1\nText \"a\"", 1460),
	] {
		let (_, lines, _) = draws(&format!("Try\n{body}\nElse\nDisp errCode\nEndTry"));
		assert_eq!(lines, [code.to_string()], "{body}");
	}
	// Without a screen: TI's computer view.
	let mut c = cas();
	define(&mut c, "Define p()=Prgm\nDrawLine 1,1,2,2\nEndPrgm");
	assert_eq!(
		enter(&mut c, &mut Log::default(), "p()"),
		"Error: Draw commands are only available on the handheld and in handheld view on desktop"
	);
	let e = compile(&["DrawLine 1,2,3".to_owned()]).unwrap_err();
	assert_eq!(e.error.code(), 930);
}

#[test]
fn set_mode_lasts_until_the_program_ends() {
	let mut c = cas();
	define(&mut c, "Define inner()=Prgm\nsetMode(1,16)\nDisp 1/3.\nEndPrgm");
	define(
		&mut c,
		"Define outer()=Prgm\nLocal m\nm:=getMode(0)\nDisp setMode(1,17),1/3.\ninner()\nDisp 1/3.\nDisp setMode({1,4,2,2})\nDisp 1/3.,getMode(2)\nsetMode(m)\nDisp 1/3.\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "outer()"), "Done");
	assert_eq!(
		io.lines,
		["7 0.333", "0.33", "0.333", "{1,17,2,1}", "0.333 2", "0.333333"]
	);
	assert_eq!(enter(&mut c, &mut io, "1/3."), "0.333333");
}

#[test]
fn commands_work_on_locals() {
	let mut c = cas();
	define(
		&mut c,
		"Define p()=Prgm\nLocal l,k,m,n\nl:={3,1,2}\nk:={7,8,9}\nm:=[[1,2][3,4]]\nn:=5\nSortA l,k\nDisp l,k\nSortD l\nDisp l\nFill n,m\nDisp m\nCopyVar l,k\nDisp k\nLock n\nn:=6\nLock n\nDisp n\nEndPrgm",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "p()"), "Done");
	assert_eq!(io.lines, ["{1,2,3} {8,9,7}", "{3,2,1}", "[[5,5][5,5]]", "{3,2,1}", "6"]);
	assert!(c.definitions().iter().all(|(n, _)| n == "p"), "{:?}", c.definitions());
}

#[test]
fn functions_under_a_local_name_stay_local() {
	// TI's Program Editor guide: a subroutine inside its program, and a function that defines one of its own.
	let mut c = cas();
	define(
		&mut c,
		"Define s1()=Prgm\nLocal s2\nDefine s2(x,y)=Prgm\nDisp x,y\nEndPrgm\nFor i,1,2,1\ns2(i,i*1000)\nEndFor\nEndPrgm",
	);
	define(
		&mut c,
		"Define f()=Func\nLocal g\nDefine g(t)=t+1\nReturn g(3)*g(1)\nEndFunc",
	);
	let mut io = Log::default();
	assert_eq!(enter(&mut c, &mut io, "s1()"), "Done");
	assert_eq!(io.lines, ["1 1000", "2 2000"]);
	assert_eq!(enter(&mut c, &mut io, "f()"), "8");
	let names: Vec<String> = c.definitions().into_iter().map(|(n, _)| n).collect();
	assert_eq!(names, ["s1", "f", "i"]);
	define(&mut c, "Define b()=Func\nDefine g(t)=t+1\nReturn g(3)\nEndFunc");
	assert_eq!(
		enter(&mut c, &mut io, "b()"),
		"Error: Invalid in a function or current expression"
	);
}

/// A program that stores a global `sum` would take `sum` away from the problem. TI refuses the name at `Define`,
/// also for a local; one that a document of an older version of the app has still runs.
#[test]
fn a_program_stores_no_built_in_name() {
	let mut c = cas();
	let mut io = Log::default();
	for body in ["5→sum", "Local sum", "For sum,1,3\r:EndFor", "sum[1]:=5"] {
		let entry = format!("Define p()=Prgm\r:{body}\r:EndPrgm");
		assert_eq!(enter(&mut c, &mut io, &entry), "Error: Missing (", "{body}");
	}
	let old = |lines: &str| Definition::Program {
		kind: BlockKind::Prgm,
		params: Vec::new(),
		lines: lines.split('\n').map(str::to_owned).collect(),
	};
	let s = DisplaySettings::default();
	c.define("p", old("5→sum"), &s).unwrap();
	c.define("q", old("Local sum\n5→sum\nDisp sum"), &s).unwrap();
	assert_eq!(enter(&mut c, &mut io, "p()"), "Error: Missing (");
	assert_eq!(enter(&mut c, &mut io, "q()"), "Done");
	assert_eq!(io.lines, ["5"]);
	assert_eq!(enter(&mut c, &mut io, "sum({1,2})"), "3");
}

/// TI's answers: the value of the last statement that ran, also of a store.
#[test]
fn loops_run_on_the_entry_line() {
	let mut c = cas();
	let mut io = Log::default();
	for (entry, answer) in [
		("For i,1,3:b:=i:EndFor", "3"),
		("b", "3"),
		("i", "4"),
		("While b<5:b:=b+1:EndWhile", "5"),
		("For i,1,3:EndFor", "Done"),
		("For i,1,3:i^2:EndFor", "9"),
		("1:2:For i,1,3:i:EndFor", "3"),
		("0→s:For k,1,5:s+k→s:EndFor:s", "15"),
		("If 1=1 Then:7:EndIf", "7"),
		("If 1=2 Then:7:Else:8:EndIf", "8"),
		("If 1=2 Then:7:EndIf", "Done"),
		("If b>1/2 and b<9 Then:\"yes\":ElseIf b=9 Then:9:EndIf", "\"yes\""),
		("If 1=1:7", "7"),
		("Loop:b:=b+1:If b>15:Exit:EndLoop", "16"),
		("Try:1/0:Else:5:EndTry", "undef"),
		("For j,1,2:Disp j:EndFor", "Done"),
	] {
		assert_eq!(enter(&mut c, &mut io, entry), answer, "{entry}");
	}
	assert!(enter(&mut c, &mut io, "For k,1,3").starts_with("Error"));
	assert!(enter(&mut c, &mut io, "Exit").starts_with("Error"));
}

#[test]
fn a_program_takes_an_empty_place_and_several_lists() {
	let mut c = cas();
	let mut io = Log::default();
	for (entry, answer) in [
		(
			"Define p(l,c)=Prgm:OneVar l,,c,{1}:Disp stat.n:OneVar 2,l,2*l:Disp stat.n:EndPrgm",
			"Done",
		),
		("p({1,2,3},{1,1,2})", "Done"),
	] {
		assert_eq!(enter(&mut c, &mut io, entry), answer, "{entry}");
	}
	assert_eq!(io.lines, ["2.", "3."]);
}
