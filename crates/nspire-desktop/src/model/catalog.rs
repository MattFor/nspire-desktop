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

#[cfg(test)]
mod tests {
	use super::*;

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
