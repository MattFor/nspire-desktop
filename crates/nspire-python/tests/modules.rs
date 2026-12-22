//! The ti_* modules: drawing streams, images, plotting and data sharing with a scripted host.

mod common;

use std::time::Duration;

use common::{Host, output, run};
use nspire_python::DrawOp::{self, *};
use nspire_python::{Event, Image, PenSize, PenStyle, Request, Rgb, Value};

fn draws(source: &str) -> Vec<DrawOp> {
	let o = run(source);
	o.ok();
	o.draws
}

fn error(source: &str) -> (String, String) {
	let o = run(source);
	let e = o.err();
	(e.kind.clone(), e.message.clone())
}

fn err(kind: &str, message: &str) -> (String, String) {
	(kind.to_string(), message.to_string())
}

// ---- ti_draw ----

#[test]
fn ti_draw_shapes_reach_the_canvas_in_pixels() {
	let ops = draws(
		"from ti_draw import *\ndraw_line(1, 2, 3, 4)\ndraw_rect(10, 20, 30, 40)\nfill_rect(1, 1, 2, 2)\n\
		 draw_circle(50, 60, 7)\nfill_circle(5, 6, 1)\ndraw_text(5, 6, 'hi')\ndraw_arc(1, 2, 30, 40, 0, 90)\n\
		 fill_arc(1, 2, 3, 4, 45, 180.5)\ndraw_poly([1, 2, 3], [4, 5, 6])\nfill_poly([0, 9], [0, 9])\nplot_xy(3, 4, 13)",
	);
	assert_eq!(
		ops,
		vec![
			Line {
				x1: 1,
				y1: 2,
				x2: 3,
				y2: 4
			},
			Rect {
				x: 10,
				y: 20,
				w: 30,
				h: 40
			},
			FillRect { x: 1, y: 1, w: 2, h: 2 },
			Circle { x: 50, y: 60, r: 7 },
			FillCircle { x: 5, y: 6, r: 1 },
			Text {
				x: 5,
				y: 6,
				text: "hi".into()
			},
			Arc {
				x: 1,
				y: 2,
				w: 30,
				h: 40,
				start: 0.0,
				span: 90.0
			},
			FillArc {
				x: 1,
				y: 2,
				w: 3,
				h: 4,
				start: 45.0,
				span: 180.5
			},
			Poly(vec![(1, 4), (2, 5), (3, 6)]),
			FillPoly(vec![(0, 0), (9, 9)]),
			PlotXY { x: 3, y: 4, shape: 13 },
		]
	);
}

#[test]
fn ti_draw_state_clear_and_buffer() {
	let ops = draws(
		"from ti_draw import *\nset_color(255, 0, 0)\nset_color((1, 2, 3))\nset_pen('thick', 'dashed')\n\
		 set_pen('medium', 'dotted')\nclear()\nclear(1, 2, 3, 4)\nclear_rect(5, 6, 7, 8)\nuse_buffer()\npaint_buffer()\n\
		 print(get_screen_dim())",
	);
	assert_eq!(
		ops,
		vec![
			SetColor(Rgb { r: 255, g: 0, b: 0 }),
			SetColor(Rgb { r: 1, g: 2, b: 3 }),
			SetPen(PenSize::Thick, PenStyle::Dashed),
			SetPen(PenSize::Medium, PenStyle::Dotted),
			Clear(None),
			Clear(Some((1, 2, 3, 4))),
			Clear(Some((5, 6, 7, 8))),
			UseBuffer,
			PaintBuffer,
		]
	);
	assert_eq!(output("from ti_draw import *\nprint(get_screen_dim())"), "(318, 212)\n");
}

#[test]
fn ti_draw_set_window_maps_to_pixels_with_y_up() {
	let ops = draws(
		"from ti_draw import *\nset_window(-10, 10, -10, 10)\ndraw_line(-10, 10, 10, -10)\nfill_circle(0, 0, 1)\n\
		 draw_rect(0, 0, 1, 1)\ndraw_text(0, 0, 'o')\ndraw_poly([0, 10], [10, 0])",
	);
	assert_eq!(
		ops,
		vec![
			Line {
				x1: 0,
				y1: 0,
				x2: 318,
				y2: 212
			},
			FillCircle { x: 159, y: 106, r: 16 },
			Rect {
				x: 159,
				y: 95,
				w: 16,
				h: 11
			},
			Text {
				x: 159,
				y: 106,
				text: "o".into()
			},
			Poly(vec![(159, 0), (318, 106)]),
		]
	);
}

