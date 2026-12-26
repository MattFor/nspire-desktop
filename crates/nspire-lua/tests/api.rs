//! TI's API in the real `nspire-lua-host`, each library with a script of our own.

use std::path::Path;
use std::time::Duration;

use nspire_lua::{DrawOp, Event, Request, Session, Start, Step};

/// A script, what it printed (one line a `print`) and what else it did.
struct Script {
	session: Session,
	printed: Vec<String>,
	calls: Vec<Vec<String>>,
	errors: Vec<String>,
	/// The document's variables, for `var`.
	variables: Vec<(String, String)>,
	/// What the editor says at the next stops: `run`, `into` or `over`, and the breakpoints.
	answers: Vec<&'static str>,
}

impl Script {
	fn new(source: &str) -> Script {
		Script::with(Start {
			source,
			..Start::default()
		})
	}

	fn with(start: Start) -> Script {
		Script::debug(start, None, &[])
	}

	/// A script that starts with these breakpoints enabled.
	fn debug(start: Start, lines: Option<&[&str]>, answers: &[&'static str]) -> Script {
		let mut s = Script {
			session: Session::start(Path::new(env!("CARGO_BIN_EXE_nspire-lua-host"))).expect("host starts"),
			printed: Vec::new(),
			calls: Vec::new(),
			errors: Vec::new(),
			variables: vec![("a".into(), "{1,2,3}".into()), ("f".into(), "x+1".into())],
			answers: answers.iter().rev().copied().collect(),
		};
		if let Some(lines) = lines {
			s.on("debug", lines);
		}
		s.send(Request::Start(Start {
			width: 318,
			height: 212,
			..start
		}));
		s
	}

	fn send(&mut self, req: Request) -> Vec<DrawOp> {
		let (printed, calls, errors) = (&mut self.printed, &mut self.calls, &mut self.errors);
		let (variables, answers) = (&mut self.variables, &mut self.answers);
		self.session
			.request_with(req, Duration::from_secs(8), &mut |step| {
				let q = match step {
					Step::Event(Event::Print(m)) => {
						printed.push(m);
						return None;
					}
					Step::Event(Event::Error(m)) => {
						errors.push(m);
						return None;
					}
					Step::Event(e) => {
						calls.push(match e {
							Event::Call(c) => c,
							e => vec![format!("{e:?}")],
						});
						return None;
					}
					Step::Ask(q) => q,
				};
				let q: Vec<&str> = q.iter().map(String::as_str).collect();
				let find = |n: &str| variables.iter().position(|(v, _)| v == n);
				Some(match q[..] {
					["measure", _, _, size, text] => vec![
						(text.chars().count() * size.parse::<usize>().expect("a size")).to_string(),
						size.to_owned(),
					],
					["recall" | "recallstr", n] => find(n).map(|i| variables[i].1.clone()).into_iter().collect(),
					["pause", ..] => {
						calls.push(q.iter().map(|s| (*s).to_owned()).collect());
						let answer = answers.pop().unwrap_or("run");
						answer.split(' ').map(String::from).collect()
					}
					["store", n, v] => {
						match find(n) {
							Some(i) => variables[i].1 = v.to_owned(),
							None => variables.push((n.to_owned(), v.to_owned())),
						}
						vec!["ok".into()]
					}
					["list"] => variables.iter().map(|v| v.0.clone()).collect(),
					["settings"] => vec!["7".into(), "1".into()],
					["eval" | "evalstr", "1/0", ..] => vec!["error".into(), "230".into()],
					["eval" | "evalstr", text, ..] => vec!["value".into(), text.to_owned()],
					["clip"] => vec!["copied".into()],
					_ => panic!("{q:?}"),
				})
			})
			.expect("an answer")
	}

	fn on(&mut self, name: &str, args: &[&str]) {
		let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
		self.send(Request::Handler { name, args: &args });
	}

	fn paint(&mut self) -> Vec<DrawOp> {
		self.send(Request::Paint {
			width: 318,
			height: 212,
		})
	}

	/// What was printed since the last call; no error may have come.
	fn out(&mut self) -> String {
		assert!(self.errors.is_empty(), "{:?}", self.errors);
		std::mem::take(&mut self.printed).join("\n")
	}

	fn call(&self, name: &str) -> Vec<String> {
		let found = self.calls.iter().rev().find(|c| c[0] == name);
		found.unwrap_or_else(|| panic!("no {name}: {:?}", self.calls))[1..].to_vec()
	}
}

/// What `source` prints.
fn run(source: &str) -> String {
	Script::new(source).out()
}

#[test]
fn drawing_reaches_the_app() {
	let mut s = Script::new(
		"function on.paint(gc, x, y, w, h)\n\
		 gc:setColorRGB(0x102030) gc:setPen('thick', 'dashed') gc:drawLine(1, 2.9, 3, 4)\n\
		 print(gc:setFont('serif', 'bi', 20)) print(gc:setFont('sansserif', 'r', 9))\n\
		 print(gc:drawString('abc', 10, 20), gc:getStringWidth('ab'), gc:getStringHeight('ab'))\n\
		 gc:clipRect('set', 1, 2, 3, 4) gc:drawPolyLine({0, 0, 5, 5}) gc:fillArc(0, 0, 9, 9, 0, 90)\n\
		 print(x, y, w, h) end",
	);
	let ops = s.paint();
	assert_eq!(s.out(), "sansserif\tr\t12\nserif\tbi\t20\n37\t18\t9\n0\t0\t318\t212");
	assert_eq!(ops[0], DrawOp::Color(16, 32, 48));
	assert_eq!(
		ops[1],
		DrawOp::Pen {
			width: 5.0,
			style: "dashed".into()
		}
	);
	assert_eq!(ops[2], DrawOp::Line(1.0, 2.0, 3.0, 4.0));
	assert!(
		matches!(&ops[5], DrawOp::Text { align, .. } if align == "top"),
		"{ops:?}"
	);
	assert!(matches!(&ops[6], DrawOp::Clip { what, rect: [1.0, 2.0, 3.0, 4.0] } if what == "set"));
	assert_eq!(ops.len(), 9);
	// The next paint starts from the defaults again.
	s.paint();
	assert!(s.out().starts_with("sansserif\tr\t12\n"));
}

/// More numbers than Lua passes to a function.
#[test]
fn a_shape_of_many_points_is_drawn() {
	let mut s = Script::new(
		"local p = {} for i = 1, 200000 do p[i] = i % 300 end\n\
		 function on.paint(gc) gc:fillPolygon(p) gc:drawPolyLine(p) print('drawn') end",
	);
	let ops = s.paint();
	assert_eq!((s.out().as_str(), s.errors.len()), ("drawn", 0), "{:?}", s.errors);
	for (op, filled) in ops.iter().zip([true, false]) {
		let DrawOp::Poly { points, fill } = op else {
			panic!("{op:?}")
		};
		assert_eq!((points.len(), points[1], *fill), (4096, (3.0, 4.0), filled));
	}
	assert_eq!(ops.len(), 2);
}

#[test]
fn a_wrong_argument_names_the_line() {
	for (code, error) in [
		(
			"gc:setFont('sansserif', 'r', 5)",
			"bad argument #3 to 'setFont' (value must be 6 to 255)",
		),
		(
			"gc:setFont('arial', 'r', 9)",
			"bad argument #1 to 'setFont' (invalid option 'arial')",
		),
		(
			"gc:setColorRGB(1, 2, 'x')",
			"bad argument #3 to 'setColorRGB' (number expected, got string)",
		),
		(
			"gc:drawPolyLine({1})",
			"bad argument #1 to 'drawPolyLine' (point table must have an even number of elements)",
		),
		(
			"gc:drawRect(1, 2, 3)",
			"bad argument #4 to 'drawRect' (number expected, got no value)",
		),
		(
			"gc:drawString(nil, 1, 1)",
			"bad argument #1 to 'drawString' (string expected, got no value)",
		),
		("cursor.set('x')", "bad argument #1 to 'set' (invalid option 'x')"),
		("timer.start(0)", "bad argument #1 to 'start' (expected >= 0.01)"),
		("var.store('a')", "bad argument #2 to 'store' (value expected)"),
		(
			"var.recallAt('a', 0)",
			"bad argument #2 to 'recallAt' (expected column number > 0)",
		),
		("math.setEvalSettings({{'Angle Mode', 'x'}})", "value 'x' is not valid"),
		(
			"toolpalette.register({{'a', {'b'}}})",
			"expected function in menu item 1 of tool box 1",
		),
		(
			"toolpalette.enable('a', 'b', true)",
			"must register a palette before menu items can be enabled",
		),
		("require('socket')", "module 'socket' not found:"),
		("image.new('short')", "invalid image"),
		("D2Editor.newRichText():resize(0, 1)", "value must be > 0"),
		(
			"string.split()",
			"bad argument #1 to 'split' (string expected, got no value)",
		),
	] {
		let mut s = Script::new(&format!("\nfunction on.paint(gc)\n  {code}\nend"));
		s.paint();
		assert_eq!(s.errors, [format!("script:3: {error}")], "{code}");
	}
}

#[test]
fn platform_and_modules() {
	assert_eq!(
		run(
			"print(platform.hw(), platform.isColorDisplay(), platform.apilevel, platform.isDeviceModeRendering())\n\
			 print(platform.window:width(), platform.window:height())\n\
			 print(platform.withGC(function(a, gc) return a, gc:getStringWidth('abcd') end, 5))\n\
			 local c = require 'color' print(c.red, color == c, locale.name(), touch.enabled())\n\
			 print(require 'physics', type(physics))"
		),
		"7\ttrue\t2.7\tfalse\n318\t212\n5\t48\n16711680\ttrue\ten\tfalse\ntrue\ttable"
	);
	let both =
		"function on.create() print('created', platform.apilevel) end function on.construction() print('built') end";
	let mut s = Script::new(&format!("platform.apilevel = '1.0'\n{both}"));
	assert_eq!(s.out(), "created\t1.0");
	assert_eq!(Script::new(both).out(), "built");
	s = Script::new("require 'strict'\nfunction on.timer() print(undeclared) end");
	s.on("timer", &[]);
	assert_eq!(s.errors, ["script:2: variable 'undeclared' is not declared"]);
	// A method of the script's own on every gc.
	s = Script::new(
		"local mt = platform.withGC(getmetatable)\nmt.box = function(gc, w) gc:fillRect(0, 0, w, w) end\n\
		 function on.paint(gc) gc:box(4) end",
	);
	assert!(matches!(s.paint()[..], [DrawOp::Rect { w: 4.0, fill: true, .. }]));
}

#[test]
fn classes_and_strings() {
	assert_eq!(
		run(
			"Shape = class()\nfunction Shape:init(w) self.w = w end\nfunction Shape:area() return self.w ^ 2 end\n\
			 Square = class(Shape)\nprint(Square(3):area())\n\
			 print(#('a b  c'):split(), ('a,b'):split(',')[2], string.uchar(960, 0x4E00), ('aπb'):usub(2, 2))"
		),
		"9\n3\tb\tπ一\tπ"
	);
}

#[test]
fn variables_of_the_document() {
	let mut s = Script::new(
		"print(var.recall('a')[3], var.recallAt('a', 2), var.recallStr('a'))\n\
		 print(var.recall('nothing'))\nprint(var.recall('f'))\n\
		 print(var.store('m', {{1, 2}, {3, 4}}), var.recallAt('m', 1, 2))\n\
		 print(var.store('t', {x = 1}), var.store('g', print))\n\
		 print(var.storeAt('a', 9, 4), #var.recall('a'), var.storeAt('a', 9, 9))\n\
		 print(var.makeNumericList('e'), #var.recall('e'), #var.list())\n\
		 print(var.storeAt('new', 9, 1), var.recallAt('new', 1), var.store('m', nil))\n\
		 print(var.monitor('b'), var.monitor('1x'), var.unmonitor('c'), var.unmonitor('b'), var.monitor('a'))\n\
		 function on.varChange(names) print(#names, names[1]) return -1 end",
	);
	assert_eq!(
		s.out(),
		"3\t2\t{1,2,3}\nnil\tcannot recall variable nothing\nnil\tincompatible data type\nnil\t3\n\
		 cannot store\tunimplemented type\nnil\t4\tcannot store\nnil\t0\t4\nnil\t9\tunimplemented type\n0\t-6\t-5\t0\t0"
	);
	assert_eq!(s.variables[2].1, "[[1,2][3,4]]");
	assert_eq!(s.call("monitor"), ["a", "1"]);
	s.on("varChange", &["a"]);
	assert_eq!(s.out(), "1\ta");
	assert_eq!(s.call("veto"), ["-1", "a"]);
}

#[test]
fn math_goes_to_the_cas() {
	assert_eq!(
		run(
			"print(math.eval('{1,2}')[2], math.evalStr('x+1'), math.eval('x+1'))\nprint(math.eval('1/0'))\n\
			 print(math.getEvalSettings()[1][2], #math.getEvalSettings())\n\
			 math.setEvalSettings({{'Angle Mode', 'Degree'}, {5, 'Exact'}})\n\
			 print(math.getEvalSettings()[2][2], math.getEvalSettings()[5][2])"
		),
		"2\tx+1\tnil\tincompatible data type\nnil\t230\nFloat6\t8\nDegree\tExact"
	);
}

#[test]
fn events_reach_their_handlers() {
	let mut s = Script::new(
		"for _, n in ipairs({'construction', 'resize', 'activate', 'enterKey', 'arrowUp', 'mouseDown', 'help'}) do\n\
		 on[n] = function(...) print(n, ...) end end\nfunction on.arrowKey(k) print('arrow', k) end",
	);
	assert_eq!(s.out(), "construction\nresize\t318\t212\nactivate");
	for (name, args) in [
		("arrowKey", &["up"][..]),
		("arrowKey", &["left"]),
		("returnKey", &[]),
		("mouseDown", &["3", "4"]),
		("help", &[]),
		("copy", &[]),
	] {
		s.on(name, args);
	}
	assert_eq!(s.out(), "arrowUp\narrow\tleft\nenterKey\nmouseDown\t3\t4\nhelp");
	assert!(run("function on.mouseDown(x) end print(on.mouseUp)").starts_with("nil"));
}

#[test]
fn an_error_handler_keeps_the_script_running() {
	let mut s = Script::new(
		"platform.registerErrorHandler(function(line, message, stack) print(line, message, #stack > 0) return true end)\n\
		 function on.timer()\n error('broken') end\nfunction on.tabKey() cursor.set(1, 2) end",
	);
	s.on("timer", &[]);
	s.on("tabKey", &[]);
	assert_eq!(
		s.out(),
		"3\tbroken\ttrue\n4\tbad argument #1 to 'set' (invalid option '1')\ttrue"
	);
	// pcall gives a string, whatever failed.
	assert_eq!(
		run("print(pcall(cursor.set, 'x'))\nlocal ok, e = pcall(var.store, 'a') print(type(e))"),
		"false\tscript:1: bad argument #1 to 'set' (invalid option 'x')\nstring"
	);
}

#[test]
fn tool_palette() {
	let mut s = Script::new(
		"toolpalette.register({{'Game', {'New', function(...) print(...) end}, '-', {'Stop', print}}, {'Help', {'?', print}}})\n\
		 print(toolpalette.enable('Game', 'Stop', false))\ntoolpalette.enableCopy(true)\n\
		 function on.copy() clipboard.addText('text') print(clipboard.getText()) end",
	);
	assert_eq!(s.call("menu"), ["bGame", "iNew", "-", "iStop", "bHelp", "i?"]);
	assert_eq!(s.call("menuitem"), ["2", "0"]);
	assert_eq!(s.call("edit"), ["copy", "1"]);
	s.on("menu", &["1"]);
	s.on("menu", &["9"]);
	s.on("copy", &[]);
	assert_eq!(s.out(), "true\nGame\tNew\ncopied");
	assert_eq!(s.call("clip"), ["text"]);
}

#[test]
fn images() {
	let source = "local data = '\\2\\0\\0\\0\\1\\0\\0\\0\\0\\0\\16\\0\\4\\0\\0\\0\\16\\0\\1\\0' .. '\\0\\252\\31\\128'\n\
		 local i = image.new(data)\nlocal big = i:copy(20, 10)\nlocal r = big:rotate(90)\n\
		 print(i:width(), i:height(), big:width(), r:width(), r:height())\n\
		 print(image.new(_R.IMG.cat):width())\n\
		 function on.paint(gc) gc:drawImage(big, 5, 5) gc:drawImage(r, 0, 0) gc:drawImage(image.new(_R.IMG.cat), 0, 0) end\n\
		 function on.timer() i, big, r = nil for _ = 1, 4 do collectgarbage() end end";
	let mut s = Script::with(Start {
		source,
		images: &[("cat".into(), 7, 8)],
		..Start::default()
	});
	assert_eq!(s.out(), "2\t1\t20\t10\t20\n7");
	let sent = s.call("image");
	assert_eq!(sent[..4], ["1", "2", "1", "4"]);
	assert_eq!(sent[4].chars().nth(21), Some('\u{fc}'));
	let ops = s.paint();
	assert_eq!(
		ops[0],
		DrawOp::Image {
			id: 1,
			at: (15.0, 10.0),
			matrix: [10.0, 0.0, 0.0, 10.0]
		}
	);
	// Turned counterclockwise: what was at the right is at the top.
	let DrawOp::Image { matrix, .. } = ops[1] else {
		panic!("{ops:?}")
	};
	assert!(
		matrix
			.iter()
			.zip([0.0, 10.0, -10.0, 0.0])
			.all(|(a, b)| (a - b).abs() < 1e-9),
		"{matrix:?}"
	);
	assert!(matches!(ops[2], DrawOp::Image { id: -1, .. }));
	s.on("timer", &[]);
	assert_eq!(s.call("drop"), ["1"]);
}

#[test]
fn text_editors() {
	let mut s = Script::new(
		"e = D2Editor.newRichText()\ne:move(5, 6):resize(100, 20):setText('ab')\n\
		 e:setTextChangeListener(function(e) print('text', e:getText()) end)\n\
		 e:registerFilter({ charIn = function(c) return c == 'x' end, enterKey = function() print('enter') return true end })\n\
		 function on.timer() e:createMathBox() e:setFocus() print(e:hasFocus(), e:getExpressionSelection()) end",
	);
	assert!(
		s.calls
			.iter()
			.any(|c| c[..] == ["ed", "1", "text", "1", "ab", "3", "3"]),
		"{:?}",
		s.calls
	);
	s.on("edtext", &["1", "1", "aéc", "4", "4"]);
	// Typed before the script's last text: too late.
	s.on("edtext", &["1", "0", "old", "4", "4"]);
	s.on("edkey", &["1", "charIn", "x"]);
	s.on("edkey", &["1", "enterKey"]);
	assert_eq!(s.out(), "text\taéc\nenter");
	assert!(!s.calls.iter().any(|c| c.contains(&"pass".to_owned())));
	s.on("edkey", &["1", "charIn", "y"]);
	assert_eq!(s.call("ed"), ["1", "pass", "charIn", "y"]);
	// The script's own text is no news for its listener.
	s.on("timer", &[]);
	assert_eq!(s.out(), "true\taéc\\0el {}\t10\t10");
}

#[test]
fn the_standard_libraries_can_be_required() {
	let out = run(
		"for _, n in ipairs { 'string', 'table', 'math', 'coroutine' } do print(require(n) == _G[n]) end\n\
		 print(require '_G' == _G, pcall(require, 'os'))",
	);
	assert_eq!(
		out,
		"true\ntrue\ntrue\ntrue\ntrue\tfalse\tscript:2: module 'os' not found:"
	);
}

#[test]
fn a_script_without_a_device_hears_so() {
	let out = run("require 'ble' require 'bleCentral' local asi = require 'asi'\n\
		 ble.addStateListener(function(s) print(s == ble.UNSUPPORTED, s == ble.ON) end)\n\
		 asi.addStateListener(function(s) print(s == asi.UNSUPPORTED) end)\n\
		 bleCentral.startScanning(function() end) print(bleCentral.isScanning(), asi.isScanning())\n\
		 platform.window:setScrollHeight(100) print(platform.window:getScrollHeight())");
	assert_eq!(out, "true\tfalse\ntrue\nfalse\tfalse\n100");
}

#[test]
fn text_editor_positions_as_ti_counts_them() {
	let mut s = Script::new(
		"local e = D2Editor.newRichText()\n\
		 local function p(...) print(select(2, e:setText('string', ...):getExpressionSelection())) end\n\
		 p() p(-1) p(1) p(3, 5) p(5, 3) p(3, -1) p(99, 0)\n\
		 print(pcall(e.setText, e, 'x', -2))",
	);
	assert_eq!(
		s.out(),
		"7\t7\n7\t7\n1\t1\n3\t5\n5\t3\n3\t3\n7\t1\n\
		 false\tscript:4: bad argument #2 to 'setText' (value must be >= -1)"
	);
}

#[test]
fn an_empty_text_editor_gives_nil() {
	let mut s = Script::new(
		"local e = D2Editor.newRichText()\n\
		 local function p() print(e:getText(), e:getExpression(), e:getExpressionSelection()) end\n\
		 p() e:setText('') p() e:setExpression('', 0) p() e:setText('hi') p()",
	);
	assert_eq!(s.out(), "nil\tnil\tnil\nnil\tnil\tnil\nnil\tnil\tnil\nhi\thi\thi\t3\t3");
}

#[test]
fn a_saved_state_comes_back() {
	let source = "function on.save() local t = {5, name = 'a\"b\\n', deep = {ok = true}} t.same = t.deep return t end\n\
		 function on.restore(t) print(t[1], t.name, t.deep.ok, t.same == t.deep) end";
	let mut s = Script::new(source);
	s.on("save", &[]);
	assert_eq!(s.out(), "");
	let state = s.call("state").remove(0);
	assert!(
		state.starts_with("local s\ns={}\n") && state.ends_with("return s"),
		"{state}"
	);
	let mut s = Script::with(Start {
		source,
		state: &state,
		..Start::default()
	});
	assert_eq!(s.out(), "5\ta\"b\n\ttrue\ttrue");
	// A state that is no table of ours reaches nothing of the API.
	let mut s = Script::with(Start {
		source: "function on.restore(t) print(t) end",
		state: "return print",
		..Start::default()
	});
	assert_eq!(s.out(), "nil");
}

#[test]
fn limits_on_what_a_script_sends() {
	for (code, error) in [
		(
			"while true do platform.window:invalidate() end",
			"too many calls at once",
		),
		(
			"while true do clipboard.addText(string.rep('x', 300000)) end",
			"too many calls at once",
		),
		("while true do D2Editor.newRichText() end", "too many text editors"),
		(
			"local d = '\\0\\4\\0\\0\\0\\4\\0\\0\\0\\0\\16\\0\\0\\8\\0\\0\\16\\0\\1\\0' .. string.rep('a', 2 ^ 21)\n\
			 while true do image.new(d) end",
			"too many images at once",
		),
	] {
		let s = Script::new(code);
		assert!(
			s.errors.len() == 1 && s.errors[0].ends_with(error),
			"{code}: {:?}",
			s.errors
		);
		assert!(s.errors[0].starts_with("script:"), "{:?}", s.errors);
	}
	let mut s = Script::new("while true do print(string.rep('p', 10000)) end");
	assert!(s.errors[0].ends_with("the script ran too long"));
	assert!(s.printed.len() < 30);
	// A huge or endless table is no value and no state.
	s = Script::new(
		"local t = {} for i = 1, 200000 do t[i] = i end print(var.store('t', t))\nt = {} t[1] = t print(var.store('t', t))",
	);
	assert_eq!(s.out(), "cannot store\ncannot store");
}

#[test]
fn breakpoints_and_steps() {
	let mut s = Script::new(
		"total = 0
local function add(n)
  total = total + n
  return total
end
function on.charIn(c)
  name = c
  add(2)
  add(3)
  print(total)
end",
	);
	s.on("debug", &["8"]);
	s.answers = vec!["run 10", "into", "over"];
	s.on("charIn", &["x"]);
	let stops = std::mem::take(&mut s.calls);
	let lines: Vec<&str> = stops.iter().map(|c| c[1].as_str()).collect();
	// Over the first call, into the second, on to a new breakpoint.
	assert_eq!(lines, ["8", "9", "3", "10"]);
	assert_eq!(stops[2][2], "add, line 3\non.charIn, line 9");
	// It started without breakpoints: nothing is known about its local variables.
	assert_eq!(stops[2][3..], ["", "name", "string", "\"x\"", "total", "number", "2"]);
	assert_eq!(s.printed, ["5"]);
	// The last answer had no breakpoints: off.
	s.on("charIn", &["x"]);
	assert!(s.calls.is_empty());
	assert_eq!(s.printed.len(), 2);
}

/// The stops of a script: `LINE in CALLER: NAME=VALUE …` with the local variables.
fn stops(s: &mut Script) -> Vec<String> {
	let text = |c: Vec<String>| {
		let n: usize = c[3].parse().expect("the number of local variables");
		let value = |v: &[String]| format!(" {}={}", v[0], if v[2].is_empty() { &v[1] } else { &v[2] });
		let locals: String = c[4..4 + 3 * n].chunks(3).map(value).collect();
		format!("{} in {}:{locals}", c[1], c[2].split(',').next().unwrap_or(""))
	};
	std::mem::take(&mut s.calls).into_iter().map(text).collect()
}

#[test]
fn a_stop_shows_the_local_variables() {
	let source = "local base, unused = 10
local function add(n, ...)
  local sum = base + n
  for i = 1, 2 do
    sum = sum + i
  end
  return sum
end
function on.charIn(c)
  local t = {
    1,
    2}
  while c do
    c = add(#t)
  -- a comment
    c = nil
  end
end
function on.enterKey(...) print(select('#', ...))
  error('here')
end";
	let start = Start {
		source,
		..Start::default()
	};
	let mut s = Script::debug(start, Some(&["2"]), &["run 5"]);
	assert_eq!(stops(&mut s), ["2 in main chunk: base=10 unused=nil"]);
	s.answers = vec!["run 7", "run 5"];
	s.on("charIn", &["x"]);
	assert_eq!(
		stops(&mut s),
		[
			"5 in add: n=2 arg=table sum=12 i=1 base=10",
			"5 in add: n=2 arg=table sum=13 i=2 base=10",
			"7 in add: n=2 arg=table sum=15 base=10"
		]
	);
	// A breakpoint inside a long statement stops before it, one on a comment never. Over a call, and the turns of a
	// loop.
	s.on("debug", &["12", "15"]);
	s.answers = vec!["run", "over", "over", "over", "over"];
	s.on("charIn", &["x"]);
	assert_eq!(
		stops(&mut s),
		[
			"10 in on.charIn: c=\"x\" add=function",
			"13 in on.charIn: c=\"x\" t=table add=function",
			"14 in on.charIn: c=\"x\" t=table add=function",
			"16 in on.charIn: c=15 t=table add=function",
			"13 in on.charIn: c=nil t=table add=function"
		]
	);
	s.on("enterKey", &[]);
	assert_eq!(
		(s.printed.as_slice(), s.errors.as_slice()),
		(["0".into()].as_slice(), ["script:20: here".into()].as_slice())
	);
}

#[test]
fn a_debugged_script_does_the_same() {
	let deep = format!(
		"local {} = 1 local function f() return {} end print(pcall(f))",
		names(150),
		names(60).replace(',', "+")
	);
	for source in [
		"local t = {f = function(self, x) return x and x * 2 or 'none' end, [1] = 5; 6} print(t:f(4), t:f(), #t, t[1])
local i = 0 repeat local done = i > 2 i = i + 1 until done print(i)
while i < 9 and not (i == 7) do i = i + 1 if i == 6 then break end end print(i)
if i == 1 then print 'a' elseif i == 6 then print [[b]] else print 'c' end
for k, v in pairs {a = 1} do print(k, v) end for n = 3, 1, -1 do print(n); end;
local function fact(n) if n < 2 then return 1 end return n * fact(n - 1) end print(fact(10))
function t.a(...) local a, b = ... return select('#', ...), b, a end print(t.a(1, nil, 3))
do local x = 1; do local x = 2 print(x) end print(x) end
print(pcall(function() local z = nil; z.y = 1 end))
print((function(...) return arg.n end)(1, 2), -2 ^ 2, 'a' .. 1 .. 'b', not nil == true)
print(select(2, pcall(function()
  local s = 'x'
  return s + 1
end)))",
		"print(1)\nlocal t = setmetatable({}, {__index = function(_, k) return k .. '!' end})\nprint(t.x)\nerror('x', 0)",
		"local a = 1\nprint(a)\nlocal b = a.b.c",
		"while true do end",
		"x = = 1",
		// More outer variables than Lua allows with one call more: it runs without its local variables.
		&deep,
		"",
	] {
		let start = Start {
			source,
			..Start::default()
		};
		let (plain, debugged) = (Script::with(start), Script::debug(start, Some(&[]), &[]));
		assert!(
			plain.printed.len() + plain.errors.len() > 0 || source.is_empty(),
			"{source}"
		);
		assert_eq!(
			(plain.printed, plain.errors),
			(debugged.printed, debugged.errors),
			"{source}"
		);
	}
	let s = Script::debug(
		Start {
			source: &deep,
			..Start::default()
		},
		Some(&["1"]),
		&[],
	);
	assert_eq!(s.calls[0][3], "");
}

fn names(n: usize) -> String {
	(0..n).map(|n| format!("v{n}")).collect::<Vec<_>>().join(",")
}
