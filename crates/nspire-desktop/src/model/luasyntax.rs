//! What the Script Editor colours in a Lua 5.1 script.

use super::doc::Token;

const KEYWORDS: [&str; 21] = [
	"and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or",
	"repeat", "return", "then", "true", "until", "while",
];

/// The spans to colour, as character offsets `(start, end, token)`, in order.
pub fn tokens(source: &str) -> Vec<(usize, usize, Token)> {
	let t: Vec<char> = source.chars().collect();
	let until = |from: usize, stop: &dyn Fn(char) -> bool| {
		t[from..].iter().position(|&c| stop(c)).map_or(t.len(), |n| from + n)
	};
	let mut out = Vec::new();
	let mut i = 0;
	while i < t.len() {
		let c = t[i];
		let comment = c == '-' && t.get(i + 1) == Some(&'-');
		let (end, token) = if comment {
			let end = long_bracket(&t, i + 2).unwrap_or_else(|| until(i, &|c| c == '\n'));
			(end, Some(Token::Comment))
		} else if c == '"' || c == '\'' {
			(quoted(&t, i), Some(Token::String))
		} else if let Some(end) = long_bracket(&t, i) {
			(end, Some(Token::String))
		} else if c.is_ascii_digit() || c == '.' && t.get(i + 1).is_some_and(char::is_ascii_digit) {
			(number(&t, i), Some(Token::Number))
		} else if c.is_ascii_alphabetic() || c == '_' {
			let end = until(i, &|c| !(c.is_ascii_alphanumeric() || c == '_'));
			let word: String = t[i..end].iter().collect();
			(end, KEYWORDS.contains(&word.as_str()).then_some(Token::Keyword))
		} else {
			(i + 1, None)
		};
		out.extend(token.map(|token| (i, end, token)));
		i = end;
	}
	out
}

/// The end of `[[…]]` or `[=[…]=]` at `at`; an open one runs to the end of the script.
fn long_bracket(t: &[char], at: usize) -> Option<usize> {
	let level = |from: usize| t[from..].iter().take_while(|c| **c == '=').count();
	if t.get(at) != Some(&'[') {
		return None;
	}
	let n = level(at + 1);
	if t.get(at + 1 + n) != Some(&'[') {
		return None;
	}
	let mut i = at + n + 2;
	while i < t.len() {
		if t[i] == ']' {
			let m = level(i + 1);
			if m == n && t.get(i + 1 + m) == Some(&']') {
				return Some(i + m + 2);
			}
			i += m;
		}
		i += 1;
	}
	Some(t.len())
}

/// The end of the string at `at`; a string without its closing quote ends with the line.
fn quoted(t: &[char], at: usize) -> usize {
	let mut i = at + 1;
	while i < t.len() {
		match t[i] {
			'\\' => i += 1,
			'\n' => return i,
			c if c == t[at] => return i + 1,
			_ => {}
		}
		i += 1;
	}
	t.len()
}

fn number(t: &[char], at: usize) -> usize {
	let mut i = at;
	while i < t.len() {
		let exponent = matches!(t[i], '+' | '-')
			&& matches!(t[i - 1], 'e' | 'E')
			&& t.get(at + 1).is_none_or(|c| !matches!(c, 'x' | 'X'));
		if !(t[i].is_ascii_alphanumeric() || t[i] == '.' || i > at && exponent) {
			break;
		}
		i += 1;
	}
	i
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn lua_colours() {
		use Token::{Comment, Keyword, Number, String as Text};
		let check = |source: &str, want: &[(&str, Token)]| {
			let t: Vec<char> = source.chars().collect();
			let got: Vec<(String, Token)> = tokens(source)
				.into_iter()
				.map(|(a, b, k)| (t[a..b].iter().collect(), k))
				.collect();
			let want: Vec<(String, Token)> = want.iter().map(|(s, k)| ((*s).to_owned(), *k)).collect();
			assert_eq!(got, want, "{source}");
		};
		check("local ends = nil", &[("local", Keyword), ("nil", Keyword)]);
		check(
			"x = 1 -- end\nend",
			&[("1", Number), ("-- end", Comment), ("end", Keyword)],
		);
		check("--[[ a\nb ]] c", &[("--[[ a\nb ]]", Comment)]);
		check(
			"--[==[ ]] ]=] ]==] 2",
			&[("--[==[ ]] ]=] ]==]", Comment), ("2", Number)],
		);
		check("a = [[x]] .. [=[ ]]", &[("[[x]]", Text), ("[=[ ]]", Text)]);
		check("t[t[1]]", &[("1", Number)]);
		check(r#"'it\'s' "a"#, &[(r"'it\'s'", Text), ("\"a", Text)]);
		check("'é' 'a\n5", &[("'é'", Text), ("'a", Text), ("5", Number)]);
		check(
			"0x1F-1 1e-5+.5 1 ..2",
			&[
				("0x1F", Number),
				("1", Number),
				("1e-5", Number),
				(".5", Number),
				("1", Number),
				(".2", Number),
			],
		);
		check("0xE-1 -", &[("0xE", Number), ("1", Number)]);
		check("'\\", &[("'\\", Text)]);
		check("", &[]);
	}
}