#[test]
fn ti_draw_rejects_bad_arguments() {
	let pre = "from ti_draw import *\n";
	assert_eq!(
		error(&format!("{pre}set_color(256, 0, 0)")),
		err("ValueError", "Value is out of range 0 to 255")
	);
	assert_eq!(
		error(&format!("{pre}set_color('a', 0, 0)")),
		err("TypeError", "can't convert str to int")
	);
	assert_eq!(
		error(&format!("{pre}set_pen('huge', 'solid')")),
		err("ValueError", "Invalid pen size")
	);
	assert_eq!(
		error(&format!("{pre}set_pen('thin', 'wavy')")),
		err("ValueError", "Invalid pen style")
	);
	assert_eq!(
		error(&format!("{pre}set_window(1, 0, 0, 1)")),
		err("ValueError", "Invalid x range")
	);
	assert_eq!(
		error(&format!("{pre}set_window(0, 1, 1, 1)")),
		err("ValueError", "Invalid y range")
	);
	assert_eq!(
		error(&format!("{pre}draw_line('a', 0, 1, 1)")),
		err("TypeError", "can't convert str to float")
	);
	assert_eq!(
		error(&format!("{pre}plot_xy(1, 1, 14)")),
		err("ValueError", "shape must be in range 1-13")
	);
	assert_eq!(
		error(&format!("{pre}draw_poly([1, 2], [1])")),
		err("ValueError", "Lists must be the same length")
	);
	assert_eq!(error(&format!("{pre}clear(1, 2)")).0, "TypeError");
	let o = run(&format!("{pre}x = 1\nset_color(0, 0, 999)"));
	assert_eq!(
		o.err().line,
		Some(3),
		"the error points at the program line, not at ti_draw"
	);
}

#[test]
fn guidebook_drawing_sample_on_the_canvas() {
	let mut h = Host::start();
	h.run(
		"from ti_draw import *\ndraw_circle(50,50,40)\nset_color(255,0,0)\nfill_rect(100,100,180,80)\nset_color(0,255,0)\n\
		 set_pen(\"thin\",\"dotted\")\ndraw_circle(200,100,40)\nset_color(0,0,0)\ndraw_text(20,200,\"Press Enter to exit\")",
	)
	.ok();
	let shapes = h.canvas.shapes();
	assert_eq!(shapes.len(), 4);
	assert_eq!(
		(shapes[0].color, shapes[0].pen),
		(Rgb::BLACK, (PenSize::Thin, PenStyle::Solid))
	);
	assert_eq!(shapes[1].color, Rgb { r: 255, g: 0, b: 0 });
	assert_eq!(shapes[2].op, Circle { x: 200, y: 100, r: 40 });
	assert_eq!(
		(shapes[2].color, shapes[2].pen),
		(Rgb { r: 0, g: 255, b: 0 }, (PenSize::Thin, PenStyle::Dotted))
	);
	assert_eq!(
		shapes[3].op,
		Text {
			x: 20,
			y: 200,
			text: "Press Enter to exit".into()
		}
	);
	assert!(h.canvas.is_used());
}

// ---- ti_image ----

fn bridge() -> Image {
	Image {
		name: "bridge".into(),
		width: 2,
		height: 1,
		rgb: vec![10, 20, 30, 40, 50, 60],
	}
}

#[test]
fn ti_image_new_get_set_show_copy() {
	let o = run(
		"from ti_image import *\nim = new_image(2, 2, (255, 0, 0))\nim.set_pixel(0, 0, (0, 0, 255))\n\
		 print(im.get_pixel(0, 0), im.get_pixel(1, 1), im.w, im.h, im.name)\nc = copy_image(im)\nc.set_pixel(1, 1, (1, 1, 1))\n\
		 print(im.get_pixel(1, 1), c.get_pixel(1, 1))\nim.show_image(5, 6)",
	);
	assert_eq!(
		o.ok(),
		"(0, 0, 255) (255, 0, 0) 2 2 Generated Image\n(255, 0, 0) (1, 1, 1)\n"
	);
	assert_eq!(
		o.draws,
		vec![DrawOp::Image {
			x: 5,
			y: 6,
			width: 2,
			height: 2,
			rgb: vec![0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 0, 0].into()
		}]
	);
}

