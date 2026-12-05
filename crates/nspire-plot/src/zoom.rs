//! The Zoom items of TI's Window / Zoom menu as window changes.

use crate::Window;

/// The Zoom items' windows (ui-reference 12.15; results observed in TI 6.3 on a handheld page, `tns-format.md`).
impl Window {
	/// Zoom - Quadrant 1 on a handheld page.
	pub const QUADRANT_1: Window = Window {
		xmin: -4.0,
		xmax: 20.0,
		ymin: -2.666_666_666_666_7,
		ymax: 13.333_333_333_333_3,
	};

	/// Zoom - Decimal on a handheld page.
	pub const DECIMAL: Window = Window {
		xmin: -31.95,
		xmax: 31.95,
		ymin: -21.3,
		ymax: 21.3,
	};

	/// Zoom - Trig: x from −2π to 2π, y at the same scale for axes `aspect` (height / width) the size of x's.
	pub fn trig(aspect: f64) -> Window {
		let x = 2.0 * std::f64::consts::PI;
		Window {
			xmin: -x,
			xmax: x,
			ymin: -x * aspect,
			ymax: x * aspect,
		}
	}

	/// Zoom - In (`factor` 0.5) and Out (2): each axis scaled about the point `(x, y)`, which becomes the middle.
	pub fn zoom(&self, factor: f64, (x, y): (f64, f64)) -> Window {
		let (hx, hy) = (
			(self.xmax - self.xmin) * factor / 2.0,
			(self.ymax - self.ymin) * factor / 2.0,
		);
		Window {
			xmin: x - hx,
			xmax: x + hx,
			ymin: y - hy,
			ymax: y + hy,
		}
	}

	/// Moved by `(dx, dy)` graph units.
	pub fn pan(&self, dx: f64, dy: f64) -> Window {
		Window {
			xmin: self.xmin + dx,
			xmax: self.xmax + dx,
			ymin: self.ymin + dy,
			ymax: self.ymax + dy,
		}
	}

	/// Zoom - Square: x kept, y given x's scale on axes `aspect` (height / width), about y's middle.
	pub fn square(&self, aspect: f64) -> Window {
		let (mid, half) = ((self.ymin + self.ymax) / 2.0, (self.xmax - self.xmin) * aspect / 2.0);
		Window {
			ymin: mid - half,
			ymax: mid + half,
			..*self
		}
	}

	/// Zoom - Fit: x kept, y from the lowest to the highest of `values` with a tenth of that added each way; the
	/// window unchanged without a finite value.
	pub fn fit(&self, values: impl IntoIterator<Item = f64>) -> Window {
		let (lo, hi) = values
			.into_iter()
			.filter(|v| v.is_finite())
			.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
		if !(lo.is_finite() && hi.is_finite()) {
			return *self;
		}
		// A flat graph gets a band one unit high around it.
		let margin = if hi > lo { (hi - lo) / 10.0 } else { 0.5 };
		Window {
			ymin: lo - margin,
			ymax: hi + margin,
			..*self
		}
	}

	/// Zoom - Box: the rectangle between two corners; `None` when it has no width or height.
	pub fn boxed((x0, y0): (f64, f64), (x1, y1): (f64, f64)) -> Option<Window> {
		let w = Window {
			xmin: x0.min(x1),
			xmax: x0.max(x1),
			ymin: y0.min(y1),
			ymax: y0.max(y1),
		};
		w.is_valid().then_some(w)
	}
}

#[cfg(test)]
mod tests {
	use super::Window;

	fn near(a: Window, b: [f64; 4]) -> bool {
		[a.xmin, a.xmax, a.ymin, a.ymax]
			.iter()
			.zip(b)
			.all(|(a, b)| (a - b).abs() < 1e-9)
	}

	#[test]
	fn zoom_in_and_out_as_ti() {
		// TI 6.3 after a click at (4.0251572327044, −0.0628930817610) on the standard window.
		let at = (4.025_157_232_704_4, -0.062_893_081_761_0);
		let s = Window::STANDARD;
		assert!(near(
			s.zoom(0.5, at),
			[
				-0.974_842_767_295_6,
				9.025_157_232_704_4,
				-3.396_226_415_094_3,
				3.270_440_251_572_3
			]
		));
		assert!(near(
			s.zoom(2.0, at),
			[
				-15.974_842_767_296,
				24.025_157_232_704,
				-13.396_226_415_094,
				13.270_440_251_572
			]
		));
	}

	#[test]
	fn trig_square_fit_box() {
		let t = Window::trig(2.0 / 3.0);
		assert!(near(
			t,
			[
				-std::f64::consts::TAU,
				std::f64::consts::TAU,
				-4.188_790_204_786_4,
				4.188_790_204_786_4
			]
		));
		assert!(near(
			Window::STANDARD.square(2.0 / 3.0),
			[-10.0, 10.0, -6.666_666_666_666_7, 6.666_666_666_666_7]
		));
		// TI fitted x²−3 on −10…10 to −13.0012…107.0198; one value per column gets within 0.03.
		let f = Window::STANDARD.fit((0..=320).map(|i| -10.0 + f64::from(i) / 16.0).map(|x| x * x - 3.0));
		assert!(
			(f.ymin + 13.001_2).abs() < 0.03 && (f.ymax - 107.019_8).abs() < 0.03,
			"{f:?}"
		);
		assert_eq!(Window::STANDARD.fit([f64::NAN]), Window::STANDARD);
		assert!(near(Window::STANDARD.fit([2.0, 2.0]), [-10.0, 10.0, 1.5, 2.5]));
		assert!(near(
			Window::boxed((3.0, -1.0), (-2.0, 4.0)).unwrap(),
			[-2.0, 3.0, -1.0, 4.0]
		));
		assert_eq!(Window::boxed((1.0, 1.0), (1.0, 5.0)), None);
	}
}
