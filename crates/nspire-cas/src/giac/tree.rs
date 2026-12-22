//! The result tree the prelude's serializer emits, and its parser.
//!
//! Grammar (one line of ASCII):
//!
//! ```text
//! tree := INT                      exact integer, maybe negative
//!       | (q INT INT)              rational
//!       | (f TEXT)                 float as Giac prints it at 14 digits ("0.5", "1", "6.6e+19", "0.12e15")
//!       | (c tree tree)            complex number: real part, imaginary part
//!       | (i CODES)                identifier
//!       | (s CODES)                string
//!       | (v SUBTYPE tree*)        vector: subtype 23 is a TI list, 0 a vector or matrix row
//!       | (o CODES tree*)          symbolic: operator name and arguments
//!       | (fn)                     a function object
//!       | (r CODES)                anything else, printed
//! CODES := .b.b.b.                 UTF-8 bytes in decimal
//! ```

use super::process::decode_codes;
use num_bigint::BigInt;

/// One node of an engine result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tree {
	/// An exact integer.
	Int(BigInt),
	/// An exact fraction (denominator > 1).
	Rat(BigInt, BigInt),
	/// A float as Giac printed it.
	Float(String),
	/// A complex number.
	Complex(Box<Tree>, Box<Tree>),
	/// An identifier.
	Ident(String),
	/// A string.
	Str(String),
	/// A vector with Giac's subtype.
	Vec(u32, Vec<Tree>),
	/// A symbolic expression: operator (quotes removed) and arguments.
	Op(String, Vec<Tree>),
	/// A function object.
	Func,
	/// Anything else, as printed.
	Raw(String),
}

impl Tree {
	/// The height as a [`MathNode`](nspire_math::MathNode), where a sum is as tall as it is long.
	pub(crate) fn height(&self) -> usize {
		let tallest = |t: &[Tree]| t.iter().map(Tree::height).max().unwrap_or(0);
		match self {
			Tree::Op(_, args) => args.len().max(1) + tallest(args),
			Tree::Vec(_, items) => 1 + tallest(items),
			Tree::Complex(re, im) => 2 + re.height().max(im.height()),
			_ => 1,
		}
	}
}

/// Giac's vector subtype of a TI list `{…}`.
pub(crate) const LIST_SUBTYPE: u32 = 23;

/// Parse one serialized tree; `None` when the text does not follow the grammar.
pub(crate) fn parse_tree(text: &str) -> Option<Tree> {
	let tokens = tokenize(text);
	let mut pos = 0;
	let tree = parse_at(&tokens, &mut pos, 0)?;
	(pos == tokens.len()).then_some(tree)
}

fn tokenize(text: &str) -> Vec<&str> {
	let mut out = Vec::new();
	let mut start = None;
	for (i, c) in text.char_indices() {
		match c {
			'(' | ')' | ' ' => {
				if let Some(s) = start.take() {
					out.push(&text[s..i]);
				}
				if c != ' ' {
					out.push(&text[i..i + 1]);
				}
			}
			_ => {
				if start.is_none() {
					start = Some(i);
				}
			}
		}
	}
	if let Some(s) = start {
		out.push(&text[s..]);
	}
	out
}

fn parse_at(tokens: &[&str], pos: &mut usize, depth: u32) -> Option<Tree> {
	if depth > 2000 {
		return None;
	}
	let tok = *tokens.get(*pos)?;
	*pos += 1;
	if tok != "(" {
		if tok == "true" || tok == "false" {
			return Some(Tree::Ident(tok.to_owned()));
		}
		return tok.parse::<BigInt>().ok().map(Tree::Int);
	}
	let head = *tokens.get(*pos)?;
	*pos += 1;
	let mut atom = || {
		let t = *tokens.get(*pos)?;
		*pos += 1;
		Some(t)
	};
	let tree = match head {
		"q" => {
			let n = atom()?.parse().ok()?;
			let d = atom()?.parse().ok()?;
			Tree::Rat(n, d)
		}
		"f" => Tree::Float(atom()?.to_owned()),
		"i" => Tree::Ident(decode_codes(atom()?)?),
		"s" => Tree::Str(decode_codes(atom()?)?),
		"r" => Tree::Raw(decode_codes(atom()?)?),
		"fn" => Tree::Func,
		"c" => {
			let re = parse_at(tokens, pos, depth + 1)?;
			let im = parse_at(tokens, pos, depth + 1)?;
			Tree::Complex(Box::new(re), Box::new(im))
		}
		"v" => {
			let subtype = atom()?.parse().ok()?;
			Tree::Vec(subtype, children(tokens, pos, depth)?)
		}
		"o" => {
			let name = decode_codes(atom()?)?;
			let name = name
				.strip_prefix('\'')
				.and_then(|n| n.strip_suffix('\''))
				.unwrap_or(&name)
				.to_owned();
			Tree::Op(name, children(tokens, pos, depth)?)
		}
		_ => return None,
	};
	if !matches!(head, "v" | "o") {
		if tokens.get(*pos) != Some(&")") {
			return None;
		}
		*pos += 1;
	}
	Some(tree)
}

/// Trees up to and including the closing parenthesis.
fn children(tokens: &[&str], pos: &mut usize, depth: u32) -> Option<Vec<Tree>> {
	let mut out = Vec::new();
	loop {
		if *tokens.get(*pos)? == ")" {
			*pos += 1;
			return Some(out);
		}
		out.push(parse_at(tokens, pos, depth + 1)?);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_every_form() {
		let t = parse_tree("(o .39.111.114.39. (o .39.61.39. (i .120.) (q -1 2)) (v 23 1 (f 2.5) (s .97.)))");
		assert_eq!(
			t,
			Some(Tree::Op(
				"or".into(),
				vec![
					Tree::Op(
						"=".into(),
						vec![Tree::Ident("x".into()), Tree::Rat((-1).into(), 2.into())]
					),
					Tree::Vec(
						23,
						vec![Tree::Int(1.into()), Tree::Float("2.5".into()), Tree::Str("a".into())]
					),
				]
			))
		);
		assert_eq!(
			parse_tree("(c 0 2)"),
			Some(Tree::Complex(
				Box::new(Tree::Int(0.into())),
				Box::new(Tree::Int(2.into()))
			))
		);
		assert_eq!(parse_tree("(fn)"), Some(Tree::Func));
		assert_eq!(
			parse_tree("-12345678901234567890"),
			Some(Tree::Int("-12345678901234567890".parse().unwrap_or_default()))
		);
		assert_eq!(parse_tree("(v 0)"), Some(Tree::Vec(0, vec![])));
	}

	#[test]
	fn rejects_malformed_text() {
		for bad in [
			"", "(", ")", "(q 1)", "(x 1)", "(i 120)", "1 2", "(v 0 1", "(f)", "(c 1)", "abc",
		] {
			assert_eq!(parse_tree(bad), None, "{bad}");
		}
	}
}