#[test]
fn ti_image_loads_document_images_by_name_or_number() {
	let mut config = common::config();
	config.images = vec![
		bridge(),
		Image {
			name: "manhole_cover".into(),
			width: 1,
			height: 1,
			rgb: vec![9, 9, 9],
		},
	];
	let mut h = Host::with(config);
	let src = "from ti_image import *\nim1=load_image(\"bridge\")\npx_val = im1.get_pixel(1,0)\nprint(px_val)\n\
	           im1.set_pixel(1,0,(0,0,255))\nnew_px = im1.get_pixel(1,0)\nprint(new_px)\nprint(im1.w, im1.h, im1.name)\n\
	           print(load_image(2).name)";
	assert_eq!(
		h.run(src).ok(),
		"(40, 50, 60)\n(0, 0, 255)\n2 1 bridge\nmanhole_cover\n"
	);
	let o = h.exec("load_image('nope')");
	assert_eq!(
		(o.err().kind.as_str(), o.err().message.as_str()),
		("ValueError", "Image not found")
	);
	let o = h.exec("load_image(3)");
	assert_eq!(o.err().message, "Image not found");
}

#[test]
fn ti_image_rejects_bad_arguments() {
	let pre = "from ti_image import *\nim = new_image(2, 2, (0, 0, 0))\n";
	let cases = [
		("im.get_pixel(5, 5)", "ValueError", "Invalid value for x or y"),
		("im.get_pixel(0.5, 0)", "TypeError", "x and y must be integers"),
		(
			"im.set_pixel(0, 0, (1, 2))",
			"TypeError",
			"rgb must be a tuple of three elements",
		),
		(
			"im.set_pixel(0, 0, (1, 2, 300))",
			"ValueError",
			"rgb elements must be in range 0-255",
		),
		(
			"im.set_pixel(0, 0, (1, 2, 'a'))",
			"TypeError",
			"rgb elements must be integers",
		),
		("im.show_image(0.5, 0)", "TypeError", "Arguments must be integers"),
		(
			"new_image(0, 1, (0, 0, 0))",
			"ValueError",
			"Invalid value for width or height",
		),
		(
			"new_image(1.0, 1, (0, 0, 0))",
			"TypeError",
			"width and height must be integers",
		),
		(
			"new_image(1, 1, [0, 0, 0])",
			"TypeError",
			"rgb must be an (r,g,b) tuple",
		),
		("copy_image(5)", "TypeError", "Argument must be an image"),
		(
			"load_image(0)",
			"TypeError",
			"Argument must be a positive integer or a string",
		),
		(
			"load_image(1.5)",
			"TypeError",
			"Argument must be a positive integer or a string",
		),
	];
	for (call, kind, message) in cases {
		assert_eq!(error(&format!("{pre}{call}")), err(kind, message), "{call}");
	}
}

// ---- ti_system ----

#[test]
fn ti_system_store_and_recall_go_through_the_app() {
	let mut h = Host::start();
	h.vars.insert("a".into(), Value::Int(21));
	h.vars.insert("l".into(), Value::List(vec![1.into(), 2.5.into()]));
	h.functions.insert("f".into(), |x| x * x);
	let o = h.run(
		"from ti_system import *\na = recall_value(\"a\")\nstore_value(\"b\", a * 2)\nstore_value(\"c\", 0.5)\n\
		 store_list(\"m\", [1, 2.5])\nstore_value(\"big\", 2 ** 70)\nprint(a, recall_list(\"l\"), eval_function(\"f\", 3))",
	);
	assert_eq!(o.ok(), "21 [1, 2.5] 9.0\n");
	assert_eq!(h.vars["b"], Value::Int(42));
	assert_eq!(h.vars["c"], Value::Float(0.5));
	assert_eq!(h.vars["m"], Value::List(vec![1.into(), 2.5.into()]));
	assert_eq!(h.vars["big"], Value::BigInt("1180591620717411303424".into()));
	assert_eq!(
		o.requests,
		vec![
			Request::Recall { name: "a".into() },
			Request::Store {
				name: "b".into(),
				value: Value::Int(42)
			},
			Request::Store {
				name: "c".into(),
				value: Value::Float(0.5)
			},
			Request::StoreList {
				name: "m".into(),
				values: vec![1.into(), 2.5.into()]
			},
			Request::Store {
				name: "big".into(),
				value: Value::BigInt("1180591620717411303424".into())
			},
			Request::RecallList { name: "l".into() },
			Request::EvalFunction {
				name: "f".into(),
				arg: Value::Int(3)
			},
		]
	);
}

