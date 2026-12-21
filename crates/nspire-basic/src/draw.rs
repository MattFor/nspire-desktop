//! The drawing commands of a program (`DrawLine`, `SetWindow`, …): their arguments checked as TI does and turned
//! into pixels of the 318 × 212 screen, for [`crate::Io::draw`].

use crate::error;
use nspire_cas::CasError;
use nspire_math::MathNode;

const WIDTH: f64 = 318.0;
const HEIGHT: f64 = 212.0;

/// A point of the screen (x to the right, y down), or a width and a height.
pub type Point = (i32, i32);

/// One drawing command, in pixels from the top left corner; what lies off the screen is not shown. The last field of
/// a shape says whether it is filled.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
	/// `DrawLine`: both end points.
	Line(Point, Point),
	/// `DrawRect`, `FillRect`: the top left corner and the size.
	Rect(Point, Point, bool),
	/// `DrawCircle`, `FillCircle` without `SetWindow` (with it: an [`Draw::Arc`]): the centre and the radius.
	Circle(Point, i32, bool),
	/// `DrawArc`, `FillArc`: corner and size of the ellipse's box, then the start angle and the arc angle in degrees,
	/// anticlockwise from 3 o'clock.
	Arc(Point, Point, (i32, i32), bool),
	/// `DrawPoly` (its ends are not joined), `FillPoly`.
	Poly(Vec<Point>, bool),
	/// `DrawText`: the bottom left corner and the values, as `Disp` gets them; TI puts nothing between them.
	Text(Point, Vec<MathNode>),
	/// `PlotXY`: the centre and TI's shape number, 1 to 13.
	Plot(Point, u8),
	/// `Clear`: the whole screen, or the part with this corner and size.
	Clear(Option<(Point, Point)>),
	/// `SetColor`: red, green, blue.
	Color(u8, u8, u8),
	/// `SetPen`: thickness (1 thin to 3 thick) and style (1 smooth, 2 dotted, 3 dashed).
	Pen(u8, u8),
	/// `SetWindow`: nothing to draw; the points that follow are mapped already.
	Window,
	/// `UseBuffer`: what comes is shown at the next `PaintBuffer`.
	UseBuffer,
	/// `PaintBuffer`: shows what the buffer holds.
	PaintBuffer,
}

/// The fewest and the most arguments of a drawing command, by its lowercase name; `None` for any other word.
pub(crate) fn arity(word: &str) -> Option<(usize, usize)> {
	Some(match word {
		"drawline" | "drawrect" | "fillrect" | "setwindow" => (4, 4),
		"drawcircle" | "fillcircle" | "plotxy" | "setcolor" => (3, 3),
		"drawarc" | "fillarc" => (6, 6),
		"drawpoly" | "fillpoly" => (2, usize::MAX),
		"drawtext" => (3, usize::MAX),
		"setpen" => (2, 2),
		"clear" => (0, usize::MAX),
		"usebuffer" | "paintbuffer" => (0, 0),
		_ => return None,
	})
}

/// `SetWindow`: the coordinates of the screen's edges, y up. Without it, x and y are pixels from the top left.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Window {
	x: (f64, f64),
	y: (f64, f64),
}

fn pixel(v: f64) -> Result<i32, CasError> {
	let v = v.round();
	if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&v) {
		Ok(v as i32)
	} else {
		Err(error::DRAW_RANGE)
	}
}

/// A whole number from `low` to `high`.
fn within(v: f64, low: u8, high: u8, e: CasError) -> Result<u8, CasError> {
	let v = v.round();
	if (f64::from(low)..=f64::from(high)).contains(&v) {
		Ok(v as u8)
	} else {
		Err(e)
	}
}

fn point(window: Option<Window>, x: f64, y: f64) -> Result<Point, CasError> {
	let (x, y) = match window {
		Some(w) => (
			(x - w.x.0) * WIDTH / (w.x.1 - w.x.0),
			(w.y.1 - y) * HEIGHT / (w.y.1 - w.y.0),
		),
		None => (x, y),
	};
	Ok((pixel(x)?, pixel(y)?))
}

