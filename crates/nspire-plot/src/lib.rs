//! Plotting for TI-Nspire pages, without widgets: the window and its map onto a drawing area, axis ticks and end
//! labels as TI places them, and function sampling that breaks at asymptotes, jumps and domain edges.
//!
//! Graphs draws with it; Data & Statistics and Quick Graph use the same window, ticks and sampling.

mod analyze;
mod contour;
pub mod ode;
mod sample;
pub mod space;
mod zoom;

pub use analyze::{Interest, locate, next_interest};
pub use contour::{Grid, Place, chains};
pub use sample::{Segment, sample};

/// The part of the plane a graph shows, in graph units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
	/// Left end of the x axis.
	pub xmin: f64,
	/// Right end of the x axis.
	pub xmax: f64,
	/// Bottom of the y axis.
	pub ymin: f64,
	/// Top of the y axis.
	pub ymax: f64,
}

impl Window {
	/// Zoom - Standard on a handheld page: ±10 across, the same scale up (as TI stores it).
	pub const STANDARD: Window = Window {
		xmin: -10.0,
		xmax: 10.0,
		ymin: -6.666_666_666_666_7,
		ymax: 6.666_666_666_666_7,
	};

	/// Finite, with each minimum below its maximum (TI refuses the rest: "Minimums must be smaller than
	/// maximums").
	pub fn is_valid(&self) -> bool {
		[self.xmin, self.xmax, self.ymin, self.ymax]
			.iter()
			.all(|v| v.is_finite())
			&& self.xmin < self.xmax
			&& self.ymin < self.ymax
	}
}

/// A window drawn on an area `width` × `height` pixels, y growing downwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
	/// What the area shows.
	pub window: Window,
	/// Area width in pixels.
	pub width: f64,
	/// Area height in pixels.
	pub height: f64,
}

impl Viewport {
	/// The pixel of a graph point.
	pub fn to_px(&self, x: f64, y: f64) -> (f64, f64) {
		let w = self.window;
		(
			(x - w.xmin) / (w.xmax - w.xmin) * self.width,
			(w.ymax - y) / (w.ymax - w.ymin) * self.height,
		)
	}

	/// The graph point of a pixel.
	pub fn from_px(&self, px: f64, py: f64) -> (f64, f64) {
		let w = self.window;
		(
			w.xmin + px / self.width * (w.xmax - w.xmin),
			w.ymax - py / self.height * (w.ymax - w.ymin),
		)
	}
}

/// TI's automatic tick step for an axis `span` graph units long and `length` handheld pixels (a tenth of a page
/// unit) on screen. With S the span scaled to a 320-pixel axis, TI 6.3 takes 1 for S up to 47.5, 2 up to 112.5,
/// 5 up to 192.5, 10 up to 475, and so on by tens (0.5 from 11.25 to 19.25). Each break lies mid-way between the
/// nearest spans TI was seen on either side of (45 and 50, 110 and 115, 19 and 19.5); no single minimum gap
/// between marks fits them.
pub fn tick_step(span: f64, length: f64) -> f64 {
	let usable = span > 0.0 && length > 0.0 && span.is_finite() && length.is_finite();
	if !usable {
		return 1.0;
	}
	let s = span * 320.0 / length;
	// The power of ten that brings S into (19.25, 192.5].
	let unit = 10f64.powf((s / 192.5).log10().ceil());
	// Spans near f64's limits underflow or overflow.
	if !(unit > 0.0 && unit.is_finite()) {
		return 1.0;
	}
	let r = s / unit;
	unit * if r <= 47.5 {
		1.0
	} else if r <= 112.5 {
		2.0
	} else {
		5.0
	}
}

/// The tick marks of `step` between `min` and `max`, the origin included; none for a step too fine to draw.
pub fn ticks(min: f64, max: f64, step: f64) -> Vec<f64> {
	let drawable = step > 0.0 && min.is_finite() && max.is_finite() && (max - min) / step <= 10_000.0;
	if !drawable {
		return Vec::new();
	}
	let (first, last) = ((min / step).ceil() as i64, (max / step).floor() as i64);
	(first..=last).map(|k| k as f64 * step).collect()
}

/// A TI colour `0xRRGGBB` as a page draws it: unchanged on a light page; on a dark one mixed towards white until
/// it has 3:1 contrast with the #2d2d2d page of GTK's dark theme (WCAG's minimum for graphics; darker pages get
/// more). TI's blue has 2.3:1 on near black. The document keeps TI's value.
pub fn page_colour(rgb: u32, dark: bool) -> u32 {
	// Relative luminance of #2d2d2d.
	const PAGE: f64 = 0.0262;
	let linear = |v: f64| {
		if v <= 0.040_45 {
			v / 12.92
		} else {
			((v + 0.055) / 1.055).powf(2.4)
		}
	};
	let luminance = |c: [f64; 3]| 0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2]);
	let c = [16, 8, 0].map(|s| f64::from((rgb >> s) & 0xFF) / 255.0);
	if !dark {
		return rgb;
	}
	(0..=20)
		.map(|i| c.map(|v| v + (1.0 - v) * f64::from(i) / 20.0))
		.find(|m| (luminance(*m) + 0.05) / (PAGE + 0.05) >= 3.0)
		.map_or(0xFF_FFFF, |m| {
			m.iter().fold(0, |acc, v| acc << 8 | (v * 255.0).round() as u32)
		})
}