#[test]
fn ti_system_errors() {
	let pre = "from ti_system import *\n";
	assert_eq!(
		error(&format!("{pre}store_value('c', 'x')")),
		err("TypeError", "Variable must be a number")
	);
	assert_eq!(
		error(&format!("{pre}store_value('c', True)")),
		err("TypeError", "Variable must be a number")
	);
	assert_eq!(
		error(&format!("{pre}store_list('m', 5)")),
		err("TypeError", "Variable must be a list")
	);
	assert_eq!(
		error(&format!("{pre}store_list('m', [1, 'a'])")),
		err("TypeError", "Variable must be a list")
	);
	assert_eq!(
		error(&format!("{pre}store_list('m', (1, 2))")),
		err("TypeError", "Variable must be a list")
	);
	assert_eq!(
		error(&format!("{pre}recall_value(5)")),
		err("TypeError", "Variable name must be a string")
	);
	assert_eq!(
		error(&format!("{pre}recall_value('zz')")),
		err("NameError", "zz is undefined")
	);
	assert_eq!(
		error(&format!("{pre}eval_function('g', 1)")),
		err("NameError", "g is undefined")
	);
	assert_eq!(
		error(&format!("{pre}eval_function('g', 'x')")),
		err("TypeError", "Argument must be a number")
	);
}

#[test]
fn ti_system_platform_history_time_and_mouse() {
	let mut h = Host::start();
	let o = h.run(
		"from ti_system import *\nimport time\nprint(get_platform(), get_mouse())\nclear_history()\nt = get_time_ms()\n\
		 time.sleep(0.03)\nprint(type(t).__name__, get_time_ms() - t >= 30)",
	);
	assert_eq!(o.ok(), "dt (-1, -1)\nint True\n");
	assert!(o.events.contains(&Event::ClearHistory));
	h.session.set_mouse(Some((10, 20)));
	assert_eq!(h.exec("get_mouse()").ok(), "(10, 20)\n");
}

#[test]
fn ti_system_get_key_polls_and_waits() {
	let mut h = Host::start();
	assert_eq!(h.run("from ti_system import *\nprint(repr(get_key()))").ok(), "''\n");
	h.session.press_key("esc");
	h.session.press_key("5");
	assert_eq!(
		h.exec("print(get_key(), get_key(), repr(get_key()))").ok(),
		"esc 5 ''\n"
	);

	// get_key(1) blocks until a key arrives.
	h.session.exec("k = get_key(1)\nprint('got', k)").unwrap();
	std::thread::sleep(Duration::from_millis(150));
	h.session.press_key("enter");
	assert_eq!(h.collect().ok(), "got enter\n");

	// The guidebook idiom.
	h.session.exec("n = 0\nwhile get_key() != 'esc':\n    n += 1").unwrap();
	std::thread::sleep(Duration::from_millis(100));
	h.session.press_key("esc");
	h.collect().ok();
	assert_eq!(h.exec("n > 0").ok(), "True\n");
}

#[test]
fn ti_system_has_the_names_its_menu_does_not_list() {
	let mut h = Host::start();
	let o = h.run("from ti_system import *\nt = clock()\nwait(0.05)\nprint(clock() - t > 0.04, escape())");
	assert_eq!(o.ok(), "True False\n");
	h.session.press_key("esc");
	assert_eq!(h.exec("escape()").ok(), "True\n");
	assert_eq!(
		draws("from ti_system import *\nfrom ti_draw import *\nsys_color(255, 0, 0)\ndraw_line(0, 0, 1, 1)"),
		draws("from ti_draw import *\nset_color(255, 0, 0)\ndraw_line(0, 0, 1, 1)")
	);
}

