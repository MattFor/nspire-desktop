//! Numbers a foreign document can store must not hold the thread that draws the page.

use std::sync::mpsc;
use std::time::Duration;

use nspire_desktop::model::datastats::{Curve, curve_layout, curve_window, number};

/// Runs `f` on a thread of its own; `Err` when it takes longer than `secs` of wall time.
fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Result<T, ()> {
	let (tx, rx) = mpsc::channel();
	std::thread::Builder::new()
		.stack_size(8 << 20)
		.spawn(move || {
			let _ = tx.send(f());
		})
		.expect("thread");
	rx.recv_timeout(Duration::from_secs(secs)).map_err(|_| ())
}

#[test]
fn stored_parameters_draw_in_time() {
	let odd = [
		-1.0,
		0.0,
		1e-300,
		1e-5,
		0.5,
		3.0,
		1e6,
		1e18,
		1e300,
		f64::INFINITY,
		f64::NAN,
	];
	let mut slow = Vec::new();
	for subtype in 14..=17 {
		for a in odd {
			for b in odd {
				let params = match subtype {
					14 | 17 => vec![a, b],
					_ if b.to_bits() == odd[0].to_bits() => vec![a],
					_ => continue,
				};
				for shade in [[f64::NEG_INFINITY, 1.0], [1e-300, 1e300], [0.5, f64::NAN]] {
					let p = params.clone();
					let done = within(20, move || {
						let window = curve_window(subtype, &p).unwrap_or([-5.0, 5.0, 0.0, 1.0]);
						for window in [window, [0.0, 1e-300, 0.0, 1.0], [1e17, 1e17 + 32.0, 0.0, 1e-300]] {
							curve_layout(
								&Curve {
									subtype,
									params: p.clone(),
									shade: vec![shade],
									test: false,
									window,
									label: String::new(),
								},
								636.0,
								424.0,
								2.0,
							);
						}
					});
					if done.is_err() {
						slow.push(format!("curve {subtype} {params:?} shade {shade:?}"));
					}
				}
				if slow.len() > 5 {
					panic!("over 20 s: {slow:#?}");
				}
			}
		}
	}
	assert!(slow.is_empty(), "over 20 s: {slow:#?}");
}

#[test]
fn stored_expressions_give_a_number_in_time() {
	let mut slow = Vec::new();
	for text in [
		"9^9^9",
		"7^100000000",
		"100000000!",
		"1000000!",
		"(1/3)^100000000",
		"sum(seq(n,n,1,10^9))",
		"sum(seq(1/n,n,1,10^6))",
		"nCr(10^9,5*10^8)",
		"2^(2^(2^(2^(2^2))))",
		"factor(10^60+7)",
		"gcd(3^1000000,7^1000000)",
		"dim(newList(10^9))",
		"randSeed(1)",
	] {
		if within(20, move || number(text)).is_err() {
			slow.push(text);
		}
	}
	assert!(slow.is_empty(), "over 20 s: {slow:#?}");
}

/// The main thread paints the drawing screen, so what a program draws far outside it must cost little.
#[test]
fn drawing_far_outside_the_screen_is_cheap() {
	use nspire_python::{Canvas, DrawOp, PenSize, PenStyle};
	let (low, high) = (i32::MIN, i32::MAX);
	let far = |x: i32| x.clamp(-8_000_000, 8_000_000);
	let mut slow = Vec::new();
	for style in [PenStyle::Solid, PenStyle::Dotted, PenStyle::Dashed] {
		for (what, op) in [
			(
				"line",
				DrawOp::Line {
					x1: low,
					y1: 5,
					x2: high,
					y2: 5,
				},
			),
			(
				"line in range",
				DrawOp::Line {
					x1: far(low),
					y1: 5,
					x2: far(high),
					y2: 6,
				},
			),
			(
				"rect",
				DrawOp::Rect {
					x: far(low),
					y: far(low),
					w: 2 * far(high),
					h: 2 * far(high),
				},
			),
			(
				"circle",
				DrawOp::Circle {
					x: 159,
					y: 106,
					r: far(high),
				},
			),
			(
				"arc",
				DrawOp::Arc {
					x: far(low),
					y: far(low),
					w: high,
					h: high,
					start: 0.0,
					span: 360.0,
				},
			),
			(
				"poly",
				DrawOp::Poly(vec![(far(low), 1), (far(high), 2), (far(low), 3), (far(high), 4)]),
			),
		] {
			let mut canvas = Canvas::new();
			canvas.apply(&[DrawOp::SetPen(PenSize::Thin, style)]);
			canvas.apply(&vec![op; 10]);
			// The best of three: a busy machine can hold one up.
			let tries = [(); 3].map(|()| {
				let t = std::time::Instant::now();
				nspire_desktop::ui::python::render(&canvas).expect("a picture");
				t.elapsed()
			});
			let took = tries.into_iter().min().expect("three");
			println!("{what} {style:?}: {took:?} for 10");
			if took > Duration::from_millis(500) {
				slow.push(format!("10 times {what} {style:?}: {took:?}"));
			}
		}
	}
	assert!(slow.is_empty(), "{slow:#?}");
}
