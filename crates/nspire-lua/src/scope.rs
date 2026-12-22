//! Where a Lua 5.1 script can stop for the debugger, and which local variables it has there.
//!
//! The safe interface to Lua cannot read local variables. So a script that is debugged runs with a call before each
//! statement and in each loop's condition: `if AT(7) then AT(function() return a, b end) end`. Nothing is made
//! unless the script stops there. All of it stands on the lines of the script, so line numbers stay.

use std::collections::{HashMap, HashSet};

use crate::syntax::{self, Kind};

/// Names in one reader: Lua allows 60 outer variables in a function.
const NAMES: usize = 50;
/// Characters the script may grow to; a longer one runs as it is.
const MAX_SOURCE: usize = 4 << 20;

/// A script with its calls.
pub struct Script {
	/// The script to run.
	pub source: String,
	/// The name of the function that the calls reach, and that the first line asks for.
	pub at: String,
	/// The line and the local variables of each place: those of its function, then the outer ones that the function
	/// uses.
	pub places: Vec<(usize, Vec<String>)>,
	/// The line where a breakpoint of a line stops: a long statement stops at its first line.
	pub stops: HashMap<usize, usize>,
}

/// The script with a call at each place where it can stop; `None` for what this parser does not follow. `source` is
/// a script that Lua compiles.
pub fn instrument(source: &str) -> Option<Script> {
	let chars: Vec<char> = source.chars().collect();
	let mut p = Parser::new(&chars)?;
	p.statements(None)?;
	if p.i < p.tokens.len() {
		return None;
	}
	let at = (0..100)
		.map(|n| format!("at_{n}"))
		.find(|n| !source.contains(n.as_str()))?;
	let mut places = Vec::new();
	let mut out = format!("local {at} = {at}() ");
	let mut from = 0;
	for (to, what) in &p.inserts {
		out.extend(&chars[from..*to]);
		from = *to;
		if let Insert::Close = what {
			out.push(')');
			continue;
		}
		// Each other one has the next place.
		let n = places.len();
		let place = p.places.get(n)?;
		let names = p.names(place);
		let readers: Vec<_> = (names.chunks(NAMES))
			.map(|c| format!("function() return {} end", c.join(",")))
			.collect();
		let read = format!("{at}({})", readers.join(","));
		out += &match what {
			Insert::Condition => format!(" (not {at}({n}) or {read}) and ("),
			_ => format!(" if {at}({n}) then {read} end "),
		};
		places.push((place.line, names));
		if out.len() > MAX_SOURCE {
			return None;
		}
	}
	out.extend(&chars[from..]);
	let mut stops = p.lines;
	stops.extend(places.iter().map(|(line, _)| (*line, *line)));
	Some(Script {
		source: out,
		at,
		places,
		stops,
	})
}

struct Token {
	start: usize,
	end: usize,
	line: usize,
	kind: Kind,
	text: String,
}

struct Var {
	name: String,
	function: usize,
	/// The variable in sight before this one.
	before: Option<usize>,
}

#[derive(Clone, Copy)]
struct Place {
	line: usize,
	function: usize,
	/// The newest variable in sight.
	top: Option<usize>,
}

enum Insert {
	Statement,
	Condition,
	Close,
}

/// How a block ends.
struct End {
	/// The line of its last statement, when that is a simple one.
	line: Option<usize>,
	/// With `return` or `break`: nothing may follow.
	last: bool,
}

struct Parser {
	tokens: Vec<Token>,
	i: usize,
	vars: Vec<Var>,
	top: Option<usize>,
	/// The outer variables that each function uses, and the function around it.
	functions: Vec<(HashSet<usize>, usize)>,
	function: usize,
	places: Vec<Place>,
	/// In the order of the text.
	inserts: Vec<(usize, Insert)>,
	/// The line of the statement whose tokens are read, and the statement of each line.
	statement: Option<usize>,
	lines: HashMap<usize, usize>,
}

impl Parser {
	fn new(chars: &[char]) -> Option<Parser> {
		// Lua counts a lone `\r` as a line too.
		if (0..chars.len()).any(|i| chars[i] == '\r' && chars.get(i + 1) != Some(&'\n')) {
			return None;
		}
		let (mut line, mut at) = (1, 0);
		let mut tokens = Vec::new();
		for (start, end, kind) in syntax::tokens(chars) {
			line += chars[at..start].iter().filter(|c| **c == '\n').count();
			at = start;
			if kind != Kind::Comment {
				let text = chars[start..end].iter().collect();
				tokens.push(Token {
					start,
					end,
					line,
					kind,
					text,
				});
			}
		}
		Some(Parser {
			tokens,
			i: 0,
			vars: Vec::new(),
			top: None,
			functions: vec![(HashSet::new(), 0)],
			function: 0,
			places: Vec::new(),
			inserts: Vec::new(),
			statement: None,
			lines: HashMap::new(),
		})
	}

