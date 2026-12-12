//! The Catalog as data: `docs/catalog.tsv` (ui-reference 12.9), one row per entry of TI's `All`, `Math`,
//! `Units` and `2D` tabs.

/// The file, built into the app.
const TSV: &str = include_str!("../../../../docs/catalog.tsv");

/// One Catalog entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
	/// `All`, `Math`, `Units` or `2D`.
	pub tab: String,
	/// `Number`, `Finance ▸ TVM Functions`, `Length`; empty where TI has none.
	pub category: String,
	/// What the list shows.
	pub name: String,
	/// What it inserts.
	pub insert: String,
	/// Whether TI has a wizard for it.
	pub wizard: bool,
	/// The syntax lines (Units: the description), lines split by `\n`.
	pub syntax: String,
}

/// Rows of a TSV in the file's format: a header line, six tab-separated fields, `\n` for a line break.
pub fn parse(tsv: &str) -> Vec<Row> {
	tsv.lines()
		.skip(1)
		.filter_map(|line| {
			let f: Vec<String> = line.split('\t').map(|s| s.replace("\\n", "\n")).collect();
			let [tab, category, name, insert, wizard, syntax] = f.try_into().ok()?;
			Some(Row {
				tab,
				category,
				name,
				insert,
				wizard: wizard == "1",
				syntax,
			})
		})
		.collect()
}

/// Every row of the built-in file.
pub fn rows() -> Vec<Row> {
	parse(TSV)
}

/// The rows of one tab in the file's order.
pub fn tab(name: &str) -> Vec<Row> {
	rows().into_iter().filter(|r| r.tab == name).collect()
}

/// Utilities ▸ Catalog: the `All` rows in the order of TI's index (`all.res`), which is alphabetical with
/// operators and symbols last.
pub fn catalog() -> Vec<Row> {
	tab("All")
}

/// The Unit Conversion Assistant's categories and the unit each starts on (TI 6.3, session Y of 2026-12-12). TI
/// offers no Constants, Luminous Intensity, Amount of Substance or category after Pressure.
const ASSISTANT: [(&str, &str); 11] = [
	("Length", "_m"),
	("Area", "_m^2"),
	("Volume", "_m^3"),
	("Time", "_s"),
	("Velocity", "_m/_s"),
	("Temperature", "_°C"),
	("Mass", "_kg"),
	("Force", "_N"),
	("Energy", "_J"),
	("Power", "_W"),
	("Pressure", "_Pa"),
];

/// The Unit Conversion Assistant's categories, in TI's order.
pub fn conversion_categories() -> Vec<String> {
	ASSISTANT.iter().map(|(c, _)| (*c).to_owned()).collect()
}

/// One category's units as the Assistant lists them (`_m`, `m (meter)`), and the one it starts on (TI's).
pub fn conversion_units(category: &str) -> (Vec<(String, String)>, usize) {
	let start = ASSISTANT.iter().find(|(c, _)| *c == category).map_or("", |(_, s)| s);
	let mut units: Vec<(String, String)> = tab("Units")
		.into_iter()
		.filter(|r| r.category == category && r.insert.starts_with('_'))
		.map(|r| {
			let about = r.syntax.split('\n').next().unwrap_or_default();
			// TI: `°C (Celsius)`, not the Catalog's `degrees Celsius temperature`.
			let about = about.trim_start_matches("degrees ").trim_end_matches(" temperature");
			(r.insert, format!("{} ({about})", r.name.trim_start_matches('_')))
		})
		.collect();
	// TI lists m², m³ and m/s, which the Catalog has not, without a description.
	if !start.is_empty() && !units.iter().any(|(i, _)| i == start) {
		let label = start.replace("^2", "²").replace("^3", "³").replace('_', "");
		units.insert(0, (start.to_owned(), label));
	}
	let at = units.iter().position(|(i, _)| i == start).unwrap_or(0);
	(units, at)
}

/// What the Assistant's OK inserts (TI 6.3, session u5): `_m▶_µm` after `Ans ` on an empty line, else after a
/// space (`3 _m▶_µm`); [`crate::model::calcmenu::apply`] drops the `Ans`.
pub fn conversion_text(from: &str, to: &str) -> String {
	format!("Ans {from}▶{to}")
}

