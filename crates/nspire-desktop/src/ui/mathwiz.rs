//! TI's math wizards (`model::mathwiz`) as modal windows built from the statistics dialogs' form. Each resolves to
//! the text TI puts in the entry line, or `None` when it is cancelled.

use gtk::prelude::*;

use super::wizards::{Input, Vars, choice, entry, form};
use crate::model::mathwiz;

/// Find Roots of a Polynomial: the degree and the kind of roots, then Roots of a Polynomial with one field per
/// coefficient.
pub async fn find_roots(parent: &gtk::Window, vars: &Vars) -> Option<String> {
	// ponytail: TI's degree range is not seen; 30 is the highest it showed.
	let degree = gtk::SpinButton::with_range(1.0, 30.0, 1.0);
	degree.set_value(2.0);
	let kinds = vec!["Real".to_owned(), "Complex".to_owned()];
	let first = vec![
		("Degree:".to_owned(), Input::Spin(degree)),
		("Roots:".to_owned(), Input::Pick(choice(kinds, 0), vec![0, 1])),
	];
	let v = form(parent, "Find Roots of a Polynomial", first, |_| Ok(())).await?;
	let degree: usize = v[0].parse().unwrap_or(2);
	let complex = v[1] == "1";
	let mut rows = vec![(mathwiz::roots_header(degree), Input::Note)];
	for label in mathwiz::coefficient_labels(degree) {
		rows.push((label, Input::Text(entry(""), vars.numbers.clone())));
	}
	let check = move |v: &[String]| mathwiz::roots(&v[1..], complex).map(|_| ());
	let values = form(parent, "Roots of a Polynomial", rows, check).await?;
	mathwiz::roots(&values[1..], complex).ok()
}

/// Solve a System of Equations (`linear`: of Linear Equations): the number of equations and the variables.
/// Resolves to both, the variables as TI writes them (`{x,y}`).
pub async fn solve_system(parent: &gtk::Window, linear: bool) -> Option<(usize, String)> {
	// ponytail: TI's range and defaults are not seen; Create a System of Equations' range, 2 and x,y.
	let count = gtk::SpinButton::with_range(1.0, 99.0, 1.0);
	count.set_value(2.0);
	let names = entry("x,y");
	names.set_placeholder_text(Some("Enter variable names separated by commas"));
	let rows = vec![
		("Number of equations:".to_owned(), Input::Spin(count)),
		("Variables:".to_owned(), Input::Plain(names)),
	];
	let title = if linear {
		"Solve a System of Linear Equations"
	} else {
		"Solve a System of Equations"
	};
	let check = |v: &[String]| mathwiz::system_variables(&v[1]).map(|_| ());
	let v = form(parent, title, rows, check).await?;
	Some((v[0].parse().unwrap_or(2), mathwiz::system_variables(&v[1]).ok()?))
}

/// Derivative at a Point: the variable, the value and the order. Resolves to the template TI puts in the entry
/// line, `d/dx(▮)|x=2`.
pub async fn derivative_at(parent: &gtk::Window) -> Option<nspire_math::edit::Row> {
	// ponytail: TI's first defaults are not seen (the menu key lands in Variable); x and 1st Derivative.
	let orders = vec!["1st Derivative".to_owned(), "2nd Derivative".to_owned()];
	let rows = vec![
		("Variable:".to_owned(), Input::Plain(entry("x"))),
		("Value:".to_owned(), Input::Plain(entry(""))),
		("Derivative:".to_owned(), Input::Pick(choice(orders, 0), vec![1, 2])),
	];
	let order = |v: &[String]| v[2].parse().unwrap_or(1);
	let check = move |v: &[String]| mathwiz::derivative_at(&v[0], &v[1], order(v)).map(|_| ());
	let v = form(parent, "Derivative at a Point", rows, check).await?;
	mathwiz::derivative_at(&v[0], &v[1], order(&v)).ok()
}