/// An axis end label as TI shows it: two decimals at most, two digits below 0.1, those with an exponent below 0.0001
/// (`6.67`, `−13`, `0.011`, `−0.00022`, `2ᴇ−6`). U+2212 for minus.
pub fn end_label(v: f64) -> String {
	let size = v.abs();
	if size >= 0.1 || v == 0.0 || v.is_nan() {
		return number((v * 100.0).round() / 100.0, 2);
	}
	if size < 1e-4 {
		let text = format!("{v:.1e}").replace(".0e", "e");
		return text.replace('e', "ᴇ").replace('-', "\u{2212}");
	}
	number(v, 1 + (-size.log10()).ceil() as usize)
}

/// A number with at most `decimals` decimals, trailing zeros dropped, U+2212 for minus.
pub fn number(v: f64, decimals: usize) -> String {
	let s = format!("{:.*}", decimals, v.abs());
	let s = if s.contains('.') {
		s.trim_end_matches('0').trim_end_matches('.')
	} else {
		&s
	};
	if v < 0.0 && s != "0" {
		format!("\u{2212}{s}")
	} else {
		s.to_owned()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tick_steps_are_tis() {
		// (span, handheld pixels, TI's step): Zoom Standard, Trig, Quadrant 1, Decimal, Fit (y), In, Out, typed
		// windows.
		let y = 640.0 / 3.0;
		for (span, length, step) in [
			(20.0, 320.0, 1.0),
			(40.0 / 3.0, y, 1.0),
			(4.0 * std::f64::consts::PI, 320.0, 0.5),
			(8.377_580_409_572_8, y, 0.5),
			(24.0, 320.0, 1.0),
			(63.9, 320.0, 2.0),
			(42.6, y, 2.0),
			(120.020_988_320_058_2, y, 5.0),
			(13.0, y, 1.0),
			(10.0, 320.0, 0.2),
			(20.0 / 3.0, y, 0.2),
			(40.0, 320.0, 1.0),
			(80.0 / 3.0, y, 1.0),
			(7.666_666_6, y, 0.5),
			(12.0, 320.0, 0.5),
			(13.3, 320.0, 0.5),
			(15.0, 320.0, 0.5),
			(18.0, 320.0, 0.5),
			(12.666_666_6, y, 0.5),
			(45.0, 320.0, 1.0),
			(33.333_333, y, 2.0),
			(55.0, 320.0, 2.0),
			(110.0, 320.0, 2.0),
			(80.0, y, 5.0),
			(1e-6, 320.0, 2e-8),
		] {
			let got = tick_step(span, length);
			assert!((got - step).abs() <= step * 1e-12, "{span} over {length}: {got}");
		}
		assert_eq!(tick_step(0.0, 320.0), 1.0);
		// A document can store any finite window: none may hang the drawing.
		for span in [5e-324, 1e-323, 3e-322, 1e-300, 1e300, f64::MAX] {
			assert!(tick_step(span, 320.0) > 0.0, "{span}");
		}
	}

	#[test]
	fn ticks_cover_the_window() {
		assert_eq!(ticks(-2.5, 2.0, 1.0), [-2.0, -1.0, 0.0, 1.0, 2.0]);
		assert_eq!(ticks(0.1, 0.9, 1.0), Vec::<f64>::new());
		assert!(ticks(-1.0, 1.0, 1e-9).is_empty(), "too fine to draw");
	}

	#[test]
	fn labels_and_numbers() {
		assert_eq!(end_label(20.0 / 3.0), "6.67");
		assert_eq!(end_label(-13.001_213_789_806_7), "\u{2212}13");
		assert_eq!(end_label(107.019_774_530_251_5), "107.02");
		assert_eq!(end_label(-0.001), "\u{2212}0.001");
		// Ends of small windows in documents that TI's software saved.
		let small = [
			0.011_283_018_867_9,
			0.043_726_415_094_3,
			-0.001_273_584_905_7,
			-0.000_216_981_132_1,
		];
		assert_eq!(
			small.map(end_label),
			["0.011", "0.044", "\u{2212}0.0013", "\u{2212}0.00022"]
		);
		assert_eq!(
			[2e-6, 6.794e-19, 0.0].map(end_label),
			["2ᴇ\u{2212}6", "6.8ᴇ\u{2212}19", "0"]
		);
		assert_eq!(number(-20.0 / 3.0, 13), "\u{2212}6.6666666666667");
		assert_eq!(number(10.0, 13), "10");
	}

	#[test]
	fn colours_on_light_and_dark_pages() {
		// TI's seven, light page: as stored.
		for c in [0x0000FF, 0xFF0000, 0x000000, 0xFF00FF, 0x008000, 0xFF9933, 0x993300] {
			assert_eq!(page_colour(c, false), c);
		}
		// Dark page: blue, brown and dark green lightened, the rest kept.
		assert_eq!(page_colour(0x0000FF, true), 0x6666FF);
		assert_eq!(page_colour(0x008000, true), 0x1A8D1A);
		assert_ne!(page_colour(0x993300, true), 0x993300);
		for c in [0xFF0000, 0xFF00FF, 0xFF9933] {
			assert_eq!(page_colour(c, true), c);
		}
	}

	#[test]
	fn pixels_and_graph_points_map_both_ways() {
		let v = Viewport {
			window: Window::STANDARD,
			width: 320.0,
			height: 213.0,
		};
		assert_eq!(v.to_px(-10.0, Window::STANDARD.ymax), (0.0, 0.0));
		assert_eq!(v.to_px(0.0, 0.0), (160.0, 106.5));
		let (x, y) = v.from_px(240.0, 53.25);
		assert!((x - 5.0).abs() < 1e-12 && (y - Window::STANDARD.ymax / 2.0).abs() < 1e-12);
		assert!(Window::STANDARD.is_valid());
		assert!(
			!Window {
				xmax: -10.0,
				..Window::STANDARD
			}
			.is_valid()
		);
		assert!(
			!Window {
				ymin: f64::NAN,
				..Window::STANDARD
			}
			.is_valid()
		);
	}
}
