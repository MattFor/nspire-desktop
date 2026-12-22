//! Lua values as TI linear text and back: the form in which a variable crosses to the document.

use mlua::{Lua, Value};

/// Bytes of one value.
const MAX: usize = 256 << 10;

/// `value` as TI text: a number, string, truth value, list or matrix; `None` for anything else, and for more than
/// [`MAX`] bytes.
pub(crate) fn to_ti(value: &Value) -> Option<String> {
	let mut out = String::new();
	if let Value::Table(t) = value
		&& let Ok(Value::Table(first)) = t.raw_get(1)
	{
		// A matrix: rows of one length.
		out.push('[');
		for i in 1..=t.raw_len() {
			let Ok(Value::Table(row)) = t.raw_get(i) else {
				return None;
			};
			if row.raw_len() != first.raw_len() {
				return None;
			}
			out.push('[');
			items(&row, &mut out)?;
			out.push(']');
		}
		out.push(']');
		return (first.raw_len() > 0).then_some(out);
	}
	if let Value::Table(t) = value {
		out.push('{');
		items(t, &mut out)?;
		out.push('}');
		// Keys that are no part of the list would be lost.
		return (t.pairs::<Value, Value>().count() == t.raw_len()).then_some(out);
	}
	plain(value, &mut out)?;
	Some(out)
}

fn items(t: &mlua::Table, out: &mut String) -> Option<()> {
	for i in 1..=t.raw_len() {
		if i > 1 {
			out.push(',');
		}
		plain(&t.raw_get::<Value>(i).ok()?, out)?;
	}
	Some(())
}

fn plain(v: &Value, out: &mut String) -> Option<()> {
	match v {
		Value::Integer(i) => out.push_str(&i.to_string()),
		Value::Number(n) if n.is_finite() => {
			if n.fract() == 0.0 && n.abs() < 1e15 {
				out.push_str(&format!("{n:.0}"));
			} else {
				out.push_str(&format!("{n:?}").replace('e', "\u{F000}"));
			}
		}
		Value::Number(n) if n.is_infinite() => out.push_str(if *n > 0.0 { "∞" } else { "-∞" }),
		Value::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
		Value::String(s) => {
			out.push('"');
			out.push_str(&s.to_string_lossy().replace('"', "\"\""));
			out.push('"');
		}
		_ => return None,
	}
	(out.len() <= MAX).then_some(())
}

/// TI text as a Lua value; `None` when Lua has no such type (`x+1`, `undef`).
pub(crate) fn from_ti(lua: &Lua, text: &str) -> mlua::Result<Option<Value>> {
	let mut rest = text.trim();
	let v = parse(lua, &mut rest, 0)?;
	Ok(v.filter(|_| rest.trim_start().is_empty()))
}

fn parse(lua: &Lua, rest: &mut &str, depth: usize) -> mlua::Result<Option<Value>> {
	*rest = rest.trim_start();
	let Some(first) = rest.chars().next() else {
		return Ok(None);
	};
	match first {
		'{' | '[' if depth < 2 => {
			let end = if first == '{' { '}' } else { ']' };
			let t = lua.create_table()?;
			*rest = &rest[1..];
			loop {
				*rest = rest.trim_start_matches([' ', ',', ';']);
				if let Some(r) = rest.strip_prefix(end) {
					*rest = r;
					return Ok(Some(Value::Table(t)));
				}
				match parse(lua, rest, depth + 1)? {
					Some(v) => t.raw_push(v)?,
					None => return Ok(None),
				}
			}
		}
		'"' => {
			let mut s = String::new();
			let mut chars = rest[1..].char_indices().peekable();
			while let Some((i, c)) = chars.next() {
				if c != '"' {
					s.push(c);
				} else if chars.next_if(|(_, c)| *c == '"').is_some() {
					s.push('"');
				} else {
					*rest = &rest[i + 2..];
					return Ok(Some(Value::String(lua.create_string(s)?)));
				}
			}
			Ok(None)
		}
		_ => {
			let end = rest.find([',', ';', '}', ']', ' ']).unwrap_or(rest.len());
			let (word, r) = rest.split_at(end);
			*rest = r;
			let number: String = word
				.chars()
				.map(|c| match c {
					'\u{2212}' => '-',
					'\u{F000}' | '\u{1D07}' | 'E' => 'e',
					c => c,
				})
				.collect();
			Ok(match word {
				"true" => Some(Value::Boolean(true)),
				"false" => Some(Value::Boolean(false)),
				_ if number == "∞" => Some(Value::Number(f64::INFINITY)),
				_ if number == "-∞" => Some(Value::Number(f64::NEG_INFINITY)),
				// Not Rust's `inf`, `nan` and `infinity`.
				_ if number.contains(|c: char| c.is_ascii_digit()) => number.parse().ok().map(Value::Number),
				_ => None,
			})
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn values_cross_both_ways() {
		let lua = Lua::new();
		for (source, ti) in [
			("1.5", "1.5"),
			("-3", "-3"),
			("1e300", "1\u{F000}300"),
			("1.5e-9", "1.5\u{F000}-9"),
			("{1/0, -1/0}", "{∞,-∞}"),
			("true", "true"),
			("'a \"b\"'", "\"a \"\"b\"\"\""),
			("{1, 2.25, 'x'}", "{1,2.25,\"x\"}"),
			("{}", "{}"),
			("{{1, 2}, {3, 4}}", "[[1,2][3,4]]"),
		] {
			let v: Value = lua.load(format!("return {source}")).eval().unwrap();
			assert_eq!(to_ti(&v).as_deref(), Some(ti));
			let back = from_ti(&lua, ti).unwrap().unwrap();
			assert_eq!(to_ti(&back).as_deref(), Some(ti));
		}
		for source in ["0/0", "print", "{a = 1}", "{1, {2}}", "{{1}, {2, 3}}", "{{}}"] {
			let v: Value = lua.load(format!("return {source}")).eval().unwrap();
			assert_eq!(to_ti(&v), None, "{source}");
		}
		let big: Value = lua.load("return string.rep('x', 300000)").eval().unwrap();
		assert_eq!(to_ti(&big), None);
		for ti in ["x+1", "undef", "inf", "{1,x}", "{1", "\"a", "", "[[1", "((((", "1 2"] {
			assert!(from_ti(&lua, ti).unwrap().is_none(), "{ti}");
		}
		let v = from_ti(&lua, "\u{2212}1.5\u{F000}3").unwrap().unwrap();
		assert_eq!(v.as_f64(), Some(-1500.0));
	}
}