#[test]
fn reads_keys_follows_the_current_command() {
	let mut h = Host::start();
	h.run("from ti_system import *");
	assert!(!h.session.reads_keys());
	h.exec("get_key()");
	assert!(h.session.reads_keys());
	h.exec("1");
	assert!(!h.session.reads_keys(), "reset for each command");
}

// ---- ti_plotlib ----

#[test]
fn ti_plotlib_window_and_properties() {
	let mut h = Host::start();
	assert_eq!(
		h.run("import ti_plotlib as plt\nprint(plt.xmin, plt.xmax, plt.ymin, plt.ymax)")
			.ok(),
		"-10.0 10.0 -6.67 6.67\n"
	);
	assert_eq!(
		h.exec("plt.window(0, 10, 0, 5)\nprint(plt.xmin, plt.ymax)").ok(),
		"0.0 5.0\n"
	);
	assert_eq!(
		h.exec("plt.auto_window([0, 10], [0, 20])\nprint(plt.xmin, plt.xmax, plt.ymin, plt.ymax)")
			.ok(),
		"-1.0 11.0 -2.0 22.0\n"
	);
	let o = h.exec("plt.window(1, 0, 0, 1)");
	assert_eq!(
		(o.err().kind.as_str(), o.err().message.as_str()),
		("ValueError", "Invalid x range")
	);
	let o = h.exec("plt.auto_window([1, 1], [0, 2])");
	assert_eq!(o.err().message, "Invalid x list for autoscale");
}

#[test]
fn ti_plotlib_draws_through_ti_draw() {
	let pre = "import ti_plotlib as plt\nplt.window(0, 10, 0, 5)\n";
	assert_eq!(
		draws(&format!("{pre}plt.line(0, 0, 10, 5, '')")),
		vec![Line {
			x1: 0,
			y1: 212,
			x2: 318,
			y2: 0
		}]
	);
	assert_eq!(
		draws(&format!("{pre}plt.plot([0, 5, 10], [0, 5, 0])")),
		vec![
			Line {
				x1: 0,
				y1: 212,
				x2: 159,
				y2: 0
			},
			Line {
				x1: 159,
				y1: 0,
				x2: 318,
				y2: 212
			},
		]
	);
	assert_eq!(
		draws(&format!("{pre}plt.plot(5, 2.5, 'o')")),
		vec![FillCircle { x: 159, y: 106, r: 2 }]
	);
	assert_eq!(
		draws(&format!("{pre}plt.scatter([5, 10], [0, 5], '.')")),
		vec![
			FillRect {
				x: 159,
				y: 212,
				w: 1,
				h: 1
			},
			FillRect {
				x: 318,
				y: 0,
				w: 1,
				h: 1
			},
		]
	);
	assert_eq!(draws(&format!("{pre}plt.scatter([5, 6], [0, 0], 'x')")).len(), 4);
	assert_eq!(draws(&format!("{pre}plt.line(0, 0, 10, 5, 'arrow')")).len(), 3);
	assert_eq!(
		draws("import ti_plotlib as plt\nplt.cls()\nplt.use_buffer()\nplt.show_plot()"),
		vec![Clear(None), UseBuffer, PaintBuffer]
	);
	assert_eq!(
		draws("import ti_plotlib as plt\nplt.color(28, 242, 221)\nplt.pen('medium', 'dashed')"),
		vec![
			SetColor(Rgb { r: 28, g: 242, b: 221 }),
			SetPen(PenSize::Medium, PenStyle::Dashed),
		]
	);
}

#[test]
fn ti_plotlib_text_rows() {
	let ops = draws("import ti_plotlib as plt\nplt.text_at(2, 'hi', 'left')\nplt.title('T')");
	assert_eq!(ops[1], SetPen(PenSize::Thin, PenStyle::Solid));
	assert_eq!(
		ops[2],
		FillRect {
			x: 0,
			y: 18,
			w: 318,
			h: 17
		}
	);
	assert_eq!(
		ops[5],
		Text {
			x: 2,
			y: 32,
			text: "hi".into()
		}
	);
	assert!(
		ops.contains(&Text {
			x: 156,
			y: 15,
			text: "T".into()
		}),
		"{ops:?}"
	);
	let ops = draws("import ti_plotlib as plt\nplt.labels('x', 'y', 12, 2)");
	assert_eq!(
		ops,
		vec![
			Text {
				x: 309,
				y: 209,
				text: "x".into()
			},
			Text {
				x: 2,
				y: 32,
				text: "y".into()
			}
		]
	);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.text_at(13, 'x')"),
		err("ValueError", "Invalid row.")
	);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.text_at(1.5, 'x')"),
		err("TypeError", "Argument must be an integer")
	);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.text_at(1, 'x', 'top')"),
		err("ValueError", "Invalid arguments")
	);
}

