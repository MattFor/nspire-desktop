//! The line codec of the interpreter channel: Python literals both ways.
//!
//! The interpreter writes `repr()` of tuples (one per line, escapes keep every line single-line and binary-safe);
//! the host writes Python literals that the boot code reads with `eval`.

use crate::Value;

/// The deepest nesting a line may have. User code can write any line on the channel, and each level is a
/// recursion on the host's stack.
const MAX_DEPTH: usize = 64;

/// Parses one `repr()` line. `None` for anything that is not a well-formed literal, or nested deeper than
/// `MAX_DEPTH`.
pub(crate) fn parse(line: &str) -> Option<Value> {
	let mut p = Parser {
		s: line,
		i: 0,
		depth: 0,
	};
	let v = p.value()?;
	p.ws();
	(p.i == line.len()).then_some(v)
}

struct Parser<'a> {
	s: &'a str,
	i: usize,
	depth: usize,
}

impl Parser<'_> {
	fn rest(&self) -> &str {
		&self.s[self.i..]
	}

	fn peek(&self) -> Option<u8> {
		self.s.as_bytes().get(self.i).copied()
	}

	fn ws(&mut self) {
		while self.peek() == Some(b' ') {
			self.i += 1;
		}
	}

	fn value(&mut self) -> Option<Value> {
		self.ws();
		match self.peek()? {
			b'(' => self.seq(b')'),
			b'[' => self.seq(b']'),
			b'\'' | b'"' => self.string().map(Value::Str),
			b'T' => self.word("True", Value::Bool(true)),
			b'F' => self.word("False", Value::Bool(false)),
			b'N' => self.word("None", Value::None),
			_ => self.number(),
		}
	}

	fn word(&mut self, w: &str, v: Value) -> Option<Value> {
		self.rest().starts_with(w).then(|| {
			self.i += w.len();
			v
		})
	}

	fn seq(&mut self, close: u8) -> Option<Value> {
		if self.depth == MAX_DEPTH {
			return None;
		}
		self.i += 1;
		let mut items = Vec::new();
		loop {
			self.ws();
			if self.peek()? == close {
				self.i += 1;
				return Some(Value::List(items));
			}
			self.depth += 1;
			let item = self.value();
			self.depth -= 1;
			items.push(item?);
			self.ws();
			match self.peek()? {
				b',' => self.i += 1,
				c if c == close => {}
				_ => return None,
			}
		}
	}

	fn string(&mut self) -> Option<String> {
		let quote = self.peek()? as char;
		self.i += 1;
		let mut out = String::new();
		let mut chars = self.rest().char_indices();
		while let Some((at, c)) = chars.next() {
			match c {
				c if c == quote => {
					self.i += at + 1;
					return Some(out);
				}
				'\\' => {
					let (_, e) = chars.next()?;
					match e {
						'n' => out.push('\n'),
						'r' => out.push('\r'),
						't' => out.push('\t'),
						'0' => out.push('\0'),
						'\\' | '\'' | '"' => out.push(e),
						'x' | 'u' | 'U' => {
							let len = match e {
								'x' => 2,
								'u' => 4,
								_ => 8,
							};
							let mut code = 0u32;
							for _ in 0..len {
								code = code * 16 + chars.next()?.1.to_digit(16)?;
							}
							out.push(char::from_u32(code)?);
						}
						_ => return None,
					}
				}
				c => out.push(c),
			}
		}
		None
	}

	fn number(&mut self) -> Option<Value> {
		let rest = self.rest();
		let len = rest
			.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.')))
			.unwrap_or(rest.len());
		let text = &rest[..len];
		let v = if let Ok(i) = text.parse::<i64>() {
			Value::Int(i)
		} else if !text.is_empty() && text.trim_start_matches('-').bytes().all(|b| b.is_ascii_digit()) {
			Value::BigInt(text.to_string())
		} else {
			Value::Float(text.parse::<f64>().ok()?)
		};
		self.i += len;
		Some(v)
	}
}

