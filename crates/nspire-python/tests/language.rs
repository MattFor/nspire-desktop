//! Language level: what TI's MicroPython (1.11 generation) accepts runs; the newer syntax it rejects is rejected.

mod common;

use common::{Host, output, run};

#[test]
fn guidebook_sample_programs() {
	let mut h = Host::start();
	h.inputs.push_back("Ada".into());
	let hello =
		"name=input(\"What's your name? \")\nprint(\"Hello, \", name)\nprint(\"\\n Press ctrl+R to run again\")";
	assert_eq!(h.run(hello).ok(), "Hello,  Ada\n\n Press ctrl+R to run again\n");

	let squares = "for index in range(5):\n\tsquare = index**2\n\tcube = index**3\n\tprint(\"Index: \", index, \"Square: \", \
	               square,\n\t\t\"Cube: \", cube)";
	assert_eq!(output(squares).lines().nth(4), Some("Index:  4 Square:  16 Cube:  64"));

	let coins = "from random import *\ndef coin_flip(n):\n\theads = tails = 0\n\tfor i in range(n):\n\t\tside=randint(0,1)\n\
	             \t\tif (side == 0):\n\t\t\theads = heads + 1\n\t\telse:\n\t\t\ttails = tails + 1\n\tprint(n, \"coin flips: \
	             Heads: \", heads, \"Tails: \", tails)\n";
	let mut h = Host::start();
	h.run(coins).ok();
	let out = h.exec("coin_flip(100)").ok().to_string();
	let nums: Vec<i32> = out.split_whitespace().filter_map(|w| w.parse().ok()).collect();
	assert_eq!(nums[0], 100);
	assert_eq!(nums[1] + nums[2], 100);
}

#[test]
fn check_compiles_without_running() {
	let mut h = Host::start();
	h.session.check("prog", "x = 1\nprint('ran')\n").unwrap();
	let o = h.collect();
	assert_eq!(o.ok(), "");
	assert!(!o.globals.contains(&"x".to_string()));
	h.session.check("prog", "x = 1\nif x\n    pass\n").unwrap();
	let o = h.collect();
	assert_eq!((o.err().kind.as_str(), o.err().line), ("SyntaxError", Some(2)));
}

