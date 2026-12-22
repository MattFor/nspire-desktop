//! The words of a Lua 5.1 script.

const KEYWORDS: [&str; 21] = [
	"and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or",
	"repeat", "return", "then", "true", "until", "while",
];
const OPERATORS: [&str; 6] = ["...", "..", "==", "~=", "<=", ">="];

/// What a word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	/// `-- …` or `--[[ … ]]`.
	Comment,
	/// Quoted, or `[[ … ]]`.
	String,
	/// Decimal or `0x…`.
	Number,
	/// `if`, `end`, …
	Keyword,
	/// Any other name.
	Name,
	/// An operator, a bracket, or a character that Lua does not know.
	Op,
}

/// The words of `t` without the space between them, as character offsets `(start, end, kind)`, in order.
pub fn tokens(t: &[char]) -> Vec<(usize, usize, Kind)> {
	let until = |from: usize, stop: &dyn Fn(char) -> bool| {
		t[from..].iter().position(|&c| stop(c)).map_or(t.len(), |n| from + n)
	};
	let mut out = Vec::new();
	let mut i = 0;
	while i < t.len() {
		let c = t[i];
		if c.is_ascii_whitespace() || c == '\x0b' {
			i += 1;
			continue;
		}
		let (end, kind) = if c == '-' && t.get(i + 1) == Some(&'-') {
			let end = long_bracket(t, i + 2).unwrap_or_else(|| until(i, &|c| c == '\n'));
			(end, Kind::Comment)
		} else if c == '"' || c == '\'' {
			(quoted(t, i), Kind::String)
		} else if let Some(end) = long_bracket(t, i) {
			(end, Kind::String)
		} else if c.is_ascii_digit() || c == '.' && t.get(i + 1).is_some_and(char::is_ascii_digit) {
			(number(t, i), Kind::Number)
		} else if c.is_ascii_alphabetic() || c == '_' {
			let end = until(i, &|c| !(c.is_ascii_alphanumeric() || c == '_'));
			let word: String = t[i..end].iter().collect();
			let keyword = KEYWORDS.contains(&word.as_str());
			(end, if keyword { Kind::Keyword } else { Kind::Name })
		} else {
			let long = OPERATORS
				.iter()
				.find(|o| o.chars().eq(t[i..].iter().copied().take(o.len())));
			(i + long.map_or(1, |o| o.len()), Kind::Op)
		};
		out.push((i, end, kind));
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