/// The top left corner and the size of a box; `y` is its bottom edge under `SetWindow`.
fn area(window: Option<Window>, a: &[f64]) -> Result<(Point, Point), CasError> {
	let (x, y, w, h) = (a[0], a[1], a[2], a[3]);
	if w < 0.0 || h < 0.0 {
		return Err(error::DRAW_SIZE);
	}
	let (from, to) = (point(window, x, y)?, point(window, x + w, y + h)?);
	Ok((
		(from.0.min(to.0), from.1.min(to.1)),
		(from.0.abs_diff(to.0) as i32, from.1.abs_diff(to.1) as i32),
	))
}

/// The command `word` with its numbers `a` (as many as [`arity`] says). `SetWindow` changes `window`; `DrawText`
/// and the polygons have functions of their own.
pub(crate) fn command(word: &str, a: &[f64], window: &mut Option<Window>) -> Result<Draw, CasError> {
	Ok(match word {
		"drawline" => Draw::Line(point(*window, a[0], a[1])?, point(*window, a[2], a[3])?),
		"drawrect" | "fillrect" => {
			let (at, size) = area(*window, a)?;
			Draw::Rect(at, size, word == "fillrect")
		}
		"drawcircle" | "fillcircle" => {
			if a[2] < 0.0 {
				return Err(error::DRAW_RADIUS);
			}
			let fill = word == "fillcircle";
			let at = point(*window, a[0], a[1])?;
			let radius = |high: f64, (low, top): (f64, f64)| pixel(a[2] * high / (top - low));
			match *window {
				None => Draw::Circle(at, pixel(a[2])?, fill),
				// Each axis has its own scale: an ellipse.
				Some(w) => {
					let (rx, ry) = (radius(WIDTH, w.x)?, radius(HEIGHT, w.y)?);
					let corner = (at.0.saturating_sub(rx), at.1.saturating_sub(ry));
					let size = (rx.saturating_mul(2), ry.saturating_mul(2));
					Draw::Arc(corner, size, (0, 360), fill)
				}
			}
		}
		"drawarc" | "fillarc" => {
			let (at, size) = area(*window, a)?;
			Draw::Arc(at, size, (pixel(a[4])?, pixel(a[5])?), word == "fillarc")
		}
		"plotxy" => {
			let shape = within(a[2], 1, 13, error::DRAW_SHAPE)?;
			Draw::Plot(point(*window, a[0], a[1])?, shape)
		}
		"clear" if a.is_empty() => Draw::Clear(None),
		"clear" if a.len() == 4 => Draw::Clear(Some(area(*window, a)?)),
		"clear" => return Err(error::DRAW_CLEAR),
		"setcolor" => {
			let c = |i: usize| within(a[i], 0, 255, error::DRAW_COLOR);
			Draw::Color(c(0)?, c(1)?, c(2)?)
		}
		"setpen" => Draw::Pen(
			within(a[0], 1, 3, error::DRAW_THICKNESS)?,
			within(a[1], 1, 3, error::DRAW_STYLE)?,
		),
		"setwindow" => {
			*window = if a.iter().all(|v| *v == 0.0) {
				None
			} else if a[0] < a[1] && a[2] < a[3] {
				Some(Window {
					x: (a[0], a[1]),
					y: (a[2], a[3]),
				})
			} else {
				return Err(error::DRAW_WINDOW);
			};
			Draw::Window
		}
		"usebuffer" => Draw::UseBuffer,
		_ => Draw::PaintBuffer,
	})
}

pub(crate) fn text(a: &[f64], values: Vec<MathNode>, window: Option<Window>) -> Result<Draw, CasError> {
	Ok(Draw::Text(point(window, a[0], a[1])?, values))
}

pub(crate) fn poly(word: &str, xs: &[f64], ys: &[f64], window: Option<Window>) -> Result<Draw, CasError> {
	if xs.len() != ys.len() {
		return Err(error::DRAW_POINTS);
	}
	let points: Result<_, _> = xs.iter().zip(ys).map(|(x, y)| point(window, *x, *y)).collect();
	Ok(Draw::Poly(points?, word == "fillpoly"))
}