/// The Libraries category of the current problem's own objects (TI: `Current Problem`, always first).
pub const CURRENT_PROBLEM: &str = "Current Problem";
/// TI's grey line in `Current Problem` when the problem has no `LibPub` object.
pub const NO_PUBLIC_OBJECTS: &str = "No public library variables defined";

/// Utilities ▸ Libraries: `Current Problem` with the problem's own `LibPub` objects, inserted by name, or TI's grey
/// line; then each library's `LibPub` objects (TI's `LibPub (Show in Catalog)`) under the library's name, a
/// function or program inserting `library\name(`. The box shows the object's help comment. TI reads the list from
/// its engine **[TI]** (`CatalogLibraryGadget`: library 0 is the current problem, `NoSymbols` when it has none).
pub fn library_rows(objects: &[nspire_doc::sym::LibraryObject]) -> Vec<Row> {
	use nspire_doc::sym::VarKind;
	// TI lists each library's objects by name.
	let mut objects: Vec<_> = objects
		.iter()
		.filter(|o| o.access == nspire_math::LibraryAccess::Public)
		.collect();
	objects.sort_by_cached_key(|o| {
		(
			o.library != CURRENT_PROBLEM,
			o.library.to_lowercase(),
			o.name.to_lowercase(),
		)
	});
	let none = Row {
		tab: "Libs".into(),
		category: CURRENT_PROBLEM.into(),
		name: NO_PUBLIC_OBJECTS.into(),
		insert: String::new(),
		wizard: false,
		syntax: String::new(),
	};
	let empty = objects.first().is_none_or(|o| o.library != CURRENT_PROBLEM);
	empty
		.then_some(none)
		.into_iter()
		.chain(objects.into_iter().map(|o| {
			let name = if o.library == CURRENT_PROBLEM {
				o.name.clone()
			} else {
				o.qualified_name()
			};
			let call = matches!(o.kind, VarKind::Function | VarKind::Program);
			let params = o.params.as_ref().map(|p| format!("({p})")).unwrap_or_default();
			Row {
				tab: "Libs".into(),
				category: o.library.clone(),
				name: o.name.clone(),
				insert: if call { format!("{name}(") } else { name },
				wizard: false,
				syntax: o.help.clone().unwrap_or_else(|| format!("{}{params}", o.name)),
			}
		}))
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	/// TI 6.3, session u5: Length starts on `m (meter)`; OK with To `µm` gives `Ans _m▶_µm`, `3 _m▶_µm` after a 3.
	#[test]
	fn conversion_assistant_as_ti() {
		use crate::model::calcmenu::{apply, catalog_spec};
		let categories = conversion_categories();
		assert_eq!(categories.first().map(String::as_str), Some("Length"));
		assert!(!categories.iter().any(|c| c == "Constants"));
		let (units, start) = conversion_units("Length");
		assert_eq!(units[start].1, "m (meter)");
		// Session Y: eleven categories, each with TI's start unit.
		let starts: Vec<String> = categories
			.iter()
			.map(|c| {
				let (units, start) = conversion_units(c);
				units[start].1.clone()
			})
			.collect();
		assert_eq!(
			starts,
			[
				"m (meter)",
				"m²",
				"m³",
				"s (second)",
				"m/s",
				"°C (Celsius)",
				"kg (kilogram)",
				"N (newton)",
				"J (joule)",
				"W (watt)",
				"Pa (pascal)"
			]
		);
		assert!(!conversion_units("Temperature").0.iter().any(|u| u.0.starts_with("tmp")));
		assert!(units.iter().any(|u| u.1 == "µm (micron)"));
		let text = conversion_text("_m", "_µm");
		let mut e = nspire_math::edit::Editor::new();
		apply(&mut e, &catalog_spec(&text));
		assert_eq!(e.text(), "Ans _m▶_µm");
		let mut e = nspire_math::edit::Editor::from_text("3");
		e.end();
		apply(&mut e, &catalog_spec(&text));
		assert_eq!(e.text(), "3 _m▶_µm");
	}

	#[test]
	fn library_rows_list_public_objects() {
		use nspire_doc::sym::{FLAG_LIB_PRIVATE, FLAG_LIB_PUBLIC, LibraryObject, VarKind, Variable};
		let object = |name: &str, kind, flags, help: Option<&str>| {
			let params: Option<String> = (kind == VarKind::Function).then(|| "n".into());
			let variable = Variable {
				flags,
				params: params.clone(),
				..Variable::new(name, kind, "1")
			};
			LibraryObject {
				library: "numtheory".into(),
				name: name.into(),
				kind,
				access: variable.access().unwrap(),
				params,
				help: help.map(str::to_owned),
				variable,
			}
		};
		let rows = library_rows(&[
			object(
				"divisors",
				VarKind::Function,
				FLAG_LIB_PUBLIC,
				Some("divisors(int): list of divisors"),
			),
			object("check", VarKind::Function, FLAG_LIB_PRIVATE, None),
			object("table", VarKind::Number, FLAG_LIB_PUBLIC, None),
		]);
		let shown: Vec<(&str, &str, &str, &str)> = rows
			.iter()
			.map(|r| {
				(
					r.category.as_str(),
					r.name.as_str(),
					r.insert.as_str(),
					r.syntax.as_str(),
				)
			})
			.collect();
		assert_eq!(
			shown,
			[
				(CURRENT_PROBLEM, NO_PUBLIC_OBJECTS, "", ""),
				(
					"numtheory",
					"divisors",
					"numtheory\\divisors(",
					"divisors(int): list of divisors"
				),
				("numtheory", "table", "numtheory\\table", "table"),
			]
		);
		// The current problem's objects come first, by name, without the grey line.
		let mut own = object("cube", VarKind::Function, FLAG_LIB_PUBLIC, None);
		own.library = CURRENT_PROBLEM.into();
		let rows = library_rows(&[object("table", VarKind::Number, FLAG_LIB_PUBLIC, None), own]);
		let firsts: Vec<(&str, &str)> = rows.iter().map(|r| (r.name.as_str(), r.insert.as_str())).collect();
		assert_eq!(firsts, [("cube", "cube("), ("table", "numtheory\\table")]);
	}

	#[test]
	fn rows_per_tab() {
		let all = rows();
		let count = |t: &str| all.iter().filter(|r| r.tab == t).count();
		assert_eq!(
			(count("All"), count("Math"), count("Units"), count("2D")),
			(443, 447, 156, 28)
		);
		assert_eq!(all.len(), 1074);
		assert_eq!(all.iter().filter(|r| r.tab == "All" && r.wizard).count(), 71);
	}

	#[test]
	fn fields_and_escapes() {
		let r = parse("tab\tcategory\tname\tinsert\twizard\tsyntax\nUnits\tConstants\t_c\t_c\t\tspeed\\nfast\nbad\n");
		assert_eq!(r.len(), 1);
		assert_eq!(r[0].syntax, "speed\nfast");
		assert!(!r[0].wizard);
		let c = tab("Units").into_iter().find(|r| r.name == "_c").expect("_c");
		assert_eq!(c.syntax, "speed of light\n299792458 _m/_s");
		let anova = tab("All").into_iter().find(|r| r.name == "ANOVA").expect("ANOVA");
		assert_eq!(anova.insert, "ANOVA ");
		let days = tab("Math")
			.into_iter()
			.find(|r| r.name == "Month Day Format")
			.expect("dbd");
		assert_eq!(days.category, "Finance ▸ Days Between Dates");
		assert_eq!(days.insert, "dbd_MDY({},\u{2009}{})");
	}

	#[test]
	fn catalog_sort_order() {
		let names: Vec<String> = catalog().into_iter().map(|r| r.name).collect();
		assert_eq!(names.len(), 443);
		assert_eq!(
			names[..11],
			[
				"abs(",
				"amortTbl(",
				"and",
				"angle(",
				"ANOVA",
				"ANOVA2way",
				"Ans",
				"approx(",
				"▶approxFraction(",
				"approxRational(",
				"arccos("
			]
		);
		let pos = |n: &str| names.iter().position(|x| x == n).expect(n);
		assert_eq!(pos("zTest_2Samp") + 1, pos("→"));
		assert!(pos("→") < pos("^−1"));
		assert_eq!(names.last().map(String::as_str), Some("^−1"));
	}
}