#[test]
fn core_language_features() {
	let src = r#"
class Point:
    def __init__(self, x, y):
        self.x, self.y = x, y
    def __add__(self, o):
        return Point(self.x + o.x, self.y + o.y)
    def __repr__(self):
        return 'Point(%d, %d)' % (self.x, self.y)
def gen(n):
    for i in range(n):
        yield i * i
def outer():
    c = 0
    def inc():
        nonlocal c
        c += 1
        return c
    inc(); return inc()
def kw(*args, **kwargs):
    return len(args), sorted(kwargs.items())
total = 0
try:
    1 / 0
except ZeroDivisionError as e:
    total += 1
finally:
    total += 10
print(Point(1, 2) + Point(3, 4), list(gen(4)), outer(), kw(1, 2, a=3))
print([x for x in range(10) if x % 3 == 0], {k: k * 2 for k in 'ab'}, {1, 2} | {3}, (lambda a, b=2: a * b)(4))
print("{:>6.2f}|{}|{!r}".format(3.14159, 'x', 'y'), '%05.1f' % 2.25, 'a,b,c'.split(','), total)
print(2 ** 70, -7 // 2, 7 % -3, divmod(17, 5), round(2.675, 2), int('ff', 16), abs(-3 + 4j))
print(sorted([3, 1, 2], reverse=True), max([4, 9, 2]), min(5, 3), sum([1, 2, 3]), [1, 2, 3][::-1], b'xy' + bytes([65]))
assert total == 11
with open_ctx() as v if False else Ctx() as v:
    pass
"#;
	// The last statement is deliberately broken: `with ... if ... else` is not Python.
	let o = run(src);
	assert_eq!(o.err().kind, "SyntaxError");
	let src = src.replace("with open_ctx() as v if False else Ctx() as v:\n    pass\n", "");
	let out = output(&src);
	let lines: Vec<&str> = out.lines().collect();
	assert_eq!(lines[0], "Point(4, 6) [0, 1, 4, 9] 2 (2, [('a', 3)])");
	assert_eq!(lines[1], "[0, 3, 6, 9] {'a': 'aa', 'b': 'bb'} {1, 2, 3} 8");
	// MicroPython's formatter rounds 2.25 up (CPython prints 002.2); TI's MicroPython does the same.
	assert_eq!(lines[2], "  3.14|x|'y' 002.3 ['a', 'b', 'c'] 11");
	assert_eq!(lines[3], "1180591620717411303424 -4 -2 (3, 2) 2.68 255 5.0");
	assert_eq!(lines[4], "[3, 2, 1] 9 3 6 [3, 2, 1] b'xyA'");
	// MicroPython strings take no slice step; neither does TI's.
	assert_eq!(run("'abc'[::-1]").err().kind, "NotImplementedError");
}

#[test]
fn context_managers_and_generators_send() {
	let src = "class C:\n    def __enter__(self):\n        print('in')\n        return 5\n    def __exit__(self, *a):\n        \
	           print('out')\nwith C() as v:\n    print(v)\ndef g():\n    x = yield 1\n    yield x * 2\nit = g()\nnext(it)\n\
	           print(it.send(21))";
	assert_eq!(output(src), "in\n5\nout\n42\n");
}

#[test]
fn floats_print_with_sixteen_digits_like_ti() {
	assert_eq!(
		output("print(0.1 + 0.2, 1/3, 2/3, 1e22, 1e16, 123456789012345678.0, 1.5e-7, 100.0, 2.5, -0.0)"),
		"0.3 0.3333333333333333 0.6666666666666666 1e+22 1e+16 1.234567890123457e+17 1.5e-07 100.0 2.5 -0.0\n"
	);
	assert_eq!(
		output("print(complex(0.1 + 0.2, 1), repr(0.1 + 0.2), str(1/3))"),
		"(0.3+1j) 0.3 0.3333333333333333\n"
	);
}

#[test]
fn f_strings_are_rejected_like_ti() {
	let o = run("x = 1\nprint(f'{x}')");
	assert_eq!(o.err().kind, "SyntaxError");
	assert_eq!(o.err().line, Some(2));
	assert_eq!(o.err().message, "invalid syntax");
	assert!(run("x = 1\nprint(f'{x=}')").error.is_some());
	assert!(run("print(rf'{1}')").error.is_some());
}

#[test]
fn walrus_and_async_are_rejected_like_ti() {
	for (src, line) in [
		("if (n := 3) > 2:\n    pass", 1),
		("x = 0\nasync def f():\n    pass", 2),
		("def f():\n    await g()", 2),
		("async def f():\n    async for x in y:\n        pass", 1),
	] {
		let o = run(src);
		assert_eq!(o.err().kind, "SyntaxError", "{src}");
		assert_eq!(o.err().line, Some(line), "{src}");
	}
	// The names stay usable as identifiers, as in Python 3.4-era MicroPython.
	assert_eq!(output("async = 1\nawait = 2\nprint(async + await)"), "3\n");
}

#[test]
fn ti_keyword_list_matches() {
	// TI lists 33 keywords (guidebook appendix); none of them may be an identifier.
	for kw in [
		"False", "None", "True", "and", "as", "assert", "break", "class", "continue", "def", "del", "elif", "else",
		"except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or",
		"pass", "raise", "return", "try", "while", "with", "yield",
	] {
		assert_eq!(run(&format!("{kw} = 1")).err().kind, "SyntaxError", "{kw}");
	}
}

#[test]
fn standard_modules_available() {
	let out = output(
		"import math, cmath, random, time, sys, gc, array, collections, micropython\nprint(math.sqrt(16), \
		 math.pi, cmath.sqrt(-1), sys.implementation.name)\nrandom.seed(1)\nprint(0 <= random.random() < 1, \
		 random.choice([7]), random.randrange(0, 10, 5) in (0, 5), 1 <= random.uniform(1, 2) <= 2)\n\
		 print(array.array('i', [1, 2]), len(collections.deque((), 2)), \
		 callable(gc.collect))",
	);
	assert_eq!(
		out,
		"4.0 3.141592653589793 (6.123233995736766e-17+1j) micropython\nTrue 7 True True\narray('i', [1, 2]) 0 True\n"
	);
}

#[test]
fn math_module_covers_the_menu() {
	let out = output(
		"from math import *\nprint(fabs(-2), sqrt(2), exp(1) == e, pow(2, 10), log(8, 2), log(e), fmod(7, 3), \
		 ceil(1.2), floor(-1.2), trunc(-1.7), frexp(8.0))\nprint(round(degrees(pi)), radians(180) == pi, sin(0), \
		 cos(0), tan(0), asin(1) == pi / 2, acos(1), atan(0), atan2(1, 1) == pi / 4)",
	);
	assert_eq!(
		out,
		"2.0 1.414213562373095 True 1024.0 3.0 1.0 1.0 2 -2 -1 (0.5, 4)\n180 True 0.0 1.0 0.0 True 0.0 0.0 True\n"
	);
}

#[test]
fn cmath_module_covers_the_menu() {
	let out = output(
		"from cmath import *\nz = complex(3, 4)\nprint(z.real, z.imag, abs(z), polar(1j), phase(-1), rect(1, 0), \
		 exp(0), log(1), log10(100), sqrt(-4), cos(0), sin(0))",
	);
	assert_eq!(
		out,
		"3.0 4.0 5.0 (1.0, 1.570796326794897) 3.141592653589793 (1+0j) (1+0j) 0j (2+0j) (1.224646799147353e-16+2j) (1-0j) 0j\n"
	);
}

#[test]
fn time_module_uses_the_2000_epoch() {
	let out = output(
		"import time\nt = time.localtime(86400 * (366 + 180))\nprint(t[0], t[1], len(time.localtime()))\n\
		 print(time.mktime(time.localtime(1000000)) == 1000000, 700000000 < time.time() < 2000000000)\n\
		 s = time.ticks_ms()\ntime.sleep(0.05)\nprint(time.ticks_diff(time.ticks_ms(), s) >= 50, \
		 type(time.clock()).__name__, time.ticks_cpu() >= 0)",
	);
	assert_eq!(out, "2001 6 9\nTrue True\nTrue float True\n");
}

#[test]
fn print_arguments_and_shell_echo() {
	let mut h = Host::start();
	assert_eq!(h.exec("print(1, 2, sep='-', end='!')").ok(), "1-2!");
	assert_eq!(h.exec("print()").ok(), "\n");
	assert_eq!(h.exec("'text'").ok(), "'text'\n");
	assert_eq!(h.exec("None").ok(), "");
	assert_eq!(h.exec("[1, 2.5, 'a']").ok(), "[1, 2.5, 'a']\n");
	assert_eq!(
		h.exec("class W:\n    def write(self, s):\n        print('[' + s + ']', end='')\nprint('x', file=W())")
			.ok(),
		"[x\n]"
	);
}

#[test]
fn shell_keeps_state_between_inputs_and_runs() {
	let mut h = Host::start();
	let o = h.run("x = 5\ndef double(v):\n    return 2 * v\n_hidden = 1");
	o.ok();
	assert_eq!(o.globals, ["double", "x"]);
	assert_eq!(h.exec("double(x)").ok(), "10\n");
	let o = h.exec("y = x + 1\nprint(y)");
	assert_eq!(o.ok(), "6\n");
	assert_eq!(o.globals, ["double", "x", "y"]);
	assert_eq!(h.exec("for i in range(2):\n    print(i)\n").ok(), "0\n1\n");
}

#[test]
fn errors_report_type_message_and_line() {
	let o = run("a = 1\nb = 2\nprint(c)");
	let e = o.err();
	assert_eq!(
		(e.kind.as_str(), e.message.as_str(), e.line),
		("NameError", "name 'c' isn't defined", Some(3))
	);
	assert_eq!(
		e.traceback,
		"Traceback (most recent call last):\n  File \"prog.py\", line 3, in <module>\nNameError: name 'c' isn't defined\n"
	);

	let o = run("def f(x):\n    return x / 0\n\nf(1)");
	assert_eq!((o.err().kind.as_str(), o.err().line), ("ZeroDivisionError", Some(2)));

	let o = run("x = (1,\nprint(x)\n");
	assert_eq!(o.err().kind, "SyntaxError");

	let o = run("if True:\nprint(1)");
	assert_eq!((o.err().kind.as_str(), o.err().line), ("SyntaxError", Some(2)));
	let o = run("if 1:\n    a = 1\n  b = 2");
	assert_eq!((o.err().kind.as_str(), o.err().line), ("IndentationError", Some(2)));

	let mut h = Host::start();
	h.run("def f():\n    return [][1]").ok();
	let o = h.exec("f()");
	assert_eq!((o.err().kind.as_str(), o.err().line), ("IndexError", Some(1)));
	assert!(
		o.err().traceback.contains("File \"prog.py\", line 2, in f"),
		"{}",
		o.err().traceback
	);

	let o = run("raise ValueError('custom')");
	assert_eq!(
		(o.err().kind.as_str(), o.err().message.as_str()),
		("ValueError", "custom")
	);
	let o = run("class MyError(Exception):\n    pass\nraise MyError");
	assert_eq!(o.err().kind, "MyError");
}

#[test]
fn sys_exit_ends_the_program_quietly() {
	let o = run("import sys\nprint('a')\nsys.exit()\nprint('b')");
	assert_eq!(o.ok(), "a\n");
}

#[test]
fn programs_import_document_modules() {
	let mut config = common::config();
	config.modules.insert(
		"mylib".into(),
		"def ver():\n    return '1.0'\nVALUE = 42\n_private = 1\n".into(),
	);
	config.modules.insert("broken".into(), "def f(:\n".into());
	let mut h = Host::with(config);
	assert_eq!(
		h.run("from mylib import *\nprint(ver(), VALUE, '_private' in globals())")
			.ok(),
		"1.0 42 False\n"
	);
	h.exec("import mylib").ok();
	assert_eq!(h.exec("mylib.VALUE").ok(), "42\n");
	let o = h.exec("import broken");
	assert_eq!(o.err().kind, "SyntaxError");
	assert!(o.err().traceback.contains("broken.py"), "{}", o.err().traceback);
	let o = h.exec("import missing");
	assert_eq!(
		(o.err().kind.as_str(), o.err().message.as_str()),
		("ImportError", "no module named 'missing'")
	);
	// Built-in modules win over a document module of the same name, as on the handheld.
	let mut config = common::config();
	config.modules.insert("math".into(), "pi = 3".into());
	assert_eq!(Host::with(config).run("import math\nprint(math.pi > 3)").ok(), "True\n");
}

/// A comparison may empty the list that is sorted or is a heap.
#[test]
fn lists_that_a_comparison_empties() {
	let out = output(
		"import heapq, gc\nitems = []\n\
		 class E:\n    def __init__(self, v):\n        self.v = v\n\
		 \x20   def __lt__(self, other):\n        items.clear()\n        gc.collect()\n\
		 \x20       return self.v < other.v\n\
		 def fill():\n    for i in range(50):\n        items.append(E(i * 7 % 50))\n\
		 for work in (lambda: heapq.heappop(items), lambda: heapq.heapify(items), \
		 lambda: heapq.heappush(items, E(0)), lambda: items.sort(), lambda: items.sort(key=lambda e: items.clear() or e.v)):\n\
		 \x20   fill()\n    try:\n        work()\n    except Exception as e:\n        print(type(e).__name__, e)\n\
		 numbers = [3, 1, 2]\nnumbers.sort(reverse=True)\nprint(numbers, sorted('banana'))",
	);
	let modified = "ValueError list modified\n";
	assert_eq!(
		out,
		format!("{}[3, 2, 1] ['a', 'a', 'a', 'b', 'n', 'n']\n", modified.repeat(5))
	);
}

/// A comparison or a hash may empty the list, dict or set that is searched.
#[test]
fn collections_that_a_comparison_empties() {
	let out = output(
		"import gc\nitems = []\nd = {}\ns = set()\n\
		 class E:\n    def __init__(self, v):\n        self.v = v\n\
		 \x20   def empty(self):\n        items.clear()\n        d.clear()\n        s.clear()\n        gc.collect()\n\
		 \x20   def __hash__(self):\n        if self.v < 0:\n            self.empty()\n        return 1\n\
		 \x20   def __eq__(self, other):\n        self.empty()\n        return False\n\
		 \x20   def __gt__(self, other):\n        self.empty()\n        return False\n\
		 def fill():\n    items.extend([E(i) for i in range(50)])\n    d[E(0)] = 1\n    s.add(E(0))\n\
		 other = [E(i) for i in range(50)]\n\
		 for work in (lambda: items.count(1), lambda: items.index(1), lambda: items.remove(1), lambda: items == other, \
		 lambda: items < other, lambda: 1 in items, lambda: d.get(E(1)), lambda: d.get(E(-1)), lambda: E(1) in s, \
		 lambda: s.add(E(-1))):\n\
		 \x20   fill()\n    try:\n        print(work())\n    except Exception as e:\n        print(type(e).__name__, e)\n\
		 a = [3, 1, 2]\n\
		 print(a.count(1), a.index(2), a.index(2, 1, 9), a < [3, 2], a <= [3, 1, 2], a > [3, 1], a >= [4], a == [3, 1, 2], a != [3])\n",
	);
	let missing = "ValueError object not in sequence\n";
	let modified = "ValueError collection modified\n";
	assert_eq!(
		out,
		format!(
			"0\n{missing}{missing}False\nFalse\nFalse\n{}1 2 2 True True True False True True\n",
			modified.repeat(4)
		)
	);
}

/// TI's small modules that compute only.
#[test]
fn tis_helper_modules_are_there() {
	let out = output(
		"import re, heapq, binascii, errno, hashlib\n\
		 m = re.match('([a-z]+)=([0-9]+)', 'x=12')\nprint(m.group(1), m.group(2), re.search('[0-9]', 'ab'))\n\
		 h = [5, 1, 4]\nheapq.heapify(h)\nheapq.heappush(h, 0)\nprint(heapq.heappop(h), heapq.heappop(h))\n\
		 print(binascii.hexlify(hashlib.sha256(b'abc').digest())[:8], binascii.a2b_base64('VEk='))\n\
		 print(errno.errorcode[errno.ENOENT])\n\
		 try:\n    re.match('(a*)*b', 'a' * 100000)\nexcept RuntimeError as e:\n    print(e)",
	);
	assert_eq!(
		out,
		"x 12 None\n0 1\nb'ba7816bf' b'TI'\nENOENT\nmaximum recursion depth exceeded\n"
	);
}
