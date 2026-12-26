//! The Calculator's statistics dialogs (ui-reference 12.17): one table of TI's 56 dialogs, as TI keeps them in its
//! own table (`SDD_StatDialog`), and one rule that turns the filled fields into the command TI enters. Distributions,
//! Stat Calculations, Confidence Intervals and Stat Tests all go through it; the widget is `ui::wizards`.

/// A choice: its label and the number the command gets.
pub type Choice = (&'static str, i32);

/// One dialog.
#[derive(Debug)]
pub struct Dialog {
	/// The name the menus and the Catalog call it by (TI's ASCII alias where the command has `χ²` or TI's F).
	pub id: &'static str,
	/// Its title.
	pub title: &'static str,
	/// What its command starts with: a function (`normPdf(`) or a statement and its space (`OneVar `).
	pub command: &'static str,
	/// The choices asked first, in a dialog of their own (`Data Input Method:`, `Num of Lists:`).
	pub stages: &'static [Stage],
	/// The fields, in TI's order; which show depends on the stages.
	pub fields: &'static [Field],
}

/// A choice asked before the fields.
#[derive(Debug)]
pub struct Stage {
	/// Its label.
	pub label: &'static str,
	/// What it chooses.
	pub role: Role,
}

/// What a stage chooses.
#[derive(Debug, Clone, Copy)]
pub enum Role {
	/// Which fields show (`Data` 0 / `Stats` 1, `Slope` / `Response`, `Block` / `2 Factor, Eq Reps`).
	Method(&'static [Choice]),
	/// How many of the repeated fields show, from the first number to the second.
	Count(i32, i32),
}

impl Role {
	/// Its choices.
	pub fn choices(self) -> Vec<(String, i32)> {
		match self {
			Role::Method(c) => c.iter().map(|&(l, v)| (l.to_owned(), v)).collect(),
			Role::Count(a, b) => (a..=b).map(|v| (v.to_string(), v)).collect(),
		}
	}
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// An expression typed in.
	Value,
	/// A list: a list variable of the problem, or one typed in.
	List,
	/// A matrix variable.
	Matrix,
	/// `Save RegEqn to:`, the function the fitted equation is copied to.
	RegEqn,
	/// A line of text without a value.
	Note,
	/// One of its choices.
	Choice(&'static [Choice]),
}

/// One field of a dialog.
#[derive(Debug, Clone, Copy)]
pub struct Field {
	/// Its label; `#` stands for the number of a repeated field.
	pub label: &'static str,
	/// What it holds.
	pub kind: Kind,
	/// Its value in a new dialog.
	pub default: &'static str,
	/// Whether it may stay empty.
	pub optional: bool,
	/// Whether it reads a grey `(optional)` while empty.
	pub hint: bool,
	/// The method it shows for; `None`: every method.
	pub method: Option<i32>,
	/// Shown only while the count stage is 1.
	pub single: bool,
	/// Repeated this many times (`X1 List:` … `X20 List:`), up to the count stage.
	pub repeat: u8,
}

const fn field(label: &'static str, kind: Kind) -> Field {
	Field {
		label,
		kind,
		default: "",
		optional: false,
		hint: false,
		method: None,
		single: false,
		repeat: 0,
	}
}

impl Field {
	const fn default(self, text: &'static str) -> Field {
		Field { default: text, ..self }
	}

	const fn optional(self) -> Field {
		Field {
			optional: true,
			hint: true,
			..self
		}
	}

	/// Optional without the `(optional)` hint (TI's `Category List:`, `Include Categories:`).
	const fn blank(self) -> Field {
		Field { optional: true, ..self }
	}

	const fn data(self) -> Field {
		Field {
			method: Some(0),
			..self
		}
	}

	const fn stats(self) -> Field {
		Field {
			method: Some(1),
			..self
		}
	}

	const fn single(self) -> Field {
		Field { single: true, ..self }
	}

	const fn repeat(self, n: u8) -> Field {
		Field { repeat: n, ..self }
	}
}

/// A field as it shows for chosen stages: repeated fields are numbered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
	/// Its label.
	pub label: String,
	/// What it holds.
	pub kind: Kind,
	/// Its value in a new dialog.
	pub default: &'static str,
	/// Whether it may stay empty.
	pub optional: bool,
	/// Whether it reads a grey `(optional)` while empty.
	pub hint: bool,
}

/// What `Save RegEqn to:` starts with: TI's first function name `f1`, `f2`, … not taken yet.
pub fn free_function(taken: &[String]) -> String {
	(1..)
		.map(|n| format!("f{n}"))
		.find(|f| !taken.iter().any(|t| t.eq_ignore_ascii_case(f)))
		.unwrap_or_default()
}

/// A choice's value as TI writes it in the command: `−1` with TI's minus (session s4).
pub fn choice_value(v: i32) -> String {
	if v < 0 {
		format!("−{}", v.unsigned_abs())
	} else {
		v.to_string()
	}
}

/// The dialog called `id`.
pub fn find(id: &str) -> Option<&'static Dialog> {
	DIALOGS.iter().find(|d| d.id == id)
}

/// The dialog of a Catalog entry with a wizard, for Wizards On: its inserted text (`normCdf(`, `χ²GOF `,
/// `chi2GOF `).
pub fn for_catalog(insert: &str) -> Option<&'static Dialog> {
	let name = insert.trim_end_matches(['(', ' ']);
	find(name).or_else(|| DIALOGS.iter().find(|d| d.command.trim_end_matches(['(', ' ']) == name))
}

/// The Calculator dialog (`win.calc-dialog::ID`) a Catalog entry with a wizard opens, for Wizards On: a
/// statistics dialog, Clear a-z or a math wizard.
pub fn catalog_dialog(insert: &str) -> Option<&'static str> {
	match insert.trim_end_matches(['(', ' ']) {
		"ClearAZ" => Some("ClearAZ"),
		"polyRoots" | "cPolyRoots" => Some("polyRoots"),
		// The only solve wizards in TI's strings (phoenix/mwiz).
		"solve" => Some("solveSystem"),
		"linSolve" => Some("linSolveSystem"),
		"deSolve" => Some("deSolve"),
		_ => for_catalog(insert).map(|d| d.id),
	}
}

impl Dialog {
	/// The method and the count the stages chose (`stages` in stage order); without such a stage, `None`.
	fn chosen(&self, stages: &[i32]) -> (Option<i32>, Option<i32>) {
		let mut out = (None, None);
		for (s, v) in self.stages.iter().zip(stages) {
			match s.role {
				Role::Method(_) => out.0 = Some(*v),
				Role::Count(..) => out.1 = Some(*v),
			}
		}
		out
	}

