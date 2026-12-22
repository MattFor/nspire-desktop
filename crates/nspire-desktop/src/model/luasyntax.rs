//! What the Script Editor colours in a Lua 5.1 script.

use nspire_lua::syntax::{self, Kind};

use super::doc::Token;

/// The spans to colour, as character offsets `(start, end, token)`, in order.
pub fn tokens(source: &str) -> Vec<(usize, usize, Token)> {
	let chars: Vec<char> = source.chars().collect();
	let colour = |(start, end, kind)| {
		let token = match kind {
			Kind::Comment => Token::Comment,
			Kind::String => Token::String,
			Kind::Number => Token::Number,
			Kind::Keyword => Token::Keyword,
			Kind::Name | Kind::Op => return None,
		};
		Some((start, end, token))
	};
	syntax::tokens(&chars).into_iter().filter_map(colour).collect()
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
		// Lua reads `..` first.
		check(
			"0x1F-1 1e-5+.5 1 ..2",
			&[
				("0x1F", Number),
				("1", Number),
				("1e-5", Number),
				(".5", Number),
				("1", Number),
				("2", Number),
			],
		);
		check("0xE-1 -", &[("0xE", Number), ("1", Number)]);
		check("'\\", &[("'\\", Text)]);
		check("", &[]);
	}
}
