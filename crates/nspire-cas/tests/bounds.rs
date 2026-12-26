//! Bounds of the unknown in solve: beside the equation with `and`, and after `|`.

use nspire_cas::{Cas, GiacCas, locate_giac};
use nspire_math::{Notation, PrintOptions, format::DisplaySettings, parse, to_linear_with};

fn answers(entries: &[&str]) -> Vec<String> {
	let mut cas = GiacCas::new();
	cas.set_timeout(std::time::Duration::from_secs(300));
	let plain = PrintOptions {
		notation: Notation::Plain,
		explicit_fractions: true,
	};
	let mut answer = |entry: &&str| match cas.evaluate(&parse(entry).expect("parses"), &DisplaySettings::default()) {
		Ok(o) => to_linear_with(&o.display, &plain).replace('\u{2212}', "-"),
		Err(e) => e.to_string(),
	};
	entries.iter().map(&mut answer).collect()
}

fn check(rows: &[(&str, &str)]) {
	if locate_giac().is_none() {
		return;
	}
	let entries: Vec<&str> = rows.iter().map(|r| r.0).collect();
	let got = answers(&entries);
	let bad = rows.iter().zip(got).filter(|(r, got)| r.1 != got);
	let bad: Vec<String> = bad
		.map(|((e, want), got)| format!("{e} gives {got}, not {want}"))
		.collect();
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Each equation with the same bounds in both places.
#[test]
fn a_bound_counts_the_same_beside_the_equation_and_after_the_bar() {
	if locate_giac().is_none() {
		return;
	}
	let rows = [
		("x^3=abs(x+2)", "x>0", "x=1.52138"),
		("(x-1)^3=abs(x+2)", "x>1", "x=2.6717"),
		("x^3=abs(x)+1", "x>-1 and x<3", "x=1.32472"),
		("x^3=abs(x)+1", "x≥1 and x≠2", "x=1.32472"),
		("x^3=abs(x)+1", "x≤0", "false"),
		("x^2=4", "x>0", "x=2"),
		("sin(x)=x/3", "x>-1 and x<3", "x=0. or x=2.27886"),
		("sin(x)=0", "x≠2 and x≥0 and x<4", "x=0 or x=π"),
		("floor(x)=2", "x>0", "2≤x<3"),
		("floor(x)=2", "0≤x≤2", "x=2"),
		("sign(x)=1", "0≤x≤2", "0<x≤2"),
		("abs(x)=x", "x≠2", "x≥0 and x≠2"),
		("abs(x)/x=1", "x≥0", "x>0"),
		("mod(x,3)=1", "x>1 and x<-1", "false"),
		("x=x", "1<x", "x>1"),
	];
	let entries: Vec<String> = (rows.iter())
		.flat_map(|(e, b, _)| [format!("solve({e} and {b},x)"), format!("solve({e},x)|{b}")])
		.collect();
	let got = answers(&entries.iter().map(String::as_str).collect::<Vec<_>>());
	let wanted = rows.iter().flat_map(|r| [r.2, r.2]);
	let bad = entries
		.iter()
		.zip(got)
		.zip(wanted)
		.filter(|((_, got), want)| got != want);
	let bad: Vec<String> = bad
		.map(|((e, got), want)| format!("{e} gives {got}, not {want}"))
		.collect();
	assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn an_equation_with_a_root_without_a_form_has_its_decimals() {
	check(&[
		("solve(x^3=abs(x+2),x)", "x=1.52138"),
		("solve(x^2=4 and x>0,x)|x<1", "false"),
		("zeros(x^2-4,x)|x>1 and x<-1", "{}"),
	]);
}

#[test]
fn an_absolute_value_is_its_own_argument_on_a_whole_range() {
	check(&[
		("solve(abs(a*x)=a*x,x)", "x≥0 and a>0 or x≤0 and a<0 or a=0"),
		("solve(abs(a*x)=-a*x,x)", "x≥0 and a<0 or x≤0 and a>0 or a=0"),
		("solve(√(a^2*x^2)=a*x,x)", "x≥0 and a>0 or x≤0 and a<0 or a=0"),
		("solve(abs(a*x-1)=a*x-1,x)", "x≥1/a and a>0 or x≤1/a and a<0"),
		("solve(abs(x-a)-(x-a)=0,x)", "x≥a"),
		("solve(abs(x^2-1)=x^2-1,x)", "x≤-1 or x≥1"),
		("solve(abs(ln(x))=ln(x),x)", "x≥1"),
		("solve(abs(x)=x,x)|x≠0", "x>0"),
		("solve(√(x)=x,x)", "x=0 or x=1"),
		("solve(√(x^4)=x^2,x)", "true"),
	]);
}

/// The engine calls the first two true or false for every number.
#[test]
fn an_equation_that_holds_in_places_is_neither_true_nor_false() {
	check(&[
		("solve(2*√(a^2*x^2)=2*a*x,x)", "2*√(a^2*x^2)=2*a*x"),
		("solve(3*√(a*x)=3*√(a)*√(x),x)", "3*√(a*x)=3*√(a)*√(x)"),
		("solve(sin(x)^2+cos(x)^2=1,x)", "true"),
		("solve((a+x)^2=a^2+2*a*x+x^2,x)", "true"),
		("solve(1.6ᴇ-19*x=3.2ᴇ-17,x)", "x=200."),
	]);
}

#[test]
fn a_system_with_a_decimal_leaves_out_the_point_that_is_not_real() {
	check(&[
		("solve({y=√(x),x^2=2.25},{x,y})", "x=1.5 and y=1.22474"),
		("zeros({y-√(x),x^2-2.25},{x,y})", "[1.5,1.22474]"),
		("solve({y=ln(x),x^2=2.25},{x,y})", "x=1.5 and y=0.405465"),
		("solve({y=√(x),x=-1.5},{x,y})", "false"),
	]);
}

/// y=√(x) and y=a has no solution for a<0.
#[test]
fn systems_of_roots_with_a_letter_say_for_which_numbers_they_have_solutions() {
	check(&[
		("solve({y=√(x),y=a},{x,y})", "x=a^2 and y=a and a≥0"),
		(
			"solve({y=√(x),y=a*x},{x,y})",
			"x=0 and y=0 or x=(1/a)^2 and y=1/a and a>0",
		),
		("solve({√(x)+√(y)=a,x=y},{x,y})", "x=(a^2)/4 and y=(a/2)^2 and a≥0"),
		("solve({√(x)=y+a,y=1},{x,y})", "x=(a+1)^2 and y=1 and a+1≥0"),
		("zeros({y-√(x),y-a},{x,y})", "[piecewise(a^2,a≥0),piecewise(a,a≥0)]"),
		("solve({y=√(x),x=a^2},{x,y})", "x=a^2 and y=abs(a)"),
		("solve({p=√(q),q=r^2},{p,q})", "p=abs(r) and q=r^2"),
		("solve({y=√(x),y=2},{x,y})", "x=4 and y=2"),
	]);
}

#[test]
fn a_family_with_a_hole_is_cut_to_the_bounds() {
	check(&[
		("solve(sin(1/x)=0,x)|0.2≤x≤1", "x=1/π"),
		("solve(sin(1/x)=0 and 1/10≤x≤1,x)", "x=1/π or x=1/(2*π) or x=1/(3*π)"),
		("solve(tan(1/x)=0,x)|0.2<x", "x=1/π"),
		("solve(x*sin(π/x)=0,x)|1/3≤x≤4", "x=1 or x=1/2 or x=1/3"),
	]);
}

/// The engine takes a bound for one more equation: an error, or solutions that are lost.
#[test]
fn a_system_takes_its_bounds_from_both_places() {
	let rows = [
		("x+y=5", "x-y=1", "x>0", "x=3 and y=2"),
		("y=x^2", "y=2*x", "x≥0", "x=0 and y=0 or x=2 and y=4"),
		("y=x^2", "y=x+2", "-1≤x≤5", "x=-1 and y=1 or x=2 and y=4"),
		("y=ℯ^(x)", "y=2-x", "x>0", "x=0.442854 and y=1.55715"),
		("y=√(x)", "x+y=6", "x≥0", "x=4 and y=2"),
		("x+y=5", "x*y=6", "x<y", "x=2 and y=3"),
		("x+y=5", "x*y=6", "x≠2", "x=3 and y=2"),
		("x+y=5", "x*y=6", "x>0 and y>2", "x=2 and y=3"),
		("y=tan(x)", "y=1-cos(x)", "0≤x≤π", "x=0. and y=0."),
		("y=abs(3*x-3)", "y=x^3", "x<6", "x=0.817732 and y=0.546805"),
	];
	let entry = |(a, b, c, want)| {
		[
			(format!("solve({a} and {b} and {c},{{x,y}})"), want),
			(format!("solve({{{a},{b}}},{{x,y}})|{c}"), want),
		]
	};
	let rows: Vec<(String, &str)> = rows.into_iter().flat_map(entry).collect();
	check(&rows.iter().map(|(e, want)| (e.as_str(), *want)).collect::<Vec<_>>());
	check(&[
		("solve(√(x^2+1)=3 and x<0,x)", "x=-2*√(2)"),
		("solve(√(x^2-5*x)=4 and x<0,x)", "x=(-(√(89)-5))/2"),
		("solve(x+y=5 and x>0,{x,y})", "x=5-@c1 and y=@c1 and 5-@c1>0"),
		("zeros({y-tan(x),y-(1-cos(x))},{x,y})|2≤x≤5", "[4.13756,1.54369]"),
		("zeros({x^2+y^2-4,y-x^3},{x=1,y})", "[1.17422,1.61901]"),
	]);
}

#[test]
fn a_system_has_no_points_where_its_equations_are_not_real() {
	check(&[
		("solve({y=(x-3)*√(x-5),y=0},{x,y})", "x=5 and y=0"),
		("solve({y=(x+5)*ln(x),y=0},{x,y})", "x=1 and y=0"),
		("solve({y=√(x-√(2)),y=0},{x,y})", "x=√(2) and y=0"),
		("solve({y=1,y=0},{x,y})", "false"),
		("zeros({y-1,y},{x,y})", "{}"),
	]);
}

#[test]
fn an_inequality_takes_its_bounds_from_both_places() {
	check(&[
		("solve(abs(x)≥1 and x≠5,x)", "1≤x<5 or x≤-1 or x>5"),
		("solve(abs(x)≥1,x)|x≠5", "1≤x<5 or x≤-1 or x>5"),
		("solve((6-x)/(6-x)>-1 and x≤6,x)", "x<6"),
		("solve(x^2>x and x>1/2 and x≠3,x)|x<5", "1<x<5 and x≠3"),
		("solve(x^2>1 and x<x^2,x)", "x<-1 or x>1"),
	]);
}