#[test]
fn ti_plotlib_axes_and_grid() {
	let ops = draws("import ti_plotlib as plt\nplt.axes('axes')");
	assert!(
		ops.contains(&Line {
			x1: 0,
			y1: 106,
			x2: 318,
			y2: 106
		}),
		"{ops:?}"
	);
	assert!(
		ops.contains(&Line {
			x1: 159,
			y1: 0,
			x2: 159,
			y2: 212
		}),
		"{ops:?}"
	);
	assert_eq!(draws("import ti_plotlib as plt\nplt.axes('off')"), vec![]);
	let ticks = draws("import ti_plotlib as plt\nplt.axes('on')").len();
	assert!(ticks > 20, "{ticks}");
	let ops = draws("import ti_plotlib as plt\nplt.window(0, 2, 0, 2)\nplt.grid(1, 1, 'dashed')");
	assert_eq!(ops[0], SetColor(Rgb { r: 192, g: 192, b: 192 }));
	assert_eq!(ops[1], SetPen(PenSize::Thin, PenStyle::Dashed));
	assert_eq!(ops.iter().filter(|o| matches!(o, Line { .. })).count(), 6);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.grid(0, 1)"),
		err("ValueError", "Invalid grid scale value.")
	);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.grid(1, 1, 'zig')"),
		err("ValueError", "Invalid grid line style")
	);
	assert_eq!(
		error("import ti_plotlib as plt\nplt.axes('both')"),
		err("ValueError", "Invalid arguments")
	);
}

#[test]
fn ti_plotlib_lin_reg_stores_slope_and_intercept() {
	let o = run(
		"import ti_plotlib as plt\nplt.window(0, 4, 0, 8)\nplt.lin_reg([1, 2, 3], [3, 5, 7], 'center', 11)\nprint(plt.m, plt.b)",
	);
	assert_eq!(o.ok(), "2.0 1.0\n");
	assert!(
		o.draws.contains(&Line {
			x1: 0,
			y1: 186,
			x2: 318,
			y2: -26
		}),
		"{:?}",
		o.draws
	);
	assert!(
		o.draws
			.iter()
			.any(|d| matches!(d, Text { text, .. } if text == "y=2.0x+1.0")),
		"{:?}",
		o.draws
	);
	let o = run("import ti_plotlib as plt\nplt.lin_reg([1, 2], [1, -5])\nprint(plt.m, plt.b)");
	assert_eq!(o.ok(), "-6.0 7.0\n");
	assert!(
		o.draws
			.iter()
			.any(|d| matches!(d, Text { text, .. } if text == "y=-6.0x+7.0"))
	);
}

#[test]
fn ti_plotlib_rejects_bad_arguments() {
	let pre = "import ti_plotlib as plt\n";
	let cases = [
		("plt.scatter([1], [2])", "ValueError", "Lists must have > 1 element."),
		(
			"plt.scatter([1, 2], [1])",
			"ValueError",
			"Lists must be the same length.",
		),
		("plt.scatter(1, 2)", "TypeError", "Method requires 2 list arguments."),
		(
			"plt.scatter([1, 'a'], [1, 2])",
			"TypeError",
			"Argument must be a number",
		),
		(
			"plt.plot('a', 'b')",
			"TypeError",
			"Arguments must be 2 lists or 2 numbers",
		),
		("plt.plot(1, 2, 'q')", "ValueError", "Invalid argument"),
		("plt.line(0, 0, 1, 1, 'dots')", "ValueError", "Invalid argument"),
		("plt.color(300, 0, 0)", "ValueError", "Value is out of range 0 to 255"),
		("plt.color(1.5, 0, 0)", "TypeError", "Argument must be an integer"),
		("plt.pen('x', 'solid')", "ValueError", "Invalid pen size"),
		("plt.pen('thin', 'x')", "ValueError", "Invalid pen style"),
		("plt.window('a', 1, 0, 1)", "TypeError", "Argument must be a number"),
	];
	for (call, kind, message) in cases {
		assert_eq!(error(&format!("{pre}{call}")), err(kind, message), "{call}");
	}
}