	/// The local variables in sight at a place, by the names that reach them.
	fn names(&self, place: &Place) -> Vec<String> {
		let mut seen = HashSet::new();
		let (mut own, mut outer) = (Vec::new(), Vec::new());
		let mut next = place.top;
		while let Some(n) = next {
			let v = &self.vars[n];
			next = v.before;
			if !seen.insert(v.name.as_str()) {
				continue;
			}
			if v.function == place.function {
				own.push(v.name.clone());
			} else if self.functions[place.function].0.contains(&n) {
				outer.push(v.name.clone());
			}
		}
		own.into_iter().rev().chain(outer.into_iter().rev()).collect()
	}

	fn is(&self, text: &str) -> bool {
		let t = self.tokens.get(self.i);
		t.is_some_and(|t| t.text == text && matches!(t.kind, Kind::Op | Kind::Keyword))
	}

	fn is_kind(&self, kind: Kind) -> bool {
		self.tokens.get(self.i).is_some_and(|t| t.kind == kind)
	}

	fn line(&self) -> Option<usize> {
		self.tokens.get(self.i).map(|t| t.line)
	}

	fn step(&mut self) {
		if let (Some(s), Some(l)) = (self.statement, self.line()) {
			self.lines.entry(l).or_insert(s);
		}
		self.i += 1;
	}

	/// Goes past `text` if it is next.
	fn skip(&mut self, text: &str) -> bool {
		let is = self.is(text);
		if is {
			self.step();
		}
		is
	}

	fn expect(&mut self, text: &str) -> Option<()> {
		self.skip(text).then_some(())
	}

	fn name(&mut self) -> Option<String> {
		let t = self.tokens.get(self.i).filter(|t| t.kind == Kind::Name)?;
		let name = t.text.clone();
		self.step();
		Some(name)
	}

	fn declare(&mut self, name: String) {
		self.vars.push(Var {
			name,
			function: self.function,
			before: self.top,
		});
		self.top = Some(self.vars.len() - 1);
	}

	/// The script reads or sets `name`.
	fn uses(&mut self, name: &str) {
		let mut next = self.top;
		while let Some(n) = next {
			let v = &self.vars[n];
			if v.name == name {
				let mut f = self.function;
				while f != v.function {
					self.functions[f].0.insert(n);
					f = self.functions[f].1;
				}
				return;
			}
			next = v.before;
		}
	}

	/// A place at `line` with the variables now in sight.
	fn place(&mut self, line: usize) {
		self.places.push(Place {
			line,
			function: self.function,
			top: self.top,
		});
	}

	/// A call before the next token.
	fn stop(&mut self, line: usize) -> Option<()> {
		self.place(line);
		self.inserts.push((self.tokens.get(self.i)?.start, Insert::Statement));
		Some(())
	}

	/// A block whose variables end with it.
	fn block(&mut self, before: Option<usize>) -> Option<End> {
		let top = self.top;
		let end = self.statements(before)?;
		self.top = top;
		Some(end)
	}

	/// The statements up to the block's end. `before` is the line of the statement that leads here: what stands on
	/// the same line belongs to its stop.
	fn statements(&mut self, mut before: Option<usize>) -> Option<End> {
		let around = self.statement.take();
		let mut last = false;
		while !last && self.i < self.tokens.len() && !["end", "else", "elseif", "until"].iter().any(|t| self.is(t)) {
			let line = self.line()?;
			if self.skip(";") {
				continue;
			}
			if self.skip("do") {
				self.block(before)?;
				self.expect("end")?;
				before = None;
			} else if self.skip("repeat") {
				let top = self.top;
				self.statements(before)?;
				let line = self.line()?;
				self.expect("until")?;
				// The condition sees the variables of the block.
				self.condition(line)?;
				self.top = top;
				before = None;
			} else if self.skip("while") {
				self.condition(line)?;
				self.expect("do")?;
				self.block(Some(line))?;
				self.expect("end")?;
				before = None;
			} else {
				if before != Some(line) {
					self.stop(line)?;
				}
				self.statement = Some(line);
				last = self.is("return") || self.is("break");
				before = self.statement_at(line)?.then_some(line);
			}
			self.statement = None;
		}
		while self.skip(";") {}
		self.statement = around;
		Some(End { line: before, last })
	}

	/// The condition of a loop or of `elseif`, with its own stop: it runs each time.
	fn condition(&mut self, line: usize) -> Option<()> {
		self.place(line);
		self.inserts.push((self.tokens.get(self.i)?.start, Insert::Condition));
		self.statement = Some(line);
		self.expression()?;
		self.statement = None;
		self.inserts.push((self.tokens[self.i - 1].end, Insert::Close));
		Some(())
	}

