//! The Python editor's and Shell's application menus (ui-reference 12.11; labels, order, separators and snippet
//! templates as TI's resources have them) and the insert path of their snippets.
//!
//! A snippet is TI's template: `\r` is a line break, `\r\n` a line break the caret goes past, `@` one indent
//! level, and each Private Use Area character an empty field (tns-format 7.3), kept in the program text.

use super::calcmenu::Item;
use Item::{Action, Insert, Separator, Sub};

/// The Python editor's menu, in TI's order. The last item is the More Modules entry used last ([`modules`]), TI Draw
/// in a new program.
pub const EDITOR: &[Item] = &[
	Sub(
		"Actions",
		&[
			Action("New...", "insert-python"),
			Action("Open...", "python-edit::open"),
			Action("Create Copy...", "python-edit::copy"),
			Action("Rename...", "python-edit::rename"),
			Action("Close", "python-edit::close"),
			Action("Settings...", "python-edit::settings"),
			Action("Install as Python module", "python-install"),
		],
	),
	Sub(
		"Run",
		&[
			Action("Run (Ctrl+R)", "python-run"),
			Action("Check Syntax & Save (Ctrl+B)", "python-check"),
			Action("Go to Shell", "python-go-shell"),
		],
	),
	Sub(
		"Edit",
		&[
			Action("Indent (TAB)", "python-edit::indent"),
			Action("Dedent (Shift +TAB)", "python-edit::dedent"),
			Action("Comment/Uncomment (Ctrl+T)", "python-edit::comment"),
			Insert("Insert Multi-line String", "\"\"\"\r\u{E011}\r\"\"\""),
			Separator,
			Action("Find... (Ctrl+F)", "python-edit::find"),
			Action("Replace... (Ctrl+H)", "python-edit::replace"),
			Separator,
			Action("Go to Line... (Ctrl+G)", "python-edit::goto"),
			Action("Insert Line Above", "python-edit::line-above"),
			Action("Paste Line Below", "python-edit::paste-below"),
			Action("Go to Next Line (Ctrl+Enter)", "python-edit::next-line"),
		],
	),
	BUILT_INS,
	Separator,
	MATH,
	RANDOM,
	Separator,
	TI_PLOTLIB,
	TI_HUB,
	TI_ROVER,
	MORE_MODULES,
	Sub("TI Draw", TI_DRAW),
];

/// The Shell's menu up to More Modules, in TI's order; `A:Variables` follows it, filled from the Shell's names.
pub const SHELL: &[Item] = &[
	Sub(
		"Tools",
		&[
			Action("Rerun Last Program  (Ctrl+R)", "python-rerun"),
			Action("Go to Python Editor", "python-edit::go-editor"),
			Action("Run...", "python-edit::run"),
			Action("Clear History", "python-clear-history"),
			Action("Reinitialize Shell", "python-reinit"),
			Action("dir()", "python-edit::dir"),
			Action("From PROGRAM import *...", "python-edit::import"),
			Action("Install as Python module", "python-install"),
		],
	),
	Sub(
		"Edit",
		&[
			Action("Indent (TAB)", "python-edit::indent"),
			Action("Dedent (Shift +TAB)", "python-edit::dedent"),
			Action("Comment/Uncomment (Ctrl+T)", "python-edit::comment"),
			Separator,
			Action("Beginning of Line (Ctrl+8)", "python-edit::line-start"),
			Action("End of Line (Ctrl+2)", "python-edit::line-end"),
			Action("Jump to Top (Ctrl+7)", "python-edit::top"),
			Action("Jump to Bottom (Ctrl+1)", "python-edit::bottom"),
		],
	),
	BUILT_INS,
	Separator,
	MATH,
	RANDOM,
	Separator,
	TI_PLOTLIB,
	TI_HUB,
	TI_ROVER,
	MORE_MODULES,
];