	/// The fields that show for the chosen stages, in order.
	pub fn shown(&self, stages: &[i32]) -> Vec<Shown> {
		let (method, count) = self.chosen(stages);
		let mut out = Vec::new();
		for f in self.fields {
			if f.method.is_some_and(|m| Some(m) != method) || (f.single && count.is_some_and(|c| c != 1)) {
				continue;
			}
			let shown = |label: String| Shown {
				label,
				kind: f.kind,
				default: f.default,
				optional: f.optional,
				hint: f.hint,
			};
			if f.repeat == 0 {
				out.push(shown(f.label.to_owned()));
				continue;
			}
			let n = count.map_or(i32::from(f.repeat), |c| c.min(i32::from(f.repeat)));
			out.extend((1..=n).map(|k| shown(f.label.replacen('#', &k.to_string(), 1))));
		}
		out
	}

	/// The command TI enters for these values (one per shown field, as typed; a choice as its number). An empty
	/// field that may not stay empty is an error naming it as TI's Input Error does: `Field # 2:\n  Upper Bound:`.
	pub fn command(&self, stages: &[i32], values: &[String]) -> Result<String, String> {
		let shown = self.shown(stages);
		let (method, count) = self.chosen(stages);
		let mut args: Vec<String> = Vec::new();
		// TI's `OneVar n,X1,…,Xn` for more than one list.
		if self.id == "OneVar" && count.is_some_and(|c| c > 1) {
			args.extend(count.map(|c| c.to_string()));
		}
		let mut store = None;
		let inputs: Vec<(&Shown, &str)> = shown
			.iter()
			.zip(values)
			.filter(|(f, _)| f.kind != Kind::Note)
			.map(|(f, v)| (f, v.trim()))
			.collect();
		// Include Categories needs a Category List.
		let include = inputs
			.iter()
			.any(|(f, v)| f.label == "Include Categories:" && !v.is_empty());
		for (n, (f, v)) in (1..).zip(&inputs) {
			if v.is_empty() && (!f.optional || include && f.label == "Category List:") {
				return Err(format!("Field # {n}:\n  {}", f.label));
			}
			match f.kind {
				Kind::Note => {}
				Kind::RegEqn => store = Some(*v).filter(|v| !v.is_empty()),
				_ => args.push((*v).to_owned()),
			}
		}
		// TI's interval kind (0 Slope, 1 Response) follows the frequency list: `LinRegtIntervals a,d,1,0,0.95`.
		if self.id == "LinRegtIntervals"
			&& let Some(m) = method
		{
			args.insert(3.min(args.len()), m.to_string());
		}
		// Empty optional arguments at the end are left out.
		while args.last().is_some_and(String::is_empty) {
			args.pop();
		}
		// TI's ANOVA flag 1 for summary stats (`ANOVA {5,3,1.2},{6,4,1.5},1`).
		if self.id == "ANOVA" && method == Some(1) {
			args.push("1".into());
		}
		let args = args.join(",");
		Ok(match self.command.strip_suffix('(') {
			Some(f) => format!("{f}({args})"),
			None => {
				let store = store.map(|f| format!(": CopyVar stat.RegEqn,{f}")).unwrap_or_default();
				format!("{}{args}{store}: stat.results", self.command)
			}
		})
	}
}