/// Appends `v` as a Python literal.
pub(crate) fn literal(v: &Value, out: &mut String) {
	match v {
		Value::None => out.push_str("None"),
		Value::Bool(true) => out.push_str("True"),
		Value::Bool(false) => out.push_str("False"),
		Value::Int(i) => out.push_str(&i.to_string()),
		Value::BigInt(s) if is_integer(s) => out.push_str(s),
		Value::BigInt(_) => out.push_str("None"),
		Value::Float(f) if f.is_nan() => out.push_str("float('nan')"),
		Value::Float(f) if f.is_infinite() => out.push_str(if *f > 0.0 { "float('inf')" } else { "float('-inf')" }),
		Value::Float(f) => out.push_str(&format!("{f:?}")),
		Value::Str(s) => {
			out.push('"');
			for c in s.chars() {
				match c {
					'"' => out.push_str("\\\""),
					'\\' => out.push_str("\\\\"),
					'\n' => out.push_str("\\n"),
					'\r' => out.push_str("\\r"),
					'\t' => out.push_str("\\t"),
					c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
					c => out.push(c),
				}
			}
			out.push('"');
		}
		Value::List(items) => {
			out.push('[');
			for (n, item) in items.iter().enumerate() {
				if n > 0 {
					out.push_str(", ");
				}
				literal(item, out);
			}
			out.push(']');
		}
	}
}

fn is_integer(s: &str) -> bool {
	let digits = s.strip_prefix('-').unwrap_or(s);
	!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// One host-to-interpreter line: a tuple of literals.
pub(crate) fn tuple(items: &[Value]) -> String {
	let mut out = String::from("(");
	for item in items {
		literal(item, &mut out);
		out.push_str(", ");
	}
	out.push_str(")\n");
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_repr_of_nested_tuples() {
		let v = parse(r#"('c', 3, 'store', 'a', -2, 1.5e-07, [1, 2], True, None, (), "it's")"#).unwrap();
		assert_eq!(
			v,
			Value::List(vec![
				"c".into(),
				Value::Int(3),
				"store".into(),
				"a".into(),
				Value::Int(-2),
				Value::Float(1.5e-7),
				Value::List(vec![Value::Int(1), Value::Int(2)]),
				Value::Bool(true),
				Value::None,
				Value::List(vec![]),
				"it's".into(),
			])
		);
	}

	#[test]
	fn parses_escapes_unicode_and_big_numbers() {
		assert_eq!(parse(r"'a\nb\x1e\\\'é'"), Some("a\nb\u{1e}\\'é".into()));
		assert_eq!(
			parse("1180591620717411303424"),
			Some(Value::BigInt("1180591620717411303424".into()))
		);
		assert_eq!(parse("inf"), Some(Value::Float(f64::INFINITY)));
		assert!(matches!(parse("nan"), Some(Value::Float(f)) if f.is_nan()));
	}

	#[test]
	fn rejects_malformed_lines() {
		for bad in [
			"",
			"(",
			"('a'",
			"'abc",
			"('a' 'b')",
			"Traceback (most recent call last):",
			"1 2",
			"(1,) x",
		] {
			assert_eq!(parse(bad), None, "{bad:?}");
		}
	}

	#[test]
	fn nesting_stops_at_max_depth() {
		let nested = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
		assert!(parse(&nested(MAX_DEPTH)).is_some());
		assert_eq!(parse(&nested(MAX_DEPTH + 1)), None);
		assert_eq!(parse(&"(".repeat(200_000)), None);
		assert_eq!(
			parse(&format!("({}1{})", "[".repeat(100_000), "]".repeat(100_000))),
			None
		);
	}

	#[test]
	fn literal_round_trips_through_parse() {
		let v = Value::List(vec![
			"quote \" backslash \\ newline \n tab \t nul \0 rs \u{1e} é ✓".into(),
			Value::Int(i64::MIN),
			Value::Float(0.1),
			Value::Float(1e300),
			Value::BigInt("-123456789012345678901234567890".into()),
			Value::Bool(false),
			Value::None,
		]);
		let mut s = String::new();
		literal(&v, &mut s);
		assert!(!s.contains('\n'));
		assert_eq!(parse(&s), Some(v));
	}

	#[test]
	fn literal_refuses_to_inject_through_big_int() {
		let mut s = String::new();
		literal(&Value::BigInt("1); __import__('x'".into()), &mut s);
		assert_eq!(s, "None");
	}
}