/// Whether `c` is an empty snippet field.
pub fn is_field(c: char) -> bool {
	('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// The grey hint word TI draws for an empty field **[TI]** (`_study/rea/facts/python-placeholders.tsv`: phoenix.dll's
/// table of field characters and pyed strings).
pub fn hint(c: char) -> Option<&'static str> {
	HINTS
		.binary_search_by_key(&c, |&(k, _)| k)
		.ok()
		.and_then(|i| HINTS.get(i))
		.map(|&(_, h)| h)
}

/// Field character and hint, sorted by character.
const HINTS: &[(char, &str)] = &[
	('\u{E000}', "BooleanExpr"),
	('\u{E001}', "block"),
	('\u{E002}', "var"),
	('\u{E003}', "size"),
	('\u{E004}', "start"),
	('\u{E005}', "stop"),
	('\u{E006}', "step"),
	('\u{E007}', "list"),
	('\u{E008}', "index"),
	('\u{E009}', "value"),
	('\u{E00A}', "base"),
	('\u{E00B}', "min"),
	('\u{E00C}', "max"),
	('\u{E00D}', "sequence"),
	('\u{E00E}', "integer"),
	('\u{E00F}', "function"),
	('\u{E010}', "argument"),
	('\u{E011}', "comment"),
	('\u{E012}', "item"),
	('\u{E013}', "delimiter"),
	('\u{E014}', "unit"),
	('\u{E015}', "unit"),
	('\u{E016}', "unit"),
	('\u{E017}', "rate"),
	('\u{E018}', "port"),
	('\u{E019}', "port"),
	('\u{E01A}', "bb_port"),
	('\u{E01B}', "vernier"),
	('\u{E01C}', "mark"),
	('\u{E01D}', "mode"),
	('\u{E01E}', "size"),
	('\u{E01F}', "style"),
	('\u{E020}', "red"),
	('\u{E021}', "green"),
	('\u{E022}', "blue"),
	('\u{E023}', "time"),
	('\u{E024}', "frequency"),
	('\u{E025}', "frequency"),
	('\u{E026}', "note"),
	('\u{E027}', "type"),
	('\u{E028}', "seconds"),
	('\u{E029}', "row"),
	('\u{E02A}', "text"),
	('\u{E02B}', "align"),
	('\u{E02C}', "duty"),
	('\u{E02D}', "speed"),
	('\u{E02E}', "pos"),
	('\u{E02F}', "frequency"),
	('\u{E030}', "value"),
	('\u{E031}', "value"),
	('\u{E032}', "value"),
	('\u{E033}', "value"),
	('\u{E034}', "led_position"),
	('\u{E035}', "radius"),
	('\u{E036}', "tick1"),
	('\u{E037}', "tick2"),
	('\u{E038}', "real"),
	('\u{E039}', "imag"),
	('\u{E03A}', "modulus"),
	('\u{E03B}', "name"),
	('\u{E03C}', "list"),
	('\u{E03D}', "name"),
	('\u{E03E}', "value"),
	('\u{E03F}', "mask"),
	('\u{E040}', "x-list"),
	('\u{E041}', "y-list"),
	('\u{E042}', "yScale"),
	('\u{E043}', "xScale"),
	('\u{E044}', "ymin"),
	('\u{E045}', "ymax"),
	('\u{E046}', "xmin"),
	('\u{E047}', "xmax"),
	('\u{E048}', "x"),
	('\u{E049}', "y"),
	('\u{E04A}', "x-label"),
	('\u{E04B}', "y-label"),
	('\u{E04C}', "title"),
	('\u{E04D}', "x1"),
	('\u{E04E}', "y1"),
	('\u{E04F}', "x2"),
	('\u{E050}', "y2"),
	('\u{E051}', "display"),
	('\u{E052}', "align"),
	('\u{E053}', "row"),
	('\u{E054}', "text"),
	('\u{E055}', "mode"),
	('\u{E056}', "style"),
	('\u{E057}', "width"),
	('\u{E058}', "height"),
	('\u{E059}', "radius"),
	('\u{E05A}', "exprOrString"),
	('\u{E05B}', "startAngle"),
	('\u{E05C}', "arcAngle"),
	('\u{E05D}', "shape"),
	('\u{E05E}', "thickness"),
	('\u{E05F}', "x3"),
	('\u{E060}', "y3"),
	('\u{E061}', "port"),
	('\u{E062}', "port"),
	('\u{E063}', "port"),
	('\u{E064}', "max"),
	('\u{E065}', "min"),
	('\u{E066}', "name"),
	('\u{E067}', "distance"),
	('\u{E068}', "distance"),
	('\u{E069}', "angle"),
	('\u{E06A}', "angle"),
	('\u{E06B}', "theta"),
	('\u{E06C}', "heading"),
	('\u{E06D}', "scale_value"),
	('\u{E06E}', "power"),
	('\u{E06F}', "left_wheel"),
	('\u{E070}', "right_wheel"),
	('\u{E071}', "left_dir"),
	('\u{E072}', "right_dir"),
	('\u{E073}', "x-value"),
	('\u{E074}', "y-value"),
	('\u{E075}', "a"),
	('\u{E076}', "b"),
	('\u{E077}', "name"),
	('\u{E078}', "width"),
	('\u{E079}', "height"),
	('\u{E07A}', "var"),
	('\u{E07B}', "x"),
	('\u{E07C}', "y"),
	('\u{E07D}', "angle"),
	('\u{E07E}', "port"),
	('\u{E07F}', "x-row"),
	('\u{E080}', "y-row"),
	('\u{E081}', "speed"),
	('\u{E082}', "milliseconds"),
	('\u{E083}', "pin"),
	('\u{E084}', "tempo"),
	('\u{E085}', "brightness"),
	('\u{E086}', "x"),
	('\u{E087}', "y"),
	('\u{E088}', "song"),
	('\u{E089}', "duration"),
	('\u{E08A}', "BPM"),
	('\u{E08B}', "sound"),
	('\u{E08C}', "event"),
	('\u{E08D}', "gesture"),
	('\u{E08E}', "state"),
	('\u{E08F}', "value"),
	('\u{E090}', "color"),
	('\u{E091}', "var_x"),
	('\u{E092}', "var_y"),
	('\u{E093}', "var_z"),
	('\u{E094}', "ssid"),
	('\u{E095}', "pswd"),
	('\u{E096}', "loT message"),
	('\u{E097}', "speed"),
	('\u{E098}', "pad ID"),
	('\u{E099}', "distance"),
	('\u{E09A}', "visibility"),
	('\u{E09B}', "x"),
	('\u{E09C}', "y"),
	('\u{E09D}', "z"),
	('\u{E09E}', "z"),
	('\u{E0A0}', "image"),
	('\u{E0A1}', "note"),
	('\u{E0A2}', "octave"),
	('\u{E0A3}', "write key"),
	('\u{E0A4}', "read key"),
	('\u{E0A5}', "button"),
	('\u{E0A6}', "pixels"),
	('\u{E0A7}', "sensor ID"),
	('\u{E0A8}', "sample rate"),
	('\u{E0A9}', "sensor channel"),
	('\u{E0AA}', "sensor"),
	('\u{E0AB}', "pixels"),
	('\u{E0AC}', "color"),
	('\u{E0AD}', "sound"),
	('\u{E0AE}', "light"),
	('\u{E0AF}', "pattern"),
	('\u{E0B0}', "direction"),
	('\u{E0B1}', "speed"),
	('\u{E0B2}', "unit"),
	('\u{E0B3}', "unit"),
	('\u{E0B4}', "loudness"),
	('\u{E0B5}', "positions"),
	('\u{E0B6}', "unit"),
	('\u{E0B7}', "angle"),
];

/// One line's change for Edit ▸ Indent (`indent`), Dedent (`dedent`) or Comment/Uncomment (`comment`) on `lines`:
/// the character offset, how many characters go there and the text put in their place. Indent is two spaces, as
/// in TI's snippets. A comment's `#` goes at the line's start (TI shows `#▮` on an empty line; on a line with text
/// [inferred]); it comes off when every line with text has one. Blank lines of several take no `#`.
pub fn line_edits(lines: &[&str], what: &str) -> Vec<Option<(usize, usize, &'static str)>> {
	let lead = |l: &str| l.chars().take_while(|&c| c == ' ').count();
	let commented = |l: &str| l.trim_start_matches(' ').starts_with('#');
	let blank = |l: &str| l.trim().is_empty();
	let uncomment = lines.iter().any(|l| !blank(l)) && lines.iter().all(|l| blank(l) || commented(l));
	lines
		.iter()
		.map(|&l| match what {
			"indent" => Some((0, 0, "  ")),
			"dedent" => Some((0, lead(l).min(2), "")).filter(|e| e.1 > 0),
			"comment" if uncomment => commented(l).then(|| (lead(l), 1, "")),
			"comment" => (lines.len() == 1 || !blank(l)).then_some((0, 0, "#")),
			_ => None,
		})
		.collect()
}

/// A snippet's text for a caret on a line indented by `indent`, and the selection in it (character offsets): the
/// first empty field, else the space of `( )`, else the end (before a single trailing line break).
pub fn snippet(template: &str, indent: &str) -> (String, usize, usize) {
	let text = template
		.replace("\r\n", "\r")
		.replace('\r', &format!("\n{indent}"))
		.replace('@', "  ");
	let chars: Vec<char> = text.chars().collect();
	if let Some(i) = chars.iter().position(|&c| is_field(c)) {
		return (text, i, i + 1);
	}
	if let Some(i) = text.find("( )") {
		let i = text[..i].chars().count() + 1;
		return (text, i, i + 1);
	}
	let mut end = chars.len();
	if template.ends_with('\r') && !template.ends_with("\r\n") {
		end -= 1 + indent.chars().count();
	}
	(text, end, end)
}

/// Every snippet of a menu: its path of keys (`4.2.1`), label and template.
pub fn snippets(menu: &'static [Item]) -> Vec<(String, &'static str, &'static str)> {
	fn walk(items: &'static [Item], prefix: &str, out: &mut Vec<(String, &'static str, &'static str)>) {
		for (i, item) in items.iter().filter(|i| !matches!(i, Separator)).enumerate() {
			let path = format!("{prefix}{}", super::calcmenu::key(i));
			match item {
				Sub(_, sub) => walk(sub, &format!("{path}."), out),
				Insert(l, t) => out.push((path, l, t)),
				_ => {}
			}
		}
	}
	let mut out = Vec::new();
	walk(menu, "", &mut out);
	out
}

const BUILT_INS: Item = Sub(
	"Built-ins",
	&[
		Sub(
			"Functions",
			&[
				Insert("def function():", "def \u{E00F}(\u{E010}):\r@\u{E001}"),
				Insert("return", "return \r"),
			],
		),
		Sub(
			"Control",
			&[
				Insert("if..", "if \u{E000}:\r"),
				Insert("if..else..", "if \u{E000}:\r@\u{E001}\relse:\r@\u{E001}"),
				Insert(
					"if..elif..else..",
					"if \u{E000}:\r@\u{E001}\relif \u{E000}:\r@\u{E001}\relse:\r@\u{E001}",
				),
				Insert(
					"for index in range(size):",
					"for \u{E008} in range(\u{E003}):\r@\u{E001}",
				),
				Insert(
					"for index in range(start,\u{2009}stop):",
					"for \u{E008} in range(\u{E004},\u{E005}):\r@\u{E001}",
				),
				Insert(
					"for index in range(start,\u{2009}stop,\u{2009}step):",
					"for \u{E008} in range(\u{E004},\u{E005},\u{E006}):\r@\u{E001}",
				),
				Insert("for index in list:", "for \u{E008} in \u{E007}:\r@\u{E001}"),
				Insert("while..", "while \u{E000}:\r@\u{E001}"),
				Insert("elif:", "elif \u{E000}:\r@\u{E001}"),
				Insert("else:", "else:\r@\u{E001}"),
			],
		),
		Sub(
			"Ops",
			&[
				Insert("x=y", "="),
				Insert("x==y", "=="),
				Insert("x!=y", "!="),
				Insert("x>y", ">"),
				Insert("x>=y", ">="),
				Insert("x<y", "<"),
				Insert("x<=y", "<="),
				Insert(" and ", " and "),
				Insert(" or ", " or "),
				Insert("not ", "not "),
				Insert("True", "True"),
				Insert("False", "False"),
			],
		),
		Sub(
			"Lists",
			&[
				Insert("[]", "[]"),
				Insert("list()", "list(\u{E00D})"),
				Insert("len()", "len(\u{E007})"),
				Insert("max()", "max(\u{E007})"),
				Insert("min()", "min(\u{E007})"),
				Insert(".append()", ".append(\u{E012})"),
				Insert(".remove()", ".remove(\u{E012})"),
				Insert(
					"range(start,\u{2009}stop,\u{2009}step)",
					"range(\u{E004},\u{E005},\u{E006})",
				),
				Insert(
					"for index in range(start,\u{2009}stop,\u{2009}step)",
					"for \u{E008} in range(\u{E004},\u{E005},\u{E006})",
				),
				Insert(".insert()", ".insert(\u{E008},\u{E012})"),
				Insert(".split()", ".split(\u{E013})"),
				Insert("sum()", "sum(\u{E007})"),
				Insert("sorted()", "sorted(\u{E007})"),
				Insert(".sort()", ".sort()"),
			],
		),
		Sub(
			"Type",
			&[
				Insert("int()", "int( )"),
				Insert("float()", "float( )"),
				Insert("round(x,\u{2009}ndigits)", "round( )"),
				Insert("str()", "str( )"),
				Insert("complex()", "complex( )"),
				Insert("type()", "type( )"),
			],
		),
		Sub(
			"I/O",
			&[
				Insert("print()", "print( )\r"),
				Insert("input()", "input( )"),
				Insert("eval()", "eval( )"),
				Insert(".format()", ".format(\u{E012})"),
			],
		),
	],
);

const MATH: Item = Sub(
	"Math",
	&[
		Insert("from math import *", "from math import *\r\n"),
		Separator,
		Sub("Const", &[Insert("e", "e"), Insert("pi", "pi")]),
		Sub(
			"Trig",
			&[
				Insert("radians()", "radians( )"),
				Insert("degrees()", "degrees( )"),
				Insert("sin()", "sin( )"),
				Insert("cos()", "cos( )"),
				Insert("tan()", "tan( )"),
				Insert("asin()", "asin( )"),
				Insert("acos()", "acos( )"),
				Insert("atan()", "atan( )"),
				Insert("atan2(y,\u{2009}x)", "atan2(\u{E074},\u{E073})"),
			],
		),
		Insert("fabs()", "fabs( )"),
		Insert("sqrt()", "sqrt( )"),
		Insert("exp()", "exp( )"),
		Insert("pow(x,\u{2009}y)", "pow(\u{E073},\u{E074})"),
		Insert("log(x,\u{2009}base)", "log(\u{E009},\u{E00A})"),
		Insert("fmod(x,\u{2009}y)", "fmod(\u{E073},\u{E074})"),
		Insert("ceil()", "ceil( )"),
		Insert("floor()", "floor( )"),
		Insert("trunc()", "trunc( )"),
		Insert("frexp()", "frexp( )"),
	],
);

const RANDOM: Item = Sub(
	"Random",
	&[
		Insert("from random import *", "from random import *\r\n"),
		Separator,
		Insert("random()", "random()"),
		Insert("uniform(min,\u{2009}max)", "uniform(\u{E00B},\u{E00C})"),
		Insert("randint(min,\u{2009}max)", "randint(\u{E00B},\u{E00C})"),
		Insert("choice(sequence)", "choice(\u{E00D})"),
		Insert(
			"randrange(start,\u{2009}stop,\u{2009}step)",
			"randrange(\u{E004},\u{E005},\u{E006})",
		),
		Insert("seed()", "seed(\u{E00E})"),
	],
);

const TI_PLOTLIB: Item = Sub(
	"TI PlotLib",
	&[
		Insert("import ti_plotlib as plt", "import ti_plotlib as plt\r\n"),
		Separator,
		Sub(
			"Setup",
			&[
				Insert("cls()", "plt.cls()\r"),
				Insert(
					"window(xmin,\u{2009}xmax,\u{2009}ymin,\u{2009}ymax)",
					"plt.window(\u{E046},\u{E047},\u{E044},\u{E045})\r",
				),
				Insert(
					"auto_window(x-list,\u{2009}y-list)",
					"plt.auto_window(\u{E040},\u{E041})\r",
				),
				Insert(
					"grid(x-scale,\u{2009}y-scale,\u{2009}\"style\")",
					"plt.grid(\u{E043},\u{E042},\"\u{E056}\")\r",
				),
				Insert("axes(\"mode\")", "plt.axes(\"\u{E01D}\")\r"),
				Insert(
					"labels(\"x-label\",\u{2009}\"y-label\",\u{2009}x-row,\u{2009}y-row)",
					"plt.labels(\"\u{E04A}\",\"\u{E04B}\",\u{E07F},\u{E080})\r",
				),
				Insert("title(\"title\")", "plt.title(\"\u{E04C}\")\r"),
				Insert("show_plot()", "plt.show_plot()\r"),
				Insert("use_buffer()", "plt.use_buffer()\r"),
			],
		),
		Sub(
			"Draw",
			&[
				Insert(
					"color(red,\u{2009}green,\u{2009}blue)",
					"plt.color(\u{E020},\u{E021},\u{E022})\r",
				),
				Insert("cls()", "plt.cls()\r"),
				Insert("show_plot()", "plt.show_plot()\r"),
				Insert(
					"scatter(x-list,\u{2009}y-list,\u{2009}\"mark\")",
					"plt.scatter(\u{E040},\u{E041},\"\u{E01C}\")\r",
				),
				Insert(
					"plot(x-list,\u{2009}y-list,\u{2009}\"mark\")",
					"plt.plot(\u{E040},\u{E041},\"\u{E01C}\")\r",
				),
				Insert(
					"plot(x,\u{2009}y,\u{2009}\"mark\")",
					"plt.plot(\u{E048},\u{E049},\"\u{E01C}\")\r",
				),
				Insert(
					"line(x1,\u{2009}y1,\u{2009}x2,\u{2009}y2,\u{2009}\"mode\")",
					"plt.line(\u{E04D},\u{E04E},\u{E04F},\u{E050},\"\u{E055}\")\r",
				),
				Insert(
					"lin_reg(x-list,\u{2009}y-list,\u{2009}\"display\")",
					"plt.lin_reg(\u{E040},\u{E041},\"\u{E051}\")\r",
				),
				Insert(
					"pen(\"size\",\u{2009}\"style\")",
					"plt.pen(\"\u{E01E}\",\"\u{E01F}\")\r",
				),
				Insert(
					"text_at(row,\u{2009}\"text\",\u{2009}\"align\")",
					"plt.text_at(\u{E053},\"\u{E054}\",\"\u{E052}\")\r",
				),
			],
		),
		Sub(
			"Properties",
			&[
				Insert("xmin", "plt.xmin"),
				Insert("xmax", "plt.xmax"),
				Insert("ymin", "plt.ymin"),
				Insert("ymax", "plt.ymax"),
				Insert("m", "plt.m"),
				Insert("b", "plt.b"),
			],
		),
	],
);

const TI_HUB: Item = Sub(
	"TI Hub",
	&[
		Insert("from ti_hub import *", "from ti_hub import *\r\n"),
		Separator,
		Sub(
			"Hub Built-in Devices",
			&[
				Sub(
					"Color Output",
					&[
						Insert(
							"rgb(red,\u{2009}green,\u{2009}blue)",
							"color.rgb(\u{E020},\u{E021},\u{E022})\r",
						),
						Insert("blink(frequency,\u{2009}time)", "color.blink(\u{E024},\u{E023})\r"),
						Insert("off()", "color.off()\r"),
					],
				),
				Sub(
					"Light Output",
					&[
						Insert("on()", "light.on()\r"),
						Insert("off()", "light.off()\r"),
						Insert("blink(frequency,\u{2009}time)", "light.blink(\u{E024},\u{E023})\r"),
					],
				),
				Sub(
					"Sound Output",
					&[
						Insert("tone(frequency,\u{2009}time)", "sound.tone(\u{E025},\u{E023})\r"),
						Insert("note(\"note\",\u{2009}time)", "sound.note(\"\u{E026}\",\u{E023})\r"),
						Insert(
							"tone(frequency,\u{2009}time,\u{2009}tempo)",
							"sound.tone(\u{E025},\u{E023},\u{E084})\r",
						),
						Insert(
							"note(\"note\",\u{2009}time,\u{2009}tempo)",
							"sound.note(\"\u{E026}\",\u{E023},\u{E084})\r",
						),
					],
				),
				Sub(
					"Brightness Input",
					&[
						Insert("measurement()", "brightness.measurement()"),
						Insert("range(min,\u{2009}max)", "brightness.range(\u{E065},\u{E064})\r"),
					],
				),
			],
		),
		Sub(
			"Add Input Device",
			&[
				Insert("DHT (Digital Humidity & Temp)", "\u{E002}=dht(\"\u{E07E}\")\r"),
				Insert("Ranger", "\u{E002}=ranger(\"\u{E07E}\")\r"),
				Insert("Light Level", "\u{E002}=light_level(\"\u{E018}\")\r"),
				Insert("Temperature", "\u{E002}=temperature(\"\u{E018}\")\r"),
				Insert("Moisture", "\u{E002}=moisture(\"\u{E018}\")\r"),
				Insert("Magnetic", "\u{E002}=magnetic(\"\u{E018}\")\r"),
				Insert("Vernier", "\u{E002}=vernier(\"\u{E018}\",\"\u{E027}\")\r"),
				Insert("Analog In", "\u{E002}=analog_in(\"\u{E061}\")\r"),
				Insert("Digital In", "\u{E002}=digital(\"\u{E062}\")\r"),
				Insert("Potentiometer", "\u{E002}=potentiometer(\"\u{E061}\")\r"),
				Insert("Thermistor", "\u{E002}=thermistor(\"\u{E061}\")\r"),
				Insert("Loudness", "\u{E002}=loudness(\"\u{E018}\")\r"),
				Insert("Color Input", "\u{E002}=color_input(\"\u{E01A}\")\r"),
				Insert("BB Port", "\u{E002}=bb_port(\u{E03F})\r"),
				Insert("Hub Time", "\u{E002}=hub_time()\r"),
				Insert("TI-RGB Array", "\u{E002}=rgb_array()\r"),
			],
		),
		Sub(
			"Add Output Device",
			&[
				Insert("LED", "\u{E002}=led(\"\u{E019}\")\r"),
				Insert("RGB", "\u{E002}=rgb(\"\u{E019}\")\r"),
				Insert("TI-RGB Array", "\u{E002}=rgb_array()\r"),
				Insert("Speaker", "\u{E002}=speaker(\"\u{E063}\")\r"),
				Insert("Power", "\u{E002}=power(\"\u{E019}\")\r"),
				Insert("Continuous Servo", "\u{E002}=continuous_servo(\"OUT 3\")\r"),
				Insert("Analog Out", "\u{E002}=analog_out(\"\u{E063}\")\r"),
				Insert("Vibration Motor", "\u{E002}=vibration_motor(\"OUT 3\")\r"),
				Insert("Relay", "\u{E002}=relay(\"OUT 3\")\r"),
				Insert("Servo", "\u{E002}=servo(\"OUT 3\")\r"),
				Insert("Squarewave", "\u{E002}=squarewave(\"\u{E063}\")\r"),
				Insert("Digital Out", "\u{E002}=digital(\"\u{E063}\")\r"),
				Insert("BB Port", "\u{E002}=bb_port(\u{E03F})\r"),
			],
		),
		Sub(
			"Commands",
			&[
				Insert("sleep(seconds)", "sleep(\u{E028})\r"),
				Insert(
					"text_at(row,\u{2009}\"text\",\u{2009}\"align\")",
					"text_at(\u{E029},\"\u{E02A}\",\"\u{E02B}\")\r",
				),
				Insert("cls()", "cls()\r"),
				Insert("while get_key()!=\"esc\":", "while get_key() != \"esc\":\r@\u{E001}"),
				Insert("get_key()", "get_key()"),
			],
		),
		Sub(
			"Ports",
			&[
				Insert("OUT 1", "OUT 1"),
				Insert("OUT 2", "OUT 2"),
				Insert("OUT 3", "OUT 3"),
				Insert("IN 1", "IN 1"),
				Insert("IN 2", "IN 2"),
				Insert("IN 3", "IN 3"),
				Insert("BB 1", "BB 1"),
				Insert("BB 2", "BB 2"),
				Insert("BB 3", "BB 3"),
				Insert("BB 4", "BB 4"),
				Insert("BB 5", "BB 5"),
				Insert("BB 6", "BB 6"),
				Insert("BB 7", "BB 7"),
				Insert("BB 8", "BB 8"),
				Insert("BB 9", "BB 9"),
				Insert("BB 10", "BB 10"),
				Insert("I2C", "I2C"),
			],
		),
	],
);

const TI_ROVER: Item = Sub(
	"TI Rover",
	&[
		Insert("import ti_rover as rv", "import ti_rover as rv\r\n"),
		Separator,
		Sub(
			"Drive",
			&[
				Insert("forward(distance)", "rv.forward(\u{E067})\r"),
				Insert("backward(distance)", "rv.backward(\u{E067})\r"),
				Insert("left(angle_degrees)", "rv.left(\u{E069})\r"),
				Insert("right(angle_degrees)", "rv.right(\u{E069})\r"),
				Sub(
					"Drive with Options",
					&[
						Insert("forward_time(time)", "rv.forward_time(\u{E023})\r"),
						Insert("backward_time(time)", "rv.backward_time(\u{E023})\r"),
						Insert(
							"forward(distance,\u{2009}\"unit\")",
							"rv.forward(\u{E068},\"\u{E015}\")\r",
						),
						Insert(
							"backward(distance,\u{2009}\"unit\")",
							"rv.backward(\u{E068},\"\u{E015}\")\r",
						),
						Insert("left(angle,\u{2009}\"unit\")", "rv.left(\u{E07D},\"\u{E014}\")\r"),
						Insert("right(angle,\u{2009}\"unit\")", "rv.right(\u{E07D},\"\u{E014}\")\r"),
						Insert(
							"forward_time(time,\u{2009}speed,\u{2009}\"rate\")",
							"rv.forward_time(\u{E023},\u{E081},\"\u{E016}\")\r",
						),
						Insert(
							"backward_time(time,\u{2009}speed,\u{2009}\"rate\")",
							"rv.backward_time(\u{E023},\u{E081},\"\u{E016}\")\r",
						),
						Insert(
							"forward(distance,\u{2009}\"unit\",\u{2009}speed,\u{2009}\"rate\")",
							"rv.forward(\u{E068},\"\u{E015}\",\u{E081},\"\u{E016}\")\r",
						),
						Insert(
							"backward(distance,\u{2009}\"unit\",\u{2009}speed,\u{2009}\"rate\")",
							"rv.backward(\u{E068},\"\u{E015}\",\u{E081},\"\u{E016}\")\r",
						),
					],
				),
				Separator,
				Insert("stop()", "rv.stop()\r"),
				Insert("stop_clear()", "rv.stop_clear()\r"),
				Insert("resume()", "rv.resume()\r"),
				Insert("stay(time)", "rv.stay(\u{E023})\r"),
				Insert("to_xy(x,\u{2009}y)", "rv.to_xy(\u{E048},\u{E049})\r"),
				Insert("to_polar(r,\u{2009}theta_degrees)", "rv.to_polar(\u{E059},\u{E06B})\r"),
				Insert(
					"to_angle(angle,\u{2009}\"unit\")",
					"rv.to_angle(\u{E06A},\"\u{E014}\")\r",
				),
			],
		),
		Sub(
			"Inputs",
			&[
				Insert("ranger_measurement() \tm", "rv.ranger_measurement()"),
				Insert("color_measurement() \t1-9", "rv.color_measurement()"),
				Insert("red_measurement() \t0-255", "rv.red_measurement()"),
				Insert("green_measurement() \t0-255", "rv.green_measurement()"),
				Insert("blue_measurement() \t0-255", "rv.blue_measurement()"),
				Insert("gray_measurement() \t0-255", "rv.gray_measurement()"),
				Insert("encoders_gyro_measurement() \tlist", "rv.encoders_gyro_measurement()"),
				Insert("gyro_measurement() \tdegrees", "rv.gyro_measurement()"),
				Insert("ranger_time() \tseconds", "rv.ranger_time()"),
			],
		),
		Sub(
			"Outputs",
			&[
				Insert(
					"color_rgb(r,\u{2009}g,\u{2009}b)",
					"rv.color_rgb(\u{E020},\u{E021},\u{E022})\r",
				),
				Insert(
					"color_blink(frequency,\u{2009}time)",
					"rv.color_blink(\u{E024},\u{E023})\r",
				),
				Insert("color_off()", "rv.color_off()\r"),
				Insert("motor_left(speed,\u{2009}time)", "rv.motor_left(\u{E06E},\u{E023})\r"),
				Insert("motor_right(speed,\u{2009}time)", "rv.motor_right(\u{E06E},\u{E023})\r"),
				Insert(
					"motors(\"ldir\",\u{2009}left_val,\u{2009}\"rdir\",\u{2009}right_val,\u{2009}time)",
					"rv.motors(\"\u{E071}\",\u{E06F},\"\u{E072}\",\u{E070},\u{E023})\r",
				),
			],
		),
		Sub(
			"Path",
			&[
				Insert("waypoint_xythdrn()", "rv.waypoint_xythdrn()"),
				Insert("waypoint_prev()", "rv.waypoint_prev()"),
				Insert("waypoint_eta()", "rv.waypoint_eta()"),
				Insert("path_done()", "rv.path_done()"),
				Insert("pathlist_x()", "rv.pathlist_x()"),
				Insert("pathlist_y()", "rv.pathlist_y()"),
				Insert("pathlist_time()", "rv.pathlist_time()"),
				Insert("pathlist_heading()", "rv.pathlist_heading()"),
				Insert("pathlist_distance()", "rv.pathlist_distance()"),
				Insert("pathlist_revs()", "rv.pathlist_revs()"),
				Insert("pathlist_cmdnum()", "rv.pathlist_cmdnum()"),
				Insert("waypoint_x()", "rv.waypoint_x()"),
				Insert("waypoint_y()", "rv.waypoint_y()"),
				Insert("waypoint_time()", "rv.waypoint_time()"),
				Insert("waypoint_heading()", "rv.waypoint_heading()"),
				Insert("waypoint_distance()", "rv.waypoint_distance()"),
				Insert("waypoint_revs()", "rv.waypoint_revs()"),
			],
		),
		Sub(
			"Settings",
			&[
				Insert("units/s", "units/s"),
				Insert("m/s", "m/s"),
				Insert("revs/s", "revs/s"),
				Insert("units", "units"),
				Insert("m", "m"),
				Insert("revs", "revs"),
				Insert("degrees", "degrees"),
				Insert("radians", "radians"),
				Insert("gradians", "grads"),
				Insert("clockwise", "cw"),
				Insert("counter-clockwise", "ccw"),
			],
		),
		Sub(
			"Commands",
			&[
				Insert("sleep(seconds)", "sleep(\u{E028})\r"),
				Insert(
					"text_at(row,\u{2009}\"text\",\u{2009}\"align\")",
					"plt.text_at(\u{E029},\"\u{E02A}\",\"\u{E02B}\")\r",
				),
				Insert("cls()", "plt.cls()\r"),
				Insert("while get_key() != \"esc\":", "while get_key() != \"esc\":\r@\u{E001}"),
				Insert("wait_until_done()", "rv.wait_until_done()\r"),
				Insert("while not path_done()", "while not rv.path_done():\r@\u{E001}"),
				Insert("position(x,\u{2009}y)", "rv.position(\u{E048},\u{E049})\r"),
				Insert(
					"position(x,\u{2009}y,\u{2009}heading,\u{2009}\"unit\")",
					"rv.position(\u{E048},\u{E049},\u{E06C},\"\u{E014}\")\r",
				),
				Insert("grid_origin()", "rv.grid_origin()\r"),
				Insert("grid_m_unit(scale_value)", "rv.grid_m_unit(\u{E06D})\r"),
				Insert("path_clear()", "rv.path_clear()\r"),
				Insert("zero_gyro()", "rv.zero_gyro()\r"),
			],
		),
	],
);

/// The end of the editor's menu: More Modules and its entry `last`, TI Draw when none was used.
pub fn modules(last: Option<usize>) -> [Item; 2] {
	[MORE_MODULES, last.map_or(EDITOR[EDITOR.len() - 1], |n| MODULES[n])]
}

/// The entry of More Modules that has the snippet `template`.
pub fn module(template: &str) -> Option<usize> {
	MODULES
		.iter()
		.position(|m| matches!(m, Sub(_, items) if items.iter().any(|i| matches!(i, Insert(_, t) if *t == template))))
}

const MORE_MODULES: Item = Sub("More Modules", MODULES);

const MODULES: &[Item] = &[
	Sub(
		"Complex Math",
		&[
			Insert("from cmath import *", "from cmath import *\r\n"),
			Separator,
			Insert("complex(real,\u{2009}imag)", "complex(\u{E038},\u{E039})"),
			Insert("rect(modulus,\u{2009}argument)", "rect(\u{E03A},\u{E010})"),
			Insert(".real", ".real"),
			Insert(".imag", ".imag"),
			Insert("polar()", "polar( )"),
			Insert("phase()", "phase( )"),
			Insert("exp()", "exp( )"),
			Insert("cos()", "cos ()"),
			Insert("sin()", "sin( )"),
			Insert("log()", "log( )"),
			Insert("log10()", "log10( )"),
			Insert("sqrt()", "sqrt( )"),
		],
	),
	Sub(
		"Time",
		&[
			Insert("from time import *", "from time import *\r\n"),
			Separator,
			Insert("sleep(seconds)", "sleep(\u{E028})\r"),
			Insert("clock()", "clock()"),
			Insert("localtime()", "localtime()"),
			Insert("ticks_cpu()", "ticks_cpu()"),
			Insert("ticks_diff()", "ticks_diff(\u{E036},\u{E037})"),
		],
	),
	Sub(
		"TI System",
		&[
			Insert("from ti_system import *", "from ti_system import *\r\n"),
			Separator,
			Insert("recall_value(\"name\")", "\u{E002}=recall_value(\"\u{E03B}\")\r"),
			Insert(
				"store_value(\"name\",\u{2009}value)",
				"store_value(\"\u{E03B}\",\u{E03E})\r",
			),
			Insert("recall_list(\"name\")", "\u{E007}=recall_list(\"\u{E066}\")\r"),
			Insert(
				"store_list(\"name\",\u{2009}list)",
				"store_list(\"\u{E066}\",\u{E03C})\r",
			),
			Insert(
				"eval_function(\"name\",\u{2009}value)",
				"\u{E002}=eval_function(\"\u{E03D}\",\u{E03E})\r",
			),
			Separator,
			Insert("get_platform()", "get_platform()"),
			Insert("get_key()", "get_key()"),
			Insert("get_mouse()", "get_mouse()"),
			Insert("while get_key() != \"esc\":", "while get_key() != \"esc\":\r@\u{E001}"),
			Insert("clear_history()", "clear_history()\r"),
			Insert("get_time_ms()", "get_time_ms()"),
		],
	),
	Sub("TI Draw", TI_DRAW),
	Sub(
		"TI Image",
		&[
			Insert("from ti_image import *", "from ti_image import *\r\n"),
			Separator,
			Insert(
				"new_image(width,\u{2009}height,\u{2009}(r,\u{2009}g,\u{2009}b))",
				"\u{E002}=new_image(\u{E078},\u{E079},(\u{E020},\u{E021},\u{E022}))\r",
			),
			Insert("load_image(\"name\")", "\u{E002}=load_image(\u{E077})\r"),
			Insert("copy_image(image)", "\u{E002}=copy_image(\u{E07A})\r"),
		],
	),
];

const TI_DRAW: &[Item] = &[
	Insert("from ti_draw import *", "from ti_draw import *\r\n"),
	Separator,
	Sub(
		"Shape",
		&[
			Insert("draw_line()", "draw_line(\u{E04D},\u{E04E},\u{E04F},\u{E050})\r"),
			Insert("draw_rect()", "draw_rect(\u{E048},\u{E049},\u{E057},\u{E058})\r"),
			Insert("fill_rect()", "fill_rect(\u{E048},\u{E049},\u{E057},\u{E058})\r"),
			Insert("draw_circle()", "draw_circle(\u{E048},\u{E049},\u{E059})\r"),
			Insert("fill_circle()", "fill_circle(\u{E048},\u{E049},\u{E059})\r"),
			Insert("draw_text()", "draw_text(\u{E048},\u{E049},\u{E05A})\r"),
			Insert(
				"draw_arc()",
				"draw_arc(\u{E048},\u{E049},\u{E057},\u{E058},\u{E05B},\u{E05C})\r",
			),
			Insert(
				"fill_arc()",
				"fill_arc(\u{E048},\u{E049},\u{E057},\u{E058},\u{E05B},\u{E05C})\r",
			),
			Insert("draw_poly()", "draw_poly(\u{E040},\u{E041})\r"),
			Insert("fill_poly()", "fill_poly(\u{E040},\u{E041})\r"),
			Insert("plot_xy()", "plot_xy(\u{E048},\u{E049},\u{E05D})\r"),
		],
	),
	Sub(
		"Control",
		&[
			Insert("clear()", "clear()\r"),
			Insert("clear_rect()", "clear_rect(\u{E048},\u{E049},\u{E057},\u{E058})\r"),
			Insert("set_color()", "set_color(\u{E020},\u{E021},\u{E022})\r"),
			Insert("set_pen()", "set_pen(\"\u{E05E}\",\"\u{E056}\")\r"),
			Insert("set_window()", "set_window(\u{E046},\u{E047},\u{E044},\u{E045})\r"),
			Insert("get_screen_dim()", "get_screen_dim()"),
			Insert("use_buffer()", "use_buffer()\r"),
			Insert("paint_buffer()", "paint_buffer()\r"),
		],
	),
];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn indent_dedent_and_comment_lines() {
		let apply = |lines: &[&str], what| -> Vec<String> {
			lines
				.iter()
				.zip(line_edits(lines, what))
				.map(|(l, e)| {
					let mut c: Vec<char> = l.chars().collect();
					if let Some((at, n, ins)) = e {
						c.splice(at..at + n, ins.chars());
					}
					c.into_iter().collect()
				})
				.collect()
		};
		assert_eq!(apply(&[""], "indent"), ["  "]);
		assert_eq!(apply(&["x=1", "  y"], "indent"), ["  x=1", "    y"]);
		assert_eq!(apply(&["   x", " y", "z"], "dedent"), [" x", "y", "z"]);
		assert_eq!(apply(&[""], "comment"), ["#"]);
		assert_eq!(apply(&["x", "", "  y"], "comment"), ["#x", "", "#  y"]);
		assert_eq!(apply(&["#x", "", "#  y"], "comment"), ["x", "", "  y"]);
		assert_eq!(apply(&["  # a", "b"], "comment"), ["#  # a", "#b"]);
		assert_eq!(apply(&["  # a"], "comment"), ["   a"]);
	}

	/// What a snippet leaves in an empty program, the selection shown as 12.11 writes it: `▮` for the caret or the
	/// selected field, `⏎` for a line break.
	fn shown(template: &str, indent: &str) -> String {
		let (text, a, z) = snippet(template, indent);
		let chars: Vec<char> = text.chars().collect();
		let mut out: String = chars[..a].iter().collect();
		out.push('▮');
		out.extend(&chars[z..]);
		out.replace('\n', "⏎")
	}

	fn find(menu: &'static [Item], path: &str) -> (&'static str, &'static str) {
		snippets(menu)
			.into_iter()
			.find(|(p, ..)| p == path)
			.map(|(_, l, t)| (l, t))
			.unwrap_or_else(|| panic!("no {path}"))
	}

	#[test]
	fn trees_match_ti() {
		let labels: Vec<_> = EDITOR.iter().map(Item::label).filter(|l| !l.is_empty()).collect();
		assert_eq!(
			labels,
			[
				"Actions",
				"Run",
				"Edit",
				"Built-ins",
				"Math",
				"Random",
				"TI PlotLib",
				"TI Hub",
				"TI Rover",
				"More Modules",
				"TI Draw"
			]
		);
		for (n, m) in MODULES.iter().enumerate() {
			let Sub(label, items) = m else { panic!("{m:?}") };
			assert_eq!(modules(Some(n)).map(|i| i.label()), ["More Modules", label]);
			for i in *items {
				if let Insert(_, text) = i {
					assert_eq!(module(text), Some(n), "{text}");
				}
			}
		}
		assert_eq!(modules(None).map(|i| i.label()), ["More Modules", "TI Draw"]);
		let labels: Vec<_> = SHELL.iter().map(Item::label).filter(|l| !l.is_empty()).collect();
		assert_eq!(
			labels,
			[
				"Tools",
				"Edit",
				"Built-ins",
				"Math",
				"Random",
				"TI PlotLib",
				"TI Hub",
				"TI Rover",
				"More Modules"
			]
		);
		assert_eq!(snippets(EDITOR).len(), 320);
		assert_eq!(snippets(SHELL).len(), 299);
		assert_eq!(find(EDITOR, "3.4").0, "Insert Multi-line String");
		assert_eq!(find(EDITOR, "4.2.5").0, "for index in range(start,\u{2009}stop):");
		assert_eq!(find(EDITOR, "8.6.H"), ("I2C", "I2C"));
		assert_eq!(find(EDITOR, "A.4.3.8").0, "paint_buffer()");
		assert_eq!(find(EDITOR, "B.3.8").0, "paint_buffer()");
		assert_eq!(find(SHELL, "3.2.1"), find(EDITOR, "4.2.1"));
		assert_eq!(find(SHELL, "9.5.4"), find(EDITOR, "A.5.4"));
	}

	#[test]
	fn every_snippet_leaves_its_text_and_selection() {
		for (path, label, template) in snippets(EDITOR) {
			let (text, a, z) = snippet(template, "");
			let n = text.chars().count();
			assert!(a <= z && z <= n, "{path} {label}");
			assert!(!text.contains(['\r', '@']), "{path} {label}");
			// The fields stay in the text, in the template's order.
			let fields = |s: &str| s.chars().filter(|&c| is_field(c)).collect::<String>();
			assert_eq!(fields(&text), fields(template), "{path} {label}");
			// Each field has TI's hint word.
			assert!(
				text.chars().filter(|&c| is_field(c)).all(|c| hint(c).is_some()),
				"{path} {label}"
			);
			let want = template.replace("\r\n", "\n").replace('\r', "\n").replace('@', "  ");
			assert_eq!(text, want, "{path} {label}");
			match text.chars().position(is_field) {
				Some(i) => assert_eq!((a, z), (i, i + 1), "{path} {label}"),
				None if text.contains("( )") => assert_eq!(z, a + 1, "{path} {label}"),
				None => assert_eq!(a, z, "{path} {label}"),
			}
		}
	}

	#[test]
	fn hints_as_ti_draws_them() {
		assert!(HINTS.windows(2).all(|w| w[0].0 < w[1].0));
		assert_eq!(hint('\u{E003}'), Some("size"));
		assert_eq!(hint('\u{E001}'), Some("block"));
		assert_eq!(hint('\u{E000}'), Some("BooleanExpr"));
		assert_eq!(hint('a'), None);
	}

	#[test]
	fn snippets_read_as_observed() {
		// ui-reference 12.11, with the trailing line break and the space of `( )` from TI's templates.
		for (path, want) in [
			("4.1.1", "def ▮(\u{E010}):⏎  \u{E001}"),
			("4.1.2", "return ▮⏎"),
			("4.2.1", "if ▮:⏎"),
			("4.2.A", "else:⏎  ▮"),
			("4.3.8", " and ▮"),
			("4.4.A", ".insert(▮,\u{E012})"),
			("4.5.1", "int(▮)"),
			("4.6.1", "print(▮)⏎"),
			("5.1", "from math import *⏎▮"),
			("5.3.9", "atan2(▮,\u{E073})"),
			("7.2.1", "plt.cls()▮⏎"),
			("8.3.1", "▮=dht(\"\u{E07E}\")⏎"),
			("A.1.9", "cos ()▮"),
			("3.4", "\"\"\"⏎▮⏎\"\"\""),
		] {
			assert_eq!(shown(find(EDITOR, path).1, ""), want, "{path}");
		}
	}

	#[test]
	fn new_lines_keep_the_indent() {
		let (_, t) = find(EDITOR, "4.2.2");
		assert_eq!(shown(t, "    "), "if ▮:⏎      \u{E001}⏎    else:⏎      \u{E001}");
		assert_eq!(shown(find(EDITOR, "4.6.1").1, "  "), "print(▮)⏎  ");
	}
}
