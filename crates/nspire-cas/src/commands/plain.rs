//! Statistics commands on plain values, without an engine: a page that draws a test computes it again from the
//! values the document holds.

use super::Host;
use crate::error::CasError;
use nspire_math::MathNode;
use nspire_math::eval::{EvalError, NoEnvironment, Value, evaluate};
use nspire_math::format::DisplaySettings;

/// Knows no variables and keeps the numbers a command stores.
#[derive(Default)]
struct Plain {
	settings: DisplaySettings,
	numbers: Vec<(String, f64)>,
}

impl Host for Plain {
	fn settings(&self) -> &DisplaySettings {
		&self.settings
	}

	fn concrete(&mut self, n: &MathNode) -> Result<Value, CasError> {
		evaluate(n, &NoEnvironment, &self.settings).map_err(|e| match e {
			EvalError::Ti { code, .. } => CasError::ti(code),
			EvalError::NeedsCas => CasError::ti(1060),
		})
	}

	fn evaluate(&mut self, n: &MathNode) -> Result<MathNode, CasError> {
		Ok(n.clone())
	}

	fn evaluate_text(&mut self, n: &MathNode) -> Result<MathNode, CasError> {
		self.evaluate(n)
	}

	fn store(&mut self, name: &str, value: MathNode) -> Result<(), CasError> {
		if let Ok(Value::Number(v)) = self.concrete(&value) {
			let name = name.strip_prefix("stat.").unwrap_or(name);
			self.numbers.push((name.to_owned(), v.to_f64()));
		}
		Ok(())
	}

	fn go_on(&self) -> Result<(), CasError> {
		Ok(())
	}

	fn delete_prefixed(&mut self, _: &str) -> Result<(), CasError> {
		Ok(())
	}

	fn store_function(&mut self, _: &str, _: &[&str], _: MathNode) -> Result<(), CasError> {
		Ok(())
	}

	fn recall(&self, _: &str) -> Option<MathNode> {
		None
	}

	fn body(&self, _: &str) -> Option<MathNode> {
		None
	}

	fn set_locked(&mut self, _: &str, _: bool) {}

	fn is_locked(&self, _: &str) -> bool {
		false
	}

	fn type_of(&self, _: &str) -> &'static str {
		"NONE"
	}

	fn copy(&mut self, _: &str, _: &str) -> Result<(), CasError> {
		Err(CasError::ti(960))
	}

	fn variables(&self) -> Vec<(String, &'static str, &'static str, bool)> {
		Vec::new()
	}
}

/// The numbers the statistics command `name` (`tTest`) stores for `args`, without `stat.`: `t`, `PVal`, `df`, …
/// An empty argument is one left out. None when an argument is not a plain value or the command gives an error.
pub fn statistics(name: &str, args: &[String]) -> Option<Vec<(String, f64)>> {
	let nodes = args.iter().map(|a| match a.trim() {
		"" => Some(MathNode::Missing),
		a => nspire_math::parse(a).ok(),
	});
	let nodes: Vec<MathNode> = nodes.collect::<Option<_>>()?;
	let mut host = Plain::default();
	// TI writes the F of its F commands as U+F021.
	let name = name.to_lowercase().replace('\u{F021}', "f");
	super::stats::command(&mut host, &name, &nodes).ok()??;
	Some(host.numbers)
}

#[cfg(test)]
mod tests {
	use super::statistics;

	#[test]
	fn tests_compute_from_plain_values() {
		let get = |name: &str, args: &[&str], what: &str| {
			let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
			let all = statistics(name, &args)?;
			all.into_iter().find(|(n, _)| n == what).map(|(_, v)| v)
		};
		let near = |v: Option<f64>, want: f64| v.is_some_and(|v| (v - want).abs() < 1e-9);
		// TI's own results for these two (its z Test and t Test on lists).
		assert!(near(
			get("zTest", &["2", "1", "{1,2,3,4,5}", "1", "0"], "PVal"),
			0.025347318677
		));
		assert!(near(get("tTest", &["1", "{1,2,3}", "1", "0"], "t"), 1.7320508075689));
		assert!(near(
			get("tTest", &["1", "{1,2,3}", "1", "0"], "PVal"),
			0.22540333075852
		));
		assert!(near(get("tTest", &["1", "{1,2,3}", "", "0"], "df"), 2.0));
		assert!(near(
			get("\u{F021}Test_2Samp", &["2", "5", "1", "9", "0"], "dfDenom"),
			8.0
		));
		assert_eq!(get("tTest", &["1", "xs"], "t"), None);
		assert_eq!(get("Fill", &["1", "2"], "t"), None);
	}
}