#[test]
fn guidebook_plotting_sample_on_the_canvas() {
	let mut h = Host::start();
	h.run(
		"import ti_plotlib as plt\nplt.window(-10,10,-10,10)\nplt.axes(\"on\")\nplt.grid(1,1,\"dashed\")\n\
		 plt.title(\"                TITLE\")\nplt.pen(\"medium\",\"solid\")\nplt.color(28,242,221)\n\
		 plt.line(-5,5,5,-5,\"arrow\")\nplt.pen(\"thin\",\"dashed\")\nplt.color(224,54,243)\nplt.line(-5,-5,5,5,\"\")\n\
		 plt.color(0,0,0)\nxlist=[1,2,3,4,5]\nylist=[5,4,3,2,1]\nplt.scatter(xlist,ylist, \"x\")",
	)
	.ok();
	let shapes = h.canvas.shapes();
	let teal = Rgb { r: 28, g: 242, b: 221 };
	let arrow: Vec<_> = shapes.iter().filter(|s| s.color == teal).collect();
	assert_eq!(arrow.len(), 3);
	assert!(arrow.iter().all(|s| s.pen == (PenSize::Medium, PenStyle::Solid)));
	assert_eq!(
		arrow[0].op,
		Line {
			x1: 80,
			y1: 53,
			x2: 238,
			y2: 159
		}
	);
	let magenta = shapes
		.iter()
		.find(|s| s.color == Rgb { r: 224, g: 54, b: 243 })
		.unwrap();
	assert_eq!(magenta.pen, (PenSize::Thin, PenStyle::Dashed));
	assert_eq!(
		shapes.iter().rev().take(10).filter(|s| s.color == Rgb::BLACK).count(),
		10
	);
}

// ---- ti_hub, ti_rover, ti_innovator ----

#[test]
fn ti_rover_import_fails_without_hardware() {
	let o = run("x = 1\nimport ti_rover as rv\nrv.forward(1)");
	let e = o.err();
	assert_eq!(
		(e.kind.as_str(), e.message.as_str(), e.line),
		("tihubException", "Hub not connected", Some(2))
	);
}

#[test]
fn ti_hub_devices_fail_without_hardware() {
	for call in [
		"color.rgb(255, 0, 255)",
		"brightness.measurement()",
		"led('OUT 1')",
		"sound.note('A4', 1)",
		"rgb_array()",
		"serial()",
		"onboard_light()",
	] {
		let o = run(&format!("from ti_hub import *\n{call}"));
		let e = o.err();
		assert_eq!(
			(e.kind.as_str(), e.message.as_str(), e.line),
			("tihubException", "TI-Innovator is not present.", Some(2)),
			"{call}"
		);
	}
	let o = run(
		"import ti_hub\nfrom ti_innovator import tihubException\ntry:\n    ti_hub.light.on()\nexcept tihubException as e:\n    print('caught', e)",
	);
	assert_eq!(o.ok(), "caught TI-Innovator is not present.\n");
}

#[test]
fn guidebook_hub_sample_stops_at_the_first_hub_call() {
	let mut h = Host::start();
	h.inputs.push_back(String::new());
	let o = h.run(
		"from ti_hub import *\nfrom math import *\nfrom random import *\nfrom time import sleep\n\
		 from ti_plotlib import text_at,cls\nfrom ti_system import get_key\n\
		 print(\"Connect the TI-Innovator Hub and hit 'enter'\")\ninput()\nprint(\"Blinking the RGB LED for 4 seconds\")\n\
		 color.rgb(255,0,255)",
	);
	assert_eq!(
		o.output,
		"Connect the TI-Innovator Hub and hit 'enter'\nBlinking the RGB LED for 4 seconds\n"
	);
	assert_eq!((o.err().kind.as_str(), o.err().line), ("tihubException", Some(10)));
}