/// TI's dialogs in TI's table order.
pub const DIALOGS: &[Dialog] = &[
	Dialog {
		id: "OneVar",
		title: "One-Variable Statistics",
		command: "OneVar ",
		stages: &[Stage {
			label: "Num of Lists:",
			role: Role::Count(1, 20),
		}],
		fields: &[
			field("X# List:", Kind::List).repeat(20),
			field("Frequency List:", Kind::Value).default("1").single(),
			field("Category List:", Kind::List).blank().single(),
			field("Include Categories:", Kind::List).blank().single(),
		],
	},
	Dialog {
		id: "TwoVar",
		title: "Two-Variable Statistics",
		command: "TwoVar ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "CubicReg",
		title: "Cubic Regression",
		command: "CubicReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "ExpReg",
		title: "Exponential Regression",
		command: "ExpReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "LinRegMx",
		title: "Linear Regression (mx+b)",
		command: "LinRegMx ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "LinRegBx",
		title: "Linear Regression (a+bx)",
		command: "LinRegBx ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "LnReg",
		title: "Logarithmic Regression",
		command: "LnReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "LogisticD",
		title: "Logistic Regression (d≠0)",
		command: "LogisticD ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Iterations:", Kind::Value).default("64"),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "Logistic",
		title: "Logistic Regression (d=0)",
		command: "Logistic ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "MedMed",
		title: "Median-Median Line",
		command: "MedMed ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "MultReg",
		title: "Multiple Linear Regression",
		command: "MultReg ",
		stages: &[Stage {
			label: "Num of Ind Vars:",
			role: Role::Count(1, 10),
		}],
		fields: &[
			field("Y List:", Kind::List),
			field("X# List:", Kind::List).repeat(10),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
		],
	},
	Dialog {
		id: "PowerReg",
		title: "Power Regression",
		command: "PowerReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "QuadReg",
		title: "Quadratic Regression",
		command: "QuadReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "QuartReg",
		title: "Quartic Regression",
		command: "QuartReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "SinReg",
		title: "Sinusoidal Regression",
		command: "SinReg ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Iterations:", Kind::Value).default("8"),
			field("Period:", Kind::Value).optional(),
			field("Category List:", Kind::List).blank(),
			field("Include Categories:", Kind::List).blank(),
		],
	},
	Dialog {
		id: "invNorm",
		title: "Inverse Normal",
		command: "invNorm(",
		stages: &[],
		fields: &[
			field("Area:", Kind::Value),
			field("μ:", Kind::Value).default("0"),
			field("σ:", Kind::Value).default("1"),
		],
	},
	Dialog {
		id: "invt",
		title: "Inverse t",
		command: "invt(",
		stages: &[],
		fields: &[field("Area:", Kind::Value), field("Deg of Freedom, df:", Kind::Value)],
	},
	Dialog {
		id: "invChi2",
		title: "Inverse χ²",
		command: "invχ²(",
		stages: &[],
		fields: &[field("Area:", Kind::Value), field("Deg of Freedom, df:", Kind::Value)],
	},
	Dialog {
		id: "invF",
		title: "Inverse F",
		command: "inv\u{F021}(",
		stages: &[],
		fields: &[
			field("Area:", Kind::Value),
			field("Numerator df:", Kind::Value),
			field("Denominator df:", Kind::Value),
		],
	},
	Dialog {
		id: "normPdf",
		title: "Normal Pdf",
		command: "normPdf(",
		stages: &[],
		fields: &[
			field("X Value:", Kind::Value),
			field("μ:", Kind::Value).default("0"),
			field("σ:", Kind::Value).default("1"),
		],
	},
	Dialog {
		id: "normCdf",
		title: "Normal Cdf",
		command: "normCdf(",
		stages: &[],
		fields: &[
			field("Lower Bound:", Kind::Value).default("−∞"),
			field("Upper Bound:", Kind::Value),
			field("μ:", Kind::Value).default("0"),
			field("σ:", Kind::Value).default("1"),
		],
	},
	Dialog {
		id: "tPdf",
		title: "t Pdf",
		command: "tPdf(",
		stages: &[],
		fields: &[
			field("X Value:", Kind::Value),
			field("Deg of Freedom, df:", Kind::Value),
		],
	},
	Dialog {
		id: "tCdf",
		title: "t Cdf",
		command: "tCdf(",
		stages: &[],
		fields: &[
			field("Lower Bound:", Kind::Value).default("−∞"),
			field("Upper Bound:", Kind::Value),
			field("Deg of Freedom, df:", Kind::Value),
		],
	},
	Dialog {
		id: "chi2Pdf",
		title: "χ² Pdf",
		command: "χ²Pdf(",
		stages: &[],
		fields: &[
			field("X Value:", Kind::Value),
			field("Deg of Freedom, df:", Kind::Value),
		],
	},
	Dialog {
		id: "chi2Cdf",
		title: "χ² Cdf",
		command: "χ²Cdf(",
		stages: &[],
		fields: &[
			field("Lower Bound:", Kind::Value).default("0"),
			field("Upper Bound:", Kind::Value),
			field("Deg of Freedom, df:", Kind::Value),
		],
	},
	Dialog {
		id: "FPdf",
		title: "F Pdf",
		command: "\u{F021}Pdf(",
		stages: &[],
		fields: &[
			field("X Value:", Kind::Value),
			field("Numerator df:", Kind::Value),
			field("Denominator df:", Kind::Value),
		],
	},
	Dialog {
		id: "FCdf",
		title: "F Cdf",
		command: "\u{F021}Cdf(",
		stages: &[],
		fields: &[
			field("Lower Bound:", Kind::Value).default("0"),
			field("Upper Bound:", Kind::Value),
			field("Numerator df:", Kind::Value),
			field("Denominator df:", Kind::Value),
		],
	},
	Dialog {
		id: "binomPdf",
		title: "Binomial Pdf",
		command: "binomPdf(",
		stages: &[],
		fields: &[
			field("Num Trials, n:", Kind::Value),
			field("Prob Success, p:", Kind::Value),
			field("X Value:", Kind::Value).optional(),
		],
	},
	Dialog {
		id: "binomCdf",
		title: "Binomial Cdf",
		command: "binomCdf(",
		stages: &[],
		fields: &[
			field("Num Trials, n:", Kind::Value),
			field("Prob Success, p:", Kind::Value),
			field("Lower Bound:", Kind::Value).default("0").blank(),
			field("Upper Bound:", Kind::Value),
		],
	},
	Dialog {
		id: "invBinom",
		title: "Num Successes",
		command: "invBinom(",
		stages: &[],
		fields: &[
			field("Cumulative Prob:", Kind::Value),
			field("Num Trials, n:", Kind::Value),
			field("Prob Success, p:", Kind::Value),
			// left out: Display Result: (not shown in the Calculator)
		],
	},
	Dialog {
		id: "invBinomN",
		title: "Num Trials",
		command: "invBinomN(",
		stages: &[],
		fields: &[
			field("Cumulative Prob:", Kind::Value),
			field("Prob Success, p:", Kind::Value),
			field("Successes, x:", Kind::Value),
			// left out: Display Result: (not shown in the Calculator)
		],
	},
	Dialog {
		id: "poissPdf",
		title: "Poisson Pdf",
		command: "poissPdf(",
		stages: &[],
		fields: &[field("λ:", Kind::Value), field("X Value:", Kind::Value)],
	},
	Dialog {
		id: "poissCdf",
		title: "Poisson Cdf",
		command: "poissCdf(",
		stages: &[],
		fields: &[
			field("λ:", Kind::Value),
			field("Lower Bound:", Kind::Value).default("0"),
			field("Upper Bound:", Kind::Value),
		],
	},
	Dialog {
		id: "geomPdf",
		title: "Geometric Pdf",
		command: "geomPdf(",
		stages: &[],
		fields: &[field("Prob Success, p:", Kind::Value), field("X Value:", Kind::Value)],
	},
	Dialog {
		id: "geomCdf",
		title: "Geometric Cdf",
		command: "geomCdf(",
		stages: &[],
		fields: &[
			field("Prob Success, p:", Kind::Value),
			field("Lower Bound:", Kind::Value).default("1"),
			field("Upper Bound:", Kind::Value),
		],
	},
	Dialog {
		id: "zTest",
		title: "z Test",
		command: "zTest ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("μ0:", Kind::Value),
			field("σ:", Kind::Value),
			field("List:", Kind::List).data(),
			field("Frequency List:", Kind::Value).default("1").data(),
			field("\u{F003}:", Kind::Value).stats(),
			field("n:", Kind::Value).stats(),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: μ > μ0", 1), ("Ha: μ ≠ μ0", 0), ("Ha: μ < μ0", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "tTest",
		title: "t Test",
		command: "tTest ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("μ0:", Kind::Value),
			field("List:", Kind::List).data(),
			field("Frequency List:", Kind::Value).default("1").data(),
			field("\u{F003}:", Kind::Value).stats(),
			field("Sx:", Kind::Value).stats(),
			field("n:", Kind::Value).stats(),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: μ > μ0", 1), ("Ha: μ ≠ μ0", 0), ("Ha: μ < μ0", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "zTest_2Samp",
		title: "2-Sample z Test",
		command: "zTest_2Samp ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("σ1:", Kind::Value),
			field("σ2:", Kind::Value),
			field("List #:", Kind::List).data().repeat(2),
			field("Frequency 1:", Kind::Value).default("1").data(),
			field("Frequency 2:", Kind::Value).default("1").data(),
			field("\u{F003}1:", Kind::Value).stats(),
			field("n1:", Kind::Value).stats(),
			field("\u{F003}2:", Kind::Value).stats(),
			field("n2:", Kind::Value).stats(),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: μ1 > μ2", 1), ("Ha: μ1 ≠ μ2", 0), ("Ha: μ1 < μ2", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "tTest_2Samp",
		title: "2-Sample t Test",
		command: "tTest_2Samp ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("List #:", Kind::List).data().repeat(2),
			field("Frequency 1:", Kind::Value).default("1").data(),
			field("Frequency 2:", Kind::Value).default("1").data(),
			field("\u{F003}1:", Kind::Value).stats(),
			field("Sx1:", Kind::Value).stats(),
			field("n1:", Kind::Value).stats(),
			field("\u{F003}2:", Kind::Value).stats(),
			field("Sx2:", Kind::Value).stats(),
			field("n2:", Kind::Value).stats(),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: μ1 > μ2", 1), ("Ha: μ1 ≠ μ2", 0), ("Ha: μ1 < μ2", -1)]),
			),
			field("Pooled:", Kind::Choice(&[("No", 0), ("Yes", 1)])),
		],
	},
	Dialog {
		id: "zTest_1Prop",
		title: "1-Prop z Test",
		command: "zTest_1Prop ",
		stages: &[],
		fields: &[
			field("P0:", Kind::Value),
			field("Successes, x:", Kind::Value),
			field("n:", Kind::Value),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: prop > p0", 1), ("Ha: prop ≠ p0", 0), ("Ha: prop < p0", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "zTest_2Prop",
		title: "2-Prop z Test",
		command: "zTest_2Prop ",
		stages: &[],
		fields: &[
			field("Successes, x1:", Kind::Value),
			field("n1:", Kind::Value),
			field("Successes, x2:", Kind::Value),
			field("n2:", Kind::Value),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: p1 > p2", 1), ("Ha: p1 ≠ p2", 0), ("Ha: p1 < p2", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "FTest_2Samp",
		title: "2-Sample F Test",
		command: "\u{F021}Test_2Samp ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("List #:", Kind::List).data().repeat(2),
			field("Frequency 1:", Kind::Value).default("1").data(),
			field("Frequency 2:", Kind::Value).default("1").data(),
			field("Sx1:", Kind::Value).stats(),
			field("n1:", Kind::Value).stats(),
			field("Sx2:", Kind::Value).stats(),
			field("n2:", Kind::Value).stats(),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: σ1 > σ2", 1), ("Ha: σ1 ≠ σ2", 0), ("Ha: σ1 < σ2", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "LinRegtTest",
		title: "Linear Reg t Test",
		command: "LinRegtTest ",
		stages: &[],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			field(
				"Alternate Hyp:",
				Kind::Choice(&[("Ha: β & ρ > 0", 1), ("Ha: β & ρ ≠ 0", 0), ("Ha: β & ρ < 0", -1)]),
			)
			.optional(),
		],
	},
	Dialog {
		id: "MultRegTests",
		title: "Multiple Reg Tests",
		command: "MultRegTests ",
		stages: &[Stage {
			label: "Num of Ind Vars:",
			role: Role::Count(1, 10),
		}],
		fields: &[
			field("Y List:", Kind::List),
			field("X# List:", Kind::List).repeat(10),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
		],
	},
	Dialog {
		id: "ANOVA",
		title: "ANOVA",
		command: "ANOVA ",
		stages: &[
			Stage {
				label: "Data Input Method:",
				role: Role::Method(&[("Data", 0), ("Stats", 1)]),
			},
			Stage {
				label: "Number of Groups:",
				role: Role::Count(2, 20),
			},
		],
		fields: &[
			field("List #:", Kind::List).data().repeat(20),
			field("{n,\u{2009}xbar,\u{2009}Sx}", Kind::Note).stats(),
			field("Group # Stats:", Kind::List).stats().repeat(20),
		],
	},
	Dialog {
		id: "chi2GOF",
		title: "χ² GOF",
		command: "χ²GOF ",
		stages: &[],
		fields: &[
			field("Observed List:", Kind::List),
			field("Expected List:", Kind::List),
			field("Deg of Freedom, df:", Kind::Value),
		],
	},
	Dialog {
		id: "chi22way",
		title: "χ² 2-way Test",
		command: "χ²2way ",
		stages: &[],
		fields: &[field("Observed Matrix:", Kind::Matrix)],
	},
	Dialog {
		id: "ANOVA2way",
		title: "ANOVA 2-Way",
		command: "ANOVA2way ",
		stages: &[
			Stage {
				label: "Design:",
				role: Role::Method(&[("Block", 0), ("2 Factor, Eq Reps", 1)]),
			},
			Stage {
				label: "Lvls of Col Factor:",
				role: Role::Count(2, 10),
			},
		],
		fields: &[
			field("List #:", Kind::List).repeat(10),
			field("Lvls of Row Factor:", Kind::Value).stats(),
		],
	},
	Dialog {
		id: "zInterval",
		title: "z Interval",
		command: "zInterval ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("σ:", Kind::Value),
			field("List:", Kind::List).data(),
			field("Frequency List:", Kind::Value).default("1").data(),
			field("\u{F003}:", Kind::Value).stats(),
			field("n:", Kind::Value).stats(),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "tInterval",
		title: "t Interval",
		command: "tInterval ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("List:", Kind::List).data(),
			field("Frequency List:", Kind::Value).default("1").data(),
			field("\u{F003}:", Kind::Value).stats(),
			field("Sx:", Kind::Value).stats(),
			field("n:", Kind::Value).stats(),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "zInterval_2Samp",
		title: "2-Sample z Interval",
		command: "zInterval_2Samp ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("σ1:", Kind::Value),
			field("σ2:", Kind::Value),
			field("List #:", Kind::List).data().repeat(2),
			field("Frequency 1:", Kind::Value).default("1").data(),
			field("Frequency 2:", Kind::Value).default("1").data(),
			field("\u{F003}1:", Kind::Value).stats(),
			field("n1:", Kind::Value).stats(),
			field("\u{F003}2:", Kind::Value).stats(),
			field("n2:", Kind::Value).stats(),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "tInterval_2Samp",
		title: "2-Sample t Interval",
		command: "tInterval_2Samp ",
		stages: &[Stage {
			label: "Data Input Method:",
			role: Role::Method(&[("Data", 0), ("Stats", 1)]),
		}],
		fields: &[
			field("List #:", Kind::List).data().repeat(2),
			field("Frequency 1:", Kind::Value).default("1").data(),
			field("Frequency 2:", Kind::Value).default("1").data(),
			field("\u{F003}1:", Kind::Value).stats(),
			field("Sx1:", Kind::Value).stats(),
			field("n1:", Kind::Value).stats(),
			field("\u{F003}2:", Kind::Value).stats(),
			field("Sx2:", Kind::Value).stats(),
			field("n2:", Kind::Value).stats(),
			field("C Level:", Kind::Value).default("0.95"),
			field("Pooled:", Kind::Choice(&[("No", 0), ("Yes", 1)])),
		],
	},
	Dialog {
		id: "zInterval_1Prop",
		title: "1-Prop z Interval",
		command: "zInterval_1Prop ",
		stages: &[],
		fields: &[
			field("Successes, x:", Kind::Value),
			field("n:", Kind::Value),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "zInterval_2Prop",
		title: "2-Prop z Interval",
		command: "zInterval_2Prop ",
		stages: &[],
		fields: &[
			field("Successes, x1:", Kind::Value),
			field("n1:", Kind::Value),
			field("Successes, x2:", Kind::Value),
			field("n2:", Kind::Value),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "LinRegtIntervals",
		title: "Linear Reg t Intervals",
		command: "LinRegtIntervals ",
		stages: &[Stage {
			label: "Interval:",
			role: Role::Method(&[("Slope", 0), ("Response", 1)]),
		}],
		fields: &[
			field("X List:", Kind::List),
			field("Y List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("Frequency List:", Kind::Value).default("1"),
			// left out: Interval: (not shown in the Calculator)
			field("X Value:", Kind::Value).stats(),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
	Dialog {
		id: "MultRegIntervals",
		title: "Multiple Reg Intervals",
		command: "MultRegIntervals ",
		stages: &[Stage {
			label: "Num of Ind Vars:",
			role: Role::Count(1, 10),
		}],
		fields: &[
			field("Y List:", Kind::List),
			field("X# List:", Kind::List).repeat(10),
			field("X Values List:", Kind::List),
			field("Save RegEqn to:", Kind::RegEqn).default("f1").optional(),
			field("C Level:", Kind::Value).default("0.95").optional(),
		],
	},
];

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	fn values(v: &[&str]) -> Vec<String> {
		v.iter().map(|s| (*s).to_owned()).collect()
	}

	#[test]
	fn table_has_every_dialog() {
		assert_eq!(DIALOGS.len(), 56);
		let mut ids: Vec<_> = DIALOGS.iter().map(|d| d.id).collect();
		ids.sort_unstable();
		ids.dedup();
		assert_eq!(ids.len(), 56);
	}

	#[test]
	fn stages_choose_the_fields() {
		let z = find("zTest").unwrap();
		let labels = |s: &[i32]| z.shown(s).into_iter().map(|f| f.label).collect::<Vec<_>>();
		assert_eq!(
			labels(&[0]),
			["μ0:", "σ:", "List:", "Frequency List:", "Alternate Hyp:"]
		);
		assert_eq!(labels(&[1]), ["μ0:", "σ:", "\u{F003}:", "n:", "Alternate Hyp:"]);
		let one = find("OneVar").unwrap();
		assert_eq!(one.shown(&[1]).len(), 4);
		let three: Vec<_> = one.shown(&[3]).into_iter().map(|f| f.label).collect();
		assert_eq!(three, ["X1 List:", "X2 List:", "X3 List:"]);
		let anova = find("ANOVA").unwrap();
		assert_eq!(anova.shown(&[0, 3]).len(), 3);
		assert_eq!(anova.shown(&[1, 2]).len(), 3);
	}

	#[test]
	fn commands_take_the_fields_in_order() {
		let n = find("normCdf").unwrap();
		let v = n.shown(&[]).iter().map(|f| f.default.to_owned()).collect::<Vec<_>>();
		assert_eq!(v, ["−∞", "", "0", "1"]);
		assert_eq!(n.command(&[], &v), Err("Field # 2:\n  Upper Bound:".to_owned()));
		assert_eq!(
			n.command(&[], &values(&["−∞", "1.96", "0", "1"])).unwrap(),
			"normCdf(−∞,1.96,0,1)"
		);
		let b = find("binomPdf").unwrap();
		assert_eq!(b.command(&[], &values(&["4", "0.5", ""])).unwrap(), "binomPdf(4,0.5)");
	}

	/// Each distribution with the values typed in TI and the defaults left alone, and the entry TI stored
	/// (`_study/calc-dialogs`, session b).
	#[test]
	fn distributions_as_ti_stores_them() {
		for (id, typed, want) in [
			("invNorm", &["0.95"][..], "invNorm(0.95,0,1)"),
			("invt", &["0.95", "4"], "invt(0.95,4)"),
			("invChi2", &["0.95", "4"], "invχ²(0.95,4)"),
			("invF", &["0.95", "3", "10"], "inv\u{F021}(0.95,3,10)"),
			("normPdf", &["3"], "normPdf(3,0,1)"),
			("normCdf", &["", "5"], "normCdf(−∞,5,0,1)"),
			("tPdf", &["3", "4"], "tPdf(3,4)"),
			("tCdf", &["", "5", "4"], "tCdf(−∞,5,4)"),
			("chi2Pdf", &["3", "4"], "χ²Pdf(3,4)"),
			("chi2Cdf", &["", "5", "4"], "χ²Cdf(0,5,4)"),
			("FPdf", &["3", "3", "10"], "\u{F021}Pdf(3,3,10)"),
			("FCdf", &["", "5", "3", "10"], "\u{F021}Cdf(0,5,3,10)"),
			("binomPdf", &["10", "0.3", "3"], "binomPdf(10,0.3,3)"),
			("binomCdf", &["10", "0.3", "", "5"], "binomCdf(10,0.3,0,5)"),
			("invBinom", &["0.6", "10", "0.3"], "invBinom(0.6,10,0.3)"),
			("invBinomN", &["0.6", "0.3", "3"], "invBinomN(0.6,0.3,3)"),
			("poissPdf", &["3.2", "3"], "poissPdf(3.2,3)"),
			("poissCdf", &["3.2", "", "5"], "poissCdf(3.2,0,5)"),
			("geomPdf", &["0.3", "3"], "geomPdf(0.3,3)"),
			("geomCdf", &["0.3", "", "5"], "geomCdf(0.3,1,5)"),
		] {
			let d = find(id).unwrap();
			let v: Vec<String> = d
				.shown(&[])
				.iter()
				.enumerate()
				.map(|(i, f)| {
					typed
						.get(i)
						.filter(|t| !t.is_empty())
						.map_or(f.default, |t| t)
						.to_owned()
				})
				.collect();
			assert_eq!(d.command(&[], &v).unwrap(), want, "{id}");
		}
	}

	/// The values of `d`'s shown fields: those named in `typed` by label, the defaults elsewhere.
	fn by_label(d: &Dialog, stages: &[i32], typed: &[(&str, &str)]) -> Vec<String> {
		d.shown(stages)
			.iter()
			.map(|f| {
				let t = typed.iter().find(|(l, _)| *l == f.label).map(|(_, v)| *v);
				t.unwrap_or(f.default).to_owned()
			})
			.collect()
	}

	/// Every Stat Tests dialog as TI 6.3 stored its entry (`_study/calc-dialogs`, session d3; choices left on
	/// their first item).
	#[test]
	fn stat_tests_as_ti_stores_them() {
		// Session s4: `Ha: μ < μ0` is −1, `Ha: μ > μ0` is 1.
		let z = find("zTest").unwrap().shown(&[0]);
		let Some(Kind::Choice(c)) = z.iter().find(|f| f.label == "Alternate Hyp:").map(|f| f.kind) else {
			panic!("no Alternate Hyp");
		};
		let value = |label: &str| c.iter().find(|x| x.0 == label).map(|x| choice_value(x.1));
		assert_eq!(value("Ha: μ < μ0").as_deref(), Some("−1"));
		assert_eq!(value("Ha: μ > μ0").as_deref(), Some("1"));
		let hyp = ("Alternate Hyp:", "0");
		for (id, stages, typed, want) in [
			(
				"zTest",
				&[0][..],
				&[("μ0:", "3"), ("σ:", "1"), ("List:", "a"), hyp][..],
				"zTest 3,1,a,1,0: stat.results",
			),
			(
				"zTest",
				&[1],
				&[("μ0:", "3"), ("σ:", "1"), ("\u{F003}:", "2.5"), ("n:", "20"), hyp],
				"zTest 3,1,2.5,20,0: stat.results",
			),
			// Session s4: the second and third choices (TI writes −1 with its own minus).
			(
				"zTest",
				&[0],
				&[("μ0:", "3"), ("σ:", "1"), ("List:", "a"), ("Alternate Hyp:", "−1")],
				"zTest 3,1,a,1,−1: stat.results",
			),
			(
				"zTest",
				&[0],
				&[("μ0:", "3"), ("σ:", "1"), ("List:", "a"), ("Alternate Hyp:", "1")],
				"zTest 3,1,a,1,1: stat.results",
			),
			(
				"tTest",
				&[0],
				&[("μ0:", "3"), ("List:", "a"), hyp],
				"tTest 3,a,1,0: stat.results",
			),
			(
				"tTest",
				&[1],
				&[("μ0:", "3"), ("\u{F003}:", "2.5"), ("Sx:", "1.2"), ("n:", "20"), hyp],
				"tTest 3,2.5,1.2,20,0: stat.results",
			),
			(
				"zTest_2Samp",
				&[0],
				&[("σ1:", "1"), ("σ2:", "2"), ("List 1:", "a"), ("List 2:", "d"), hyp],
				"zTest_2Samp 1,2,a,d,1,1,0: stat.results",
			),
			(
				"zTest_2Samp",
				&[1],
				&[
					("σ1:", "1"),
					("σ2:", "2"),
					("\u{F003}1:", "2.5"),
					("n1:", "20"),
					("\u{F003}2:", "3"),
					("n2:", "25"),
					hyp,
				],
				"zTest_2Samp 1,2,2.5,20,3,25,0: stat.results",
			),
			(
				"tTest_2Samp",
				&[0],
				&[("List 1:", "a"), ("List 2:", "d"), hyp, ("Pooled:", "0")],
				"tTest_2Samp a,d,1,1,0,0: stat.results",
			),
			(
				"tTest_2Samp",
				&[1],
				&[
					("\u{F003}1:", "2.5"),
					("Sx1:", "1.2"),
					("n1:", "20"),
					("\u{F003}2:", "3"),
					("Sx2:", "1.5"),
					("n2:", "25"),
					hyp,
					("Pooled:", "0"),
				],
				"tTest_2Samp 2.5,1.2,20,3,1.5,25,0,0: stat.results",
			),
			(
				"zTest_1Prop",
				&[],
				&[("P0:", "0.5"), ("Successes, x:", "3"), ("n:", "20"), hyp],
				"zTest_1Prop 0.5,3,20,0: stat.results",
			),
			(
				"zTest_2Prop",
				&[],
				&[
					("Successes, x1:", "12"),
					("n1:", "20"),
					("Successes, x2:", "15"),
					("n2:", "25"),
					hyp,
				],
				"zTest_2Prop 12,20,15,25,0: stat.results",
			),
			(
				"FTest_2Samp",
				&[0],
				&[("List 1:", "a"), ("List 2:", "d"), hyp],
				"\u{F021}Test_2Samp a,d,1,1,0: stat.results",
			),
			(
				"FTest_2Samp",
				&[1],
				&[("Sx1:", "1.2"), ("n1:", "20"), ("Sx2:", "1.5"), ("n2:", "25"), hyp],
				"\u{F021}Test_2Samp 1.2,20,1.5,25,0: stat.results",
			),
			(
				"LinRegtTest",
				&[],
				&[("X List:", "a"), ("Y List:", "d"), hyp],
				"LinRegtTest a,d,1,0: CopyVar stat.RegEqn,f1: stat.results",
			),
			(
				"MultRegTests",
				&[1],
				&[("Y List:", "a"), ("X1 List:", "d"), ("Save RegEqn to:", "f2")],
				"MultRegTests a,d: CopyVar stat.RegEqn,f2: stat.results",
			),
			(
				"ANOVA",
				&[0, 2],
				&[("List 1:", "a"), ("List 2:", "d")],
				"ANOVA a,d: stat.results",
			),
			(
				"ANOVA",
				&[1, 2],
				&[("Group 1 Stats:", "{5,3,1.2}"), ("Group 2 Stats:", "{6,4,1.5}")],
				"ANOVA {5,3,1.2},{6,4,1.5},1: stat.results",
			),
			(
				"chi2GOF",
				&[],
				&[
					("Observed List:", "a"),
					("Expected List:", "d"),
					("Deg of Freedom, df:", "4"),
				],
				"χ²GOF a,d,4: stat.results",
			),
			("chi22way", &[], &[("Observed Matrix:", "m")], "χ²2way m: stat.results"),
			(
				"ANOVA2way",
				&[0, 2],
				&[("List 1:", "a"), ("List 2:", "d")],
				"ANOVA2way a,d: stat.results",
			),
			(
				"ANOVA2way",
				&[1, 2],
				&[
					("List 1:", "{1,2,3,4}"),
					("List 2:", "{2,3,4,6}"),
					("Lvls of Row Factor:", "2"),
				],
				"ANOVA2way {1,2,3,4},{2,3,4,6},2: stat.results",
			),
		] {
			let d = find(id).unwrap();
			assert_eq!(
				d.command(stages, &by_label(d, stages, typed)).unwrap(),
				want,
				"{id} {stages:?}"
			);
		}
	}

	/// Stat Calculations and Confidence Intervals as TI 6.3 stored them (`_study/calc-dialogs`, session c4; TI
	/// offers the next free function for RegEqn).
	#[test]
	fn calculations_and_intervals_as_ti_stores_them() {
		let xy = [("X List:", "a"), ("Y List:", "d")];
		let reg = |f: &'static str| [("X List:", "a"), ("Y List:", "d"), ("Save RegEqn to:", f)];
		for (id, stages, typed, want) in [
			// Session s4 (2026-12-12).
			("TwoVar", &[][..], &xy[..], "TwoVar a,d,1: stat.results"),
			(
				"CubicReg",
				&[],
				&reg("f1"),
				"CubicReg a,d,1: CopyVar stat.RegEqn,f1: stat.results",
			),
			(
				"ExpReg",
				&[],
				&reg("f2"),
				"ExpReg a,d,1: CopyVar stat.RegEqn,f2: stat.results",
			),
			(
				"LinRegBx",
				&[],
				&reg("f3"),
				"LinRegBx a,d,1: CopyVar stat.RegEqn,f3: stat.results",
			),
			(
				"LinRegtIntervals",
				&[1],
				&[xy[0], xy[1], ("Save RegEqn to:", "f4"), ("X Value:", "3")],
				"LinRegtIntervals a,d,1,1,3,0.95: CopyVar stat.RegEqn,f4: stat.results",
			),
			(
				"LnReg",
				&[][..],
				&reg("f1")[..],
				"LnReg a,d,1: CopyVar stat.RegEqn,f1: stat.results",
			),
			(
				"LogisticD",
				&[],
				&reg("f2"),
				"LogisticD a,d,64,1: CopyVar stat.RegEqn,f2: stat.results",
			),
			(
				"Logistic",
				&[],
				&reg("f3"),
				"Logistic a,d,1: CopyVar stat.RegEqn,f3: stat.results",
			),
			(
				"MedMed",
				&[],
				&reg("f3"),
				"MedMed a,d,1: CopyVar stat.RegEqn,f3: stat.results",
			),
			(
				"MultReg",
				&[1],
				&[("Y List:", "a"), ("X1 List:", "d"), ("Save RegEqn to:", "f4")],
				"MultReg a,d: CopyVar stat.RegEqn,f4: stat.results",
			),
			(
				"PowerReg",
				&[],
				&reg("f5"),
				"PowerReg a,d,1: CopyVar stat.RegEqn,f5: stat.results",
			),
			(
				"QuadReg",
				&[],
				&reg("f6"),
				"QuadReg a,d,1: CopyVar stat.RegEqn,f6: stat.results",
			),
			(
				"QuartReg",
				&[],
				&reg("f7"),
				"QuartReg a,d,1: CopyVar stat.RegEqn,f7: stat.results",
			),
			(
				"SinReg",
				&[],
				&reg("f8"),
				"SinReg a,d,8: CopyVar stat.RegEqn,f8: stat.results",
			),
			(
				"zInterval",
				&[0],
				&[("σ:", "1"), ("List:", "a")],
				"zInterval 1,a,1,0.95: stat.results",
			),
			(
				"zInterval",
				&[1],
				&[("σ:", "1"), ("\u{F003}:", "2.5"), ("n:", "20")],
				"zInterval 1,2.5,20,0.95: stat.results",
			),
			("tInterval", &[0], &[("List:", "a")], "tInterval a,1,0.95: stat.results"),
			(
				"tInterval",
				&[1],
				&[("\u{F003}:", "2.5"), ("Sx:", "1.2"), ("n:", "20")],
				"tInterval 2.5,1.2,20,0.95: stat.results",
			),
			(
				"zInterval_2Samp",
				&[0],
				&[("σ1:", "1"), ("σ2:", "2"), ("List 1:", "a"), ("List 2:", "d")],
				"zInterval_2Samp 1,2,a,d,1,1,0.95: stat.results",
			),
			(
				"zInterval_2Samp",
				&[1],
				&[
					("σ1:", "1"),
					("σ2:", "2"),
					("\u{F003}1:", "2.5"),
					("n1:", "20"),
					("\u{F003}2:", "3"),
					("n2:", "25"),
				],
				"zInterval_2Samp 1,2,2.5,20,3,25,0.95: stat.results",
			),
			(
				"tInterval_2Samp",
				&[0],
				&[("List 1:", "a"), ("List 2:", "d"), ("Pooled:", "0")],
				"tInterval_2Samp a,d,1,1,0.95,0: stat.results",
			),
			(
				"tInterval_2Samp",
				&[1],
				&[
					("\u{F003}1:", "2.5"),
					("Sx1:", "1.2"),
					("n1:", "20"),
					("\u{F003}2:", "3"),
					("Sx2:", "1.5"),
					("n2:", "25"),
					("Pooled:", "0"),
				],
				"tInterval_2Samp 2.5,1.2,20,3,1.5,25,0.95,0: stat.results",
			),
			(
				"zInterval_1Prop",
				&[],
				&[("Successes, x:", "3"), ("n:", "20")],
				"zInterval_1Prop 3,20,0.95: stat.results",
			),
			(
				"zInterval_2Prop",
				&[],
				&[
					("Successes, x1:", "12"),
					("n1:", "20"),
					("Successes, x2:", "15"),
					("n2:", "25"),
				],
				"zInterval_2Prop 12,20,15,25,0.95: stat.results",
			),
			(
				"LinRegtIntervals",
				&[0],
				&[xy[0], xy[1], ("Save RegEqn to:", "f9")],
				"LinRegtIntervals a,d,1,0,0.95: CopyVar stat.RegEqn,f9: stat.results",
			),
			(
				"MultRegIntervals",
				&[1],
				&[
					("Y List:", "a"),
					("X1 List:", "d"),
					("X Values List:", "{3}"),
					("Save RegEqn to:", "f10"),
				],
				"MultRegIntervals a,d,{3},0.95: CopyVar stat.RegEqn,f10: stat.results",
			),
		] {
			let d = find(id).unwrap();
			assert_eq!(
				d.command(stages, &by_label(d, stages, typed)).unwrap(),
				want,
				"{id} {stages:?}"
			);
		}
	}

	/// The entries TI 6.3 stored for these dialogs (`_study/calc-dialogs`, pilot 2).
	#[test]
	fn commands_as_ti_stores_them() {
		let p = find("normPdf").unwrap();
		assert_eq!(p.command(&[], &values(&["1.5", "0", "1"])).unwrap(), "normPdf(1.5,0,1)");
		let one = find("OneVar").unwrap();
		assert_eq!(
			one.command(&[2], &values(&["a", "b"])).unwrap(),
			"OneVar 2,a,b: stat.results"
		);
		assert_eq!(
			one.command(&[1], &values(&["a", "1", "c", "{1}"])).unwrap(),
			"OneVar a,1,c,{1}: stat.results"
		);
		assert_eq!(
			one.command(&[1], &values(&["a", "1", "", ""])).unwrap(),
			"OneVar a,1: stat.results"
		);
		let lin = find("LinRegMx").unwrap();
		assert_eq!(
			lin.command(&[], &values(&["3*a", "b", "f1", "1", "", ""])).unwrap(),
			"LinRegMx 3*a,b,1: CopyVar stat.RegEqn,f1: stat.results"
		);
		// Include Categories without a Category List: TI's Input Error names field 5.
		assert_eq!(
			lin.command(&[], &values(&["a", "b", "", "1", "", "{1}"])),
			Err("Field # 5:\n  Category List:".to_owned())
		);
	}

	#[test]
	fn every_command_parses() {
		for d in DIALOGS {
			let stages: Vec<i32> = d.stages.iter().map(|s| s.role.choices()[0].1).collect();
			let v: Vec<String> = d
				.shown(&stages)
				.iter()
				.map(|f| match f.kind {
					Kind::Choice(c) => c[0].1.to_string(),
					Kind::List => "l1".into(),
					Kind::Matrix => "m1".into(),
					Kind::RegEqn => "f1".into(),
					Kind::Note => String::new(),
					Kind::Value if f.default.is_empty() => "2".into(),
					Kind::Value => f.default.to_owned(),
				})
				.collect();
			let c = d.command(&stages, &v).unwrap();
			assert!(nspire_math::parse(&c).is_ok(), "{}: {c}", d.id);
		}
	}

	/// A value TI accepts in a field, by its label.
	pub(crate) fn sample(label: &str, kind: Kind, default: &str, k: usize) -> String {
		let lists = ["a", "b", "c", "d"];
		match kind {
			Kind::Choice(c) => c[0].1.to_string(),
			Kind::List if label.starts_with("Group") => ["{5,3,1.2}", "{6,4,1.5}"][k % 2].into(),
			// One x value per independent variable; the dialogs below are run with one.
			Kind::List if label == "X Values List:" => "{3}".into(),
			Kind::List
				if ["Frequency", "Category", "Include"]
					.iter()
					.any(|p| label.starts_with(p)) =>
			{
				default.into()
			}
			Kind::List => lists[k % 4].into(),
			Kind::Matrix => "m".into(),
			Kind::RegEqn => "f1".into(),
			Kind::Note => String::new(),
			Kind::Value => match label {
				l if l.contains("Prob") || l.starts_with("P0") => "0.3".into(),
				"Area:" | "C Level:" => "0.95".into(),
				l if l.starts_with("Successes") => "3".into(),
				l if l.starts_with('n') => "20".into(),
				"Lower Bound:" => "-1".into(),
				_ if !default.is_empty() => default.into(),
				_ => "2".into(),
			},
		}
	}

	/// The most that a dialog takes: each field filled, each list a different one.
	fn full(f: &Shown, k: usize, count: usize) -> String {
		match f.label.as_str() {
			l if l.starts_with("Frequency") || l == "Category List:" => "fr".into(),
			"Include Categories:" => "{0,1,2}".into(),
			"X Values List:" => format!("seq(k,k,1,{count})"),
			"Period:" => "7".into(),
			"Lvls of Row Factor:" => "3".into(),
			l if l.starts_with("Group") => format!("{{{},{k},1.5}}", k + 4),
			_ if f.kind == Kind::List => format!("x{k}"),
			l => sample(l, f.kind, f.default, k),
		}
	}

	/// Each dialog's command with each choice, evaluated by the CAS: no error. Needs giac.
	#[test]
	fn every_command_evaluates() {
		use nspire_cas::Cas;
		if nspire_cas::locate_giac().is_none() {
			return;
		}
		let mut cas = nspire_cas::GiacCas::new();
		let s = nspire_math::format::DisplaySettings::default();
		let mut stored = std::collections::BTreeSet::new();
		let mut run = |text: &str| {
			let e = nspire_math::parse(text).map_err(|e| e.to_string())?;
			cas.evaluate(&e, &s).map_err(|e| e.display())?;
			stored.extend(cas.definitions().into_iter().map(|(n, _)| n));
			Ok::<(), String>(())
		};
		for line in [
			"a:={1,2,3,4,5,6}",
			"b:={2,4,5,4,6,7}",
			"c:={1,3,2,5,4,6}",
			"d:={3,5,4,6,8,9}",
			"m:=[[10,20][30,40]]",
		] {
			run(line).unwrap();
		}
		run("fr:={1,2,1,0,1,2,1,1,2,1,1,2,1,1,2}").unwrap();
		for k in 0..22 {
			run(&format!("x{k}:=seq(1+mod(j^3+{k}*j^2+{}*j+{k},23),j,1,15)", k * k + 3)).unwrap();
		}
		let mut failed = Vec::new();
		for d in DIALOGS {
			let methods = match d.stages.first().map(|s| s.role) {
				Some(Role::Method(m)) => m.iter().map(|c| c.1).collect(),
				_ => vec![0],
			};
			for (method, most) in methods.iter().flat_map(|m| [(*m, false), (*m, true)]) {
				let stages: Vec<i32> = (d.stages.iter())
					.map(|s| match s.role {
						Role::Method(_) => method,
						Role::Count(least, last) => {
							if most {
								last
							} else {
								least
							}
						}
					})
					.collect();
				let count = d.chosen(&stages).1.unwrap_or(1) as usize;
				let shown = d.shown(&stages);
				let sampled = |(k, f): (usize, &Shown)| match most {
					true => full(f, k, count),
					false if f.optional => String::new(),
					false => sample(&f.label, f.kind, f.default, k),
				};
				let v: Vec<String> = shown.iter().enumerate().map(sampled).collect();
				let c = d.command(&stages, &v).unwrap();
				if let Err(e) = run(&c) {
					failed.push(format!("{c}  ->  {e}"));
				}
			}
		}
		// Every stat.* name they store must be one the document takes, or the Calculator refuses the edit.
		assert!(
			stored.iter().filter(|n| n.starts_with("stat.")).count() > 50,
			"{stored:?}"
		);
		for name in stored {
			if !nspire_doc::sym::valid_name(&name) {
				failed.push(format!("{name:?} is refused as a variable name"));
			}
		}
		assert!(failed.is_empty(), "{}", failed.join("\n"));
	}

	/// TI greys `(optional)` into Save RegEqn to and Period, not into the category fields.
	#[test]
	fn optional_hints_as_ti_shows_them() {
		let hinted = |id: &str| -> Vec<String> {
			find(id)
				.unwrap()
				.shown(&[])
				.into_iter()
				.filter(|f| f.hint)
				.map(|f| f.label)
				.collect()
		};
		assert_eq!(hinted("CubicReg"), ["Save RegEqn to:"]);
		assert_eq!(hinted("SinReg"), ["Save RegEqn to:", "Period:"]);
		assert!(find("binomCdf").unwrap().shown(&[]).iter().all(|f| !f.hint));
	}

	#[test]
	fn regeqn_takes_the_next_free_function() {
		assert_eq!(free_function(&[]), "f1");
		assert_eq!(free_function(&["F1".into(), "f2".into(), "f4".into()]), "f3");
	}

	#[test]
	fn catalog_entries_find_their_dialog() {
		// TI's Catalog inserts with the wizard flag (catalog.tsv), both spellings.
		for insert in [
			"normCdf(",
			"OneVar ",
			"χ²GOF ",
			"chi2GOF ",
			"\u{F021}Test_2Samp ",
			"invChi2(",
			"zInterval_1Prop ",
		] {
			assert!(for_catalog(insert).is_some(), "{insert}");
		}
		assert_eq!(for_catalog("χ²Pdf(").map(|d| d.id), Some("chi2Pdf"));
		assert_eq!(catalog_dialog("cPolyRoots("), Some("polyRoots"));
		assert_eq!(catalog_dialog("ClearAZ"), Some("ClearAZ"));
		assert_eq!(catalog_dialog("linSolve("), Some("linSolveSystem"));
		assert_eq!(catalog_dialog("χ²GOF "), Some("chi2GOF"));
		assert!(for_catalog("factor(").is_none());
	}
}
