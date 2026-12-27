//! [`MathNode`] → MathML for a web page, with the templates and brackets of [`crate::layout`].

use crate::chars;
use crate::layout::upright;
use crate::node::{MathNode, Template, prec};
use crate::printer::{PrintOptions, Printer, Sink, TextKind};

/// A `<math>` element that shows `n` as the program does.
pub fn to_mathml(n: &MathNode) -> String {
	format!(
		r#"<math xmlns="http://www.w3.org/1998/Math/MathML" displaystyle="true">{}</math>"#,
		row(n)
	)
}

/// A row of elements; `None` in place of an open bracket.
#[derive(Default)]
struct Row {
	items: Vec<Option<String>>,
	/// The lines above `items`: a `Func` or `Prgm` block has one for each statement.
	lines: Vec<String>,
	/// The text since an open quotation mark.
	quoted: Option<String>,
}

fn escape(s: &str) -> String {
	s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn text(s: &str) -> String {
	format!("<mtext>{}</mtext>", escape(s).replace(' ', "\u{A0}"))
}

fn op(s: &str) -> String {
	format!("<mo>{}</mo>", escape(s))
}

fn group(items: impl IntoIterator<Item = String>) -> String {
	let items: Vec<String> = items.into_iter().collect();
	match <[String; 1]>::try_from(items) {
		Ok([one]) => one,
		Err(items) => format!("<mrow>{}</mrow>", items.concat()),
	}
}

fn bracketed(open: &str, inner: &str, close: &str) -> String {
	let bar = |s: &str, form| format!(r#"<mo form="{form}" fence="true" stretchy="true">{s}</mo>"#);
	format!("<mrow>{}{inner}{}</mrow>", bar(open, "prefix"), bar(close, "postfix"))
}

fn table(rows: impl IntoIterator<Item = Vec<String>>, left: bool) -> String {
	let cell = if left {
		r#"<mtd style="text-align:left">"#
	} else {
		"<mtd>"
	};
	let rows = rows.into_iter().map(|r| {
		let cells: String = r.iter().map(|c| format!("{cell}{c}</mtd>")).collect();
		format!("<mtr>{cells}</mtr>")
	});
	format!("<mtable>{}</mtable>", rows.collect::<String>())
}

fn braced(rows: impl IntoIterator<Item = Vec<String>>) -> String {
	bracketed("{", &table(rows, true), "")
}

/// The body of a template, in brackets when its outer operator binds looser than `*`.
fn operand(n: &MathNode) -> String {
	if n.precedence() < prec::MUL && n.template().is_none() {
		bracketed("(", &row(n), ")")
	} else {
		row(n)
	}
}

fn row(n: &MathNode) -> String {
	let mut out = Row::default();
	Printer {
		out: &mut out,
		o: &PrintOptions::default(),
	}
	.node(n);
	out.finish()
}

fn template(t: Template<'_>) -> Option<String> {
	Some(match t {
		Template::Fraction { numerator, denominator } => {
			format!("<mfrac>{}{}</mfrac>", row(numerator), row(denominator))
		}
		Template::Sqrt(x) => format!("<msqrt>{}</msqrt>", row(x)),
		Template::NthRoot { radicand, index } => format!("<mroot>{}{}</mroot>", row(radicand), row(index)),
		Template::Abs(x) => bracketed("|", &row(x), "|"),
		Template::Matrix(rows) => bracketed(
			"[",
			&table(rows.iter().map(|r| r.iter().map(row).collect()), false),
			"]",
		),
		Template::Piecewise(args) => braced(args.chunks(2).map(|p| {
			let first = row(&p[0]);
			match p.get(1) {
				Some(cond) => vec![group([first, op(",")]), row(cond)],
				None => vec![first],
			}
		})),
		Template::System(args) => braced(args.iter().map(|a| vec![row(a)])),
		Template::Sum {
			body,
			variable,
			lower,
			upper,
		}
		| Template::Product {
			body,
			variable,
			lower,
			upper,
		} => {
			let sign = if matches!(t, Template::Sum { .. }) {
				"∑"
			} else {
				"∏"
			};
			let low = group([row(variable), op("="), row(lower)]);
			let sign = format!("<munderover>{}{low}{}</munderover>", op(sign), row(upper));
			group([sign, operand(body)])
		}
		Template::Integral { body, variable, bounds } => {
			let sign = match bounds {
				Some((a, b)) => format!("<msubsup>{}{}{}</msubsup>", op("∫"), row(a), row(b)),
				None => op("∫"),
			};
			let d = r#"<mspace width="0.15em"/><mi mathvariant="normal">d</mi>"#.to_owned();
			group([sign, operand(body), d, row(variable)])
		}
		Template::Derivative { body, variable, order } => {
			let d = r#"<mi mathvariant="normal">d</mi>"#;
			let raised = |base: String| match order {
				Some(n) => format!("<msup>{base}{}</msup>", row(n)),
				None => base,
			};
			let under = raised(group([d.to_owned(), row(variable)]));
			group([
				format!("<mfrac>{}{under}</mfrac>", raised(d.to_owned())),
				bracketed("(", &row(body), ")"),
			])
		}
		Template::Limit {
			body,
			variable,
			point,
			direction,
		} => {
			let mut to = row(point);
			if let Some(dir) = direction {
				let sign = match crate::eval::evaluate(dir, &crate::eval::NoEnvironment, &Default::default()) {
					Ok(crate::eval::Value::Number(n)) if n.to_f64() < 0.0 => "−",
					_ => "+",
				};
				to = format!("<msup>{to}{}</msup>", op(sign));
			}
			let arrow = r#"<mo stretchy="false">→</mo>"#.to_owned();
			let under = group([row(variable), arrow, to]);
			let lim = format!(r#"<munder><mo movablelimits="false">lim</mo>{under}</munder>"#);
			group([lim, r#"<mspace width="0.15em"/>"#.to_owned(), operand(body)])
		}
		Template::Log { argument, base } => {
			let log = format!("<msub><mi>log</mi>{}</msub>", row(base?));
			group([log, bracketed("(", &row(argument), ")")])
		}
		Template::Power { .. } | Template::Exp(_) | Template::Dms { .. } => return None,
	})
}

impl Row {
	fn push(&mut self, s: String) {
		self.items.push(Some(s));
	}

	fn end_line(&mut self) {
		let items = std::mem::take(&mut self.items);
		self.lines.push(group(items.into_iter().flatten()));
	}

	fn finish(mut self) -> String {
		self.end_line();
		if self.lines.len() == 1 {
			return self.lines.remove(0);
		}
		table(self.lines.into_iter().map(|l| vec![l]), true)
	}
}

impl Sink for Row {
	fn text(&mut self, s: &str) {
		if let Some(quoted) = &mut self.quoted {
			quoted.push_str(s);
			if s == "\"" {
				let t = self.quoted.take().unwrap_or_default();
				self.push(text(&chars::to_unicode(&t)));
			}
			return;
		}
		match s {
			"\"" => self.quoted = Some(s.to_owned()),
			"\n" | "" => {}
			"\r:" => self.end_line(),
			_ => {
				let s = chars::to_unicode(s);
				self.push(match s.as_str() {
					"−" | "±" | "∠" | "#" => format!(r#"<mo form="prefix">{s}</mo>"#),
					_ if s.contains(char::is_alphabetic) || s.contains([' ', '_']) => text(&s),
					_ => op(&s),
				});
			}
		}
	}

	fn styled(&mut self, s: &str, kind: TextKind) {
		let shown = escape(&chars::to_unicode(s));
		let one = shown.chars().count() == 1;
		self.push(match kind {
			TextKind::Number => format!("<mn>{shown}</mn>"),
			TextKind::Variable if one => format!("<mi>{shown}</mi>"),
			TextKind::Variable if !upright(s) => format!(r#"<mi style="font-style:italic">{shown}</mi>"#),
			TextKind::Operator => match s {
				"*" => op("·"),
				"-" => op("−"),
				"|" | "→" => format!(r#"<mo form="infix" stretchy="false">{s}</mo>"#),
				_ => op(s.trim()),
			},
			_ if one => format!(r#"<mi mathvariant="normal">{shown}</mi>"#),
			_ => format!("<mi>{shown}</mi>"),
		});
	}

	fn paren(&mut self, open: bool) {
		if open {
			return self.items.push(None);
		}
		let start = self.items.iter().rposition(Option::is_none);
		let inner = self.items.split_off(start.unwrap_or_default());
		let inner: String = inner.into_iter().flatten().collect();
		self.push(bracketed("(", &inner, ")"));
	}

	fn atomic_fractions(&self) -> bool {
		true
	}

	fn template(&mut self, n: &MathNode, _: &PrintOptions) -> bool {
		let made = n.template().and_then(template);
		let found = made.is_some();
		self.items.extend(made.map(Some));
		found
	}

	fn power(&mut self, exponent: &MathNode, _: &PrintOptions) -> bool {
		let base = self.items.pop().flatten().unwrap_or_default();
		self.push(format!("<msup>{base}{}</msup>", row(exponent)));
		true
	}
}

#[cfg(test)]
mod tests {
	use super::to_mathml;
	use crate::parse;

	fn inner(entry: &str) -> String {
		let all = to_mathml(&parse(entry).unwrap());
		let from = all.find('>').unwrap() + 1;
		all[from..].strip_suffix("</math>").unwrap().to_owned()
	}

	#[test]
	fn templates_and_brackets() {
		assert_eq!(inner("1/x"), "<mfrac><mn>1</mn><mi>x</mi></mfrac>");
		assert_eq!(inner("√(2)"), "<msqrt><mn>2</mn></msqrt>");
		// The exponent stands on the whole bracket.
		assert!(inner("(x+1)^2").starts_with("<msup><mrow><mo form=\"prefix\""));
		assert!(inner("x<\"a<b\"").ends_with("<mtext>\"a&lt;b\"</mtext></mrow>"));
		assert!(inner("[1,2]").contains("<mtr><mtd><mn>1</mn></mtd><mtd><mn>2</mn></mtd></mtr>"));
	}

	#[test]
	fn every_element_is_closed() {
		for entry in [
			"∫(x^2*sin(x),x,0,π)",
			"d(x^2,x,2)",
			"∑(1/k^2,k,1,∞)",
			"limit((1+1/n)^n,n,∞)",
			"piecewise(x,x<0,x^2)",
			"solve(x^2=2,x)|x>0",
			"root(x,3)+abs(x)+log(x,2)+@e^(-x)",
			"\"a (b\"&\"c\"",
			"Define f(x)=Func\n:Local a\n:a:=x\n:Return a\n:EndFunc",
			"{1,2,3}→l1",
			"5*_km▶_m",
			"not a and b",
		] {
			let xml = inner(entry);
			let tree = format!("<r>{xml}</r>");
			assert!(roxmltree::Document::parse(&tree).is_ok(), "{entry}: {xml}");
		}
	}
}