	/// Any other statement; whether it holds no block.
	fn statement_at(&mut self, line: usize) -> Option<bool> {
		if self.skip("if") {
			self.expression()?;
			self.expect("then")?;
			self.block(Some(line))?;
			while self.is("elseif") {
				let line = self.line()?;
				self.step();
				self.condition(line)?;
				self.expect("then")?;
				self.block(Some(line))?;
			}
			if self.skip("else") {
				self.block(Some(line))?;
			}
			self.expect("end")?;
			return Some(false);
		}
		if self.skip("for") {
			let mut names = vec![self.name()?];
			while self.skip(",") {
				names.push(self.name()?);
			}
			if !self.skip("=") {
				self.expect("in")?;
			}
			self.expressions()?;
			self.expect("do")?;
			let top = self.top;
			names.into_iter().for_each(|n| self.declare(n));
			// Lua is back on the line of `for` after each turn.
			if !self.block(Some(line))?.last {
				self.stop(line)?;
			}
			self.top = top;
			self.expect("end")?;
			return Some(false);
		}
		if self.skip("function") {
			let name = self.name()?;
			self.uses(&name);
			let mut method = false;
			while !self.is("(") {
				method = self.skip(":");
				if !method {
					self.expect(".")?;
				}
				self.name()?;
			}
			self.function(method)?;
		} else if self.skip("local") {
			if self.skip("function") {
				let name = self.name()?;
				self.declare(name);
				self.function(false)?;
			} else {
				let mut names = vec![self.name()?];
				while self.skip(",") {
					names.push(self.name()?);
				}
				if self.skip("=") {
					self.expressions()?;
				}
				names.into_iter().for_each(|n| self.declare(n));
			}
		} else if self.skip("return") {
			if self.i < self.tokens.len() && ![";", "end", "else", "elseif", "until"].iter().any(|t| self.is(t)) {
				self.expressions()?;
			}
		} else if !self.skip("break") {
			self.operand()?;
			while self.skip(",") {
				self.operand()?;
			}
			if self.skip("=") {
				self.expressions()?;
			}
		}
		Some(true)
	}

	/// A function from its parameters to its `end`.
	fn function(&mut self, method: bool) -> Option<()> {
		let (top, around, statement) = (self.top, self.function, self.statement.take());
		self.functions.push((HashSet::new(), around));
		self.function = self.functions.len() - 1;
		if method {
			self.declare("self".into());
		}
		self.expect("(")?;
		while !self.skip(")") {
			if self.skip("...") {
				self.declare("arg".into());
			} else {
				let name = self.name()?;
				self.declare(name);
			}
			self.skip(",");
		}
		let end = self.statements(None)?;
		let line = self.line()?;
		if !end.last && end.line != Some(line) {
			self.stop(line)?;
		}
		self.expect("end")?;
		(self.top, self.function, self.statement) = (top, around, statement);
		Some(())
	}

	fn expressions(&mut self) -> Option<()> {
		self.expression()?;
		while self.skip(",") {
			self.expression()?;
		}
		Some(())
	}

	fn expression(&mut self) -> Option<()> {
		loop {
			while ["not", "-", "#"].iter().any(|t| self.is(t)) {
				self.step();
			}
			self.operand()?;
			const BINARY: [&str; 15] = [
				"+", "-", "*", "/", "%", "^", "..", "<", ">", "<=", ">=", "==", "~=", "and", "or",
			];
			if !BINARY.iter().any(|t| self.is(t)) {
				return Some(());
			}
			self.step();
		}
	}

	/// A value, or what a statement sets or calls.
	fn operand(&mut self) -> Option<()> {
		if self.skip("function") {
			return self.function(false);
		}
		if self.is("{") {
			return self.table();
		}
		if self.is_kind(Kind::Name) {
			let name = self.name()?;
			self.uses(&name);
		} else if self.skip("(") {
			self.expression()?;
			self.expect(")")?;
		} else if self.is_kind(Kind::Number)
			|| self.is_kind(Kind::String)
			|| ["nil", "true", "false", "..."].iter().any(|t| self.is(t))
		{
			self.step();
			return Some(());
		} else {
			return None;
		}
		loop {
			if self.skip(".") {
				self.name()?;
			} else if self.skip("[") {
				self.expression()?;
				self.expect("]")?;
			} else if self.skip(":") {
				self.name()?;
			} else if self.skip("(") {
				if !self.skip(")") {
					self.expressions()?;
					self.expect(")")?;
				}
			} else if self.is("{") {
				self.table()?;
			} else if self.is_kind(Kind::String) {
				self.step();
			} else {
				return Some(());
			}
		}
	}

