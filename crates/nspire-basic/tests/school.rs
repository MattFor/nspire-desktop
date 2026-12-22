//! Programs as a school course has them: loops to a root or a decimal, conditions on exact values, lists and strings.

use nspire_basic::{Io, run_entry};
use nspire_cas::GiacCas;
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

/// Defines the programs, then compares what each entry answers.
fn check(programs: &[&str], entries: &[(&str, &str)]) {
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac is not installed");
		return;
	}
	let mut cas = GiacCas::new();
	let s = DisplaySettings::default();
	let mut enter = |text: &str| {
		let entry = parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
		match run_entry(&mut cas, &entry, &s, &mut Quiet) {
			Ok(o) => to_linear(&o.display).replace('−', "-"),
			Err(e) => e.error.display(),
		}
	};
	let mut wrong = Vec::new();
	for p in programs {
		let got = enter(&p.replace('\n', "\r:"));
		if got != "Done" {
			wrong.push(format!("{p} gives {got}"));
		}
	}
	for (entry, want) in entries {
		let got = enter(entry);
		if got != *want {
			wrong.push(format!("{entry} gives {got}, not {want}"));
		}
	}
	assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn loops_to_a_root_and_conditions_on_exact_values() {
	check(
		&[
			"Define isp(n)=Func\nLocal i\nFor i,2,√(n)\nIf mod(n,i)=0\nReturn 0\nEndFor\nReturn 1\nEndFunc",
			"Define cnt(a,b,s)=Func\nLocal x,k\n0→k\nFor x,a,b,s\nk+1→k\nEndFor\nReturn k\nEndFunc",
			"Define cmp(a,b)=Func\nIf a>b Then\nReturn 1\nElse\nReturn 0\nEndIf\nEndFunc",
			"Define kth(l,k)=Func\nReturn l[k]\nEndFunc",
			"Define up(m)=Func\nLocal x,k\n0→x:0→k\nWhile x<m\nx+√(2)→x\nk+1→k\nEndWhile\nReturn k\nEndFunc",
			"Define dl(a,b,c)=Func\nLocal d\nb^2-4*a*c→d\nIf d<0 Then\nReturn 0\nElseIf d=0 Then\nReturn 1\nElse\nReturn 2\nEndIf\nEndFunc",
		],
		&[
			("isp(97)", "1"),
			("isp(91)", "0"),
			("isp(2)", "1"),
			("cnt(0,π,π/4)", "5"),
			("cnt(1,√(50),1)", "7"),
			("cnt(√(2),5,1)", "4"),
			("cmp(√(2)+√(3),π)", "1"),
			("cmp(sin(1),cos(1))", "1"),
			("cmp(ln(2),7/10)", "0"),
			("kth({10,20,30},√(9))", "30"),
			("up(10)", "8"),
			("up(π)", "3"),
			("dl(1,√(8),2)", "1"),
			("dl(1,√(7),2)", "0"),
			("dl(1,π,2)", "2"),
		],
	);
}

/// Decimals count as they are written: a step of 0.1 from 0 comes to 2 exactly.
#[test]
fn loops_with_decimal_steps_reach_their_end() {
	check(
		&[
			"Define cnt(a,b,s)=Func\nLocal x,k\n0→k\nFor x,a,b,s\nk+1→k\nEndFor\nReturn k\nEndFunc",
			"Define wh(b,s)=Func\nLocal x,k\n0→x:0→k\nWhile x≤b\nx+s→x\nk+1→k\nEndWhile\nReturn k\nEndFunc",
			"Define hit(b,s)=Func\nLocal x,k\n0.→x:0→k\nWhile x≠b and k<1000\nx+s→x\nk+1→k\nEndWhile\nReturn k\nEndFunc",
		],
		&[
			("cnt(0,1,0.1)", "11"),
			("cnt(0,0.3,0.1)", "4"),
			("cnt(0,2,0.1)", "21"),
			("cnt(0,3,0.1)", "31"),
			("cnt(1,2,0.2)", "6"),
			("cnt(1,0,-0.1)", "11"),
			("cnt(0,0.7,0.1)", "8"),
			("wh(0.3,0.1)", "4"),
			("wh(2,0.1)", "21"),
			("hit(1,0.1)", "10"),
			("hit(0.3,0.1)", "3"),
			("0.1+0.2=0.3", "true"),
			("0.1*3=0.3", "true"),
			("1.1*1.1=1.21", "true"),
			("0.3-0.2-0.1", "0."),
			("int(0.7*10)", "7."),
			("int(4.35*100)", "435."),
			("int(1.1*1.1*100)", "121."),
			("mod(1,0.1)", "0."),
			("fPart(3.7*10)", "0."),
		],
	);
}

#[test]
fn programs_on_lists_digits_and_strings() {
	check(
		&[
			"Define dig(n)=Func\nLocal s\n0→s\nWhile n>0\ns+mod(n,10)→s\nint(n/10)→n\nEndWhile\nReturn s\nEndFunc",
			"Define bin(n)=Func\nLocal s\n\"\"→s\nWhile n>0\nstring(mod(n,2))&s→s\nint(n/2)→n\nEndWhile\nReturn s\nEndFunc",
			"Define bub(l)=Func\nLocal i,j,t\nFor i,1,dim(l)-1\nFor j,1,dim(l)-i\nIf l[j]>l[j+1] Then\nl[j]→t\nl[j+1]→l[j]\nt→l[j+1]\nEndIf\nEndFor\nEndFor\nReturn l\nEndFunc",
			"Define euc(a,b)=Func\nLocal t\nWhile b≠0\nmod(a,b)→t\na→b:t→b\nb→a:t→b\nEndWhile\nReturn a\nEndFunc",
			"Define gc(a,b)=Func\nLocal t\nWhile b≠0\nb→t\nmod(a,b)→b\nt→a\nEndWhile\nReturn a\nEndFunc",
			"Define fib(n)=Func\nIf n<3\nReturn 1\nReturn fib(n-1)+fib(n-2)\nEndFunc",
			"Define col(n)=Func\nLocal k\n0→k\nLoop\nIf n=1\nExit\nwhen(mod(n,2)=0,n/2,3*n+1)→n\nk+1→k\nEndLoop\nReturn k\nEndFunc",
			"Define sq(l)=Func\nLocal i,r\nnewList(dim(l))→r\nFor i,1,dim(l)\nl[i]^2→r[i]\nEndFor\nReturn r\nEndFunc",
			"Define rev(s)=Func\nLocal i,r\n\"\"→r\nFor i,1,dim(s)\nmid(s,i,1)&r→r\nEndFor\nReturn r\nEndFunc",
			"Define hor(p,x)=Func\nLocal i,r\n0→r\nFor i,1,dim(p)\nr*x+p[i]→r\nEndFor\nReturn r\nEndFunc",
		],
		&[
			("dig(98765)", "35"),
			("bin(10)", "\"1010\""),
			("bub({3,1,2,√(5),1/2})", "{1/2,1,2,√(5),3}"),
			("gc(84,36)", "12"),
			("fib(10)", "55"),
			("col(27)", "111"),
			("sq({1,√(2),π})", "{1,2,π^2}"),
			("rev(\"abc\")", "\"cba\""),
			("hor({1,0,-2},√(2))", "0"),
		],
	);
}
