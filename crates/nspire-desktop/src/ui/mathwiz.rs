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
	// ponytail: TI's range and first count are not seen (the menu key lands there); 1 to 99, 2.
	let count = gtk::SpinButton::with_range(1.0, 99.0, 1.0);
	count.set_value(2.0);
	let rows = vec![
		("Number of equations:".to_owned(), Input::Spin(count)),
		("Variables:".to_owned(), Input::Plain(entry("x,y"))),
		("Enter variable names separated by commas".to_owned(), Input::Note),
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

/// Differential Equation Solver: the equation, both variables and up to two conditions. Resolves to the
/// `deSolve(…)` command TI pastes.
pub async fn de_solve(parent: &gtk::Window) -> Option<String> {
	let optional = || {
		let e = entry("");
		e.set_placeholder_text(Some("(Optional)"));
		Input::Plain(e)
	};
	let rows = vec![
		("Equation:".to_owned(), Input::Plain(entry(""))),
		("Example: y' = 2y".to_owned(), Input::Note),
		("Independent Var:".to_owned(), Input::Plain(entry(""))),
		("Dependent Var:".to_owned(), Input::Plain(entry(""))),
		("Condition:".to_owned(), optional()),
		("Condition:".to_owned(), optional()),
		("Example: y(0) = 1".to_owned(), Input::Note),
	];
	let command = |v: &[String]| mathwiz::de_solve(&v[0], &v[2], &v[3], &v[4..6]);
	let v = form(parent, "Differential Equation Solver", rows, move |v| {
		command(v).map(|_| ())
	})
	.await?;
	command(&v).ok()
}

/// Unit Conversions ▸ Conversion Assistant (TI 6.3, sessions U2 and u5): `Category:` (Length at first), `From:` and
/// `To:` (the category's units, `m (meter)` at first). OK gives the two units, `_m` and `_µm`.
pub async fn conversion_assistant(parent: &gtk::Window) -> Option<(String, String)> {
	use crate::model::catalog::{conversion_categories, conversion_units};
	let categories = conversion_categories();
	let start = categories.iter().position(|c| c == "Length").unwrap_or(0);
	let labels = |c: &str| {
		let (units, first) = conversion_units(c);
		(units.into_iter().map(|u| u.1).collect::<Vec<_>>(), first)
	};
	let (names, first) = labels(categories.get(start)?);
	let from = choice(names.clone(), first);
	let to = choice(names, first);
	let category = choice(categories.clone(), start);
	let (f, t, c) = (from.clone(), to.clone(), categories.clone());
	category.connect_selected_notify(move |d| {
		let Some(cat) = c.get(d.selected() as usize) else {
			return;
		};
		let (names, first) = labels(cat);
		let refs: Vec<&str> = names.iter().map(String::as_str).collect();
		for field in [&f, &t] {
			field.set_model(Some(&gtk::StringList::new(&refs)));
			field.set_selected(first as u32);
		}
	});
	// The pickers give their row numbers; the longest category bounds them.
	let most = categories
		.iter()
		.map(|c| conversion_units(c).0.len())
		.max()
		.unwrap_or(0);
	let rows: Vec<i32> = (0..most as i32).collect();
	let fields = vec![
		(
			"Category:".to_owned(),
			Input::Pick(category, (0..categories.len() as i32).collect()),
		),
		("From:".to_owned(), Input::Pick(from, rows.clone())),
		("To:".to_owned(), Input::Pick(to, rows)),
	];
	let v = form(parent, "Unit Conversion Assistant", fields, |_| Ok(())).await?;
	let at = |s: &String| s.parse::<usize>().ok();
	let (units, _) = conversion_units(categories.get(at(&v[0])?)?);
	let unit = |s: &String| at(s).and_then(|i| units.get(i)).map(|u| u.0.clone());
	Some((unit(&v[1])?, unit(&v[2])?))
}