	fn table(&mut self) -> Option<()> {
		self.expect("{")?;
		while !self.skip("}") {
			let named = self.is_kind(Kind::Name) && self.tokens.get(self.i + 1).is_some_and(|t| t.text == "=");
			if named {
				self.step();
				self.step();
			} else if self.skip("[") {
				self.expression()?;
				self.expect("]")?;
				self.expect("=")?;
			}
			self.expression()?;
			if !self.skip(",") {
				self.skip(";");
			}
		}
		Some(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The places of a script: `LINE: NAME…`.
	fn places(source: &str) -> Vec<String> {
		let s = instrument(source).unwrap_or_else(|| panic!("not followed: {source}"));
		assert_eq!(s.source.matches('\n').count(), source.matches('\n').count(), "{source}");
		let text = |(line, names): &(usize, Vec<String>)| format!("{line}: {}", names.join(" "));
		s.places.iter().map(text).collect()
	}

	#[test]
	fn places_name_the_variables_in_sight() {
		assert_eq!(
			places("local a = 1\nlocal function f(b, ...)\n  local c = a + b\n  return c\nend\nprint(f(2))"),
			["1: ", "2: a", "3: b arg a", "4: b arg c a", "6: a f"]
		);
		// A new variable of the same name hides the old one; a block takes its variables with it.
		assert_eq!(
			places("local x = 1\ndo\n  local x, y = x\n  print(x)\nend\nx = 2"),
			["1: ", "3: x", "4: x y", "6: x"]
		);
		// An outer variable that only an inner function uses is there too.
		assert_eq!(
			places("local n, m = 0\nfunction t.a.b:c()\n  g(function() n = n + 1 end)\nend"),
			["1: ", "2: n m", "3: self n", "3: n", "4: self n"]
		);
	}

	#[test]
	fn loops_stop_on_each_turn() {
		assert_eq!(
			places("for i, v in ipairs(t) do\n  local d = v\nend"),
			["1: ", "2: i v", "1: i v"]
		);
		assert_eq!(places("while a do\n  f()\nend"), ["1: ", "2: "]);
		assert_eq!(places("repeat\n  local d = f()\nuntil d"), ["2: ", "3: d"]);
		assert_eq!(places("for i = 1, 3 do\n  break\nend"), ["1: ", "2: i"]);
		assert_eq!(
			places("if a then\n  f()\nelseif b then\n  g()\nelse h() end"),
			["1: ", "2: ", "3: ", "4: ", "5: "]
		);
	}

	#[test]
	fn a_line_is_one_stop() {
		assert_eq!(places("a = 1 b = 2; c = 3\nif a then f() end"), ["1: ", "2: "]);
		let s = instrument("f(1,\n  2, -- two\n\n  function()\n    g()\n  end)").unwrap();
		let stop = |line| s.stops.get(&line).copied();
		assert_eq!(
			(stop(1), stop(2), stop(3), stop(4), stop(5)),
			(Some(1), Some(1), None, Some(1), Some(5))
		);
	}

	#[test]
	fn calls_stand_before_statements_and_around_conditions() {
		let s = instrument("local a = b\nwhile a do f\"x\" end return").unwrap();
		assert_eq!(
			s.source,
			"local at_0 = at_0()  if at_0(0) then at_0() end local a = b\nwhile  (not at_0(1) or \
			 at_0(function() return a end)) and (a) do f\"x\" end  if at_0(2) then at_0(function() return a end) end return"
		);
		assert_eq!(instrument("at_0 = 1").unwrap().at, "at_1");
		let many: Vec<_> = (0..120).map(|n| format!("v{n}")).collect();
		let s = instrument(&format!("local {} f()", many.join(","))).unwrap();
		assert_eq!(s.places.len(), 1);
		let s = instrument(&format!("local {}\nf()", many.join(","))).unwrap();
		assert_eq!(s.source.matches("function() return").count(), 3);
		// A script that would grow too much runs as it is.
		assert!(instrument(&format!("local {}{}", many.join(","), " f()\n".repeat(20_000))).is_none());
	}

	#[test]
	fn what_it_does_not_follow_runs_as_it_is() {
		for s in [
			"x = ",
			"end",
			"f(",
			"a = 1\rb = 2",
			"for i do end",
			"t = {",
			"x",
			"if a then",
		] {
			let _ = instrument(s);
		}
		assert!(instrument("end").is_none() && instrument("f(").is_none() && instrument("a = 1\rb = 2").is_none());
		assert!(instrument("a = 1\r\nb = 2\r\n").is_some());
	}
}
