//! TI's math wizards (`model::mathwiz`) as modal windows built from the statistics dialogs' form. Each resolves to
//! the text TI puts in the entry line, or `None` when it is cancelled.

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
