//! The Python drawing screen: what `ti_draw`, `ti_image` and `ti_plotlib` put on the handheld's display.
//!
//! The interpreter sends [`DrawOp`]s in screen pixels (top-left origin, y down; `set_window` is resolved in
//! Python). A [`Canvas`] applies them and keeps the list of [`Shape`]s currently visible, with colour and pen
//! resolved, so the GTK view can paint them with Cairo and tests can inspect them headless.

use std::sync::Arc;

use crate::Value;

/// Width of the Python screen in pixels, as `ti_draw.get_screen_dim()` reports it.
pub const SCREEN_WIDTH: u32 = 318;
/// Height of the Python screen in pixels (the handheld's 240 minus its 28-pixel title bar).
pub const SCREEN_HEIGHT: u32 = 212;
/// Most characters of a `draw_text` kept, some fifteen screen widths: painting stays fast and memory bounded.
const MAX_TEXT: usize = 1024;

/// A 24-bit colour, as `set_color(r, g, b)` takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
	/// Red, 0-255.
	pub r: u8,
	/// Green, 0-255.
	pub g: u8,
	/// Blue, 0-255.
	pub b: u8,
}

impl Rgb {
	/// The default drawing colour.
	pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
	/// The screen background; `clear()` paints it.
	pub const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };
}

/// Line thickness of `set_pen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenSize {
	/// `"thin"`, 1 pixel (the default).
	Thin,
	/// `"medium"`, 2 pixels.
	Medium,
	/// `"thick"`, 3 pixels.
	Thick,
}

impl PenSize {
	/// Stroke width in pixels.
	pub fn pixels(self) -> u32 {
		match self {
			PenSize::Thin => 1,
			PenSize::Medium => 2,
			PenSize::Thick => 3,
		}
	}
}

/// Line style of `set_pen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PenStyle {
	/// `"solid"` (the default).
	Solid,
	/// `"dotted"`.
	Dotted,
	/// `"dashed"`.
	Dashed,
}

/// One drawing operation, in screen pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp {
	/// `draw_line`.
	Line {
		/// Start x.
		x1: i32,
		/// Start y.
		y1: i32,
		/// End x.
		x2: i32,
		/// End y.
		y2: i32,
	},
	/// `draw_rect`: outline with the top-left corner at (x, y).
	Rect {
		/// Left.
		x: i32,
		/// Top.
		y: i32,
		/// Width.
		w: i32,
		/// Height.
		h: i32,
	},
	/// `fill_rect`, and the background rectangle of a partial `clear`.
	FillRect {
		/// Left.
		x: i32,
		/// Top.
		y: i32,
		/// Width.
		w: i32,
		/// Height.
		h: i32,
	},
	/// `draw_circle` around (x, y).
	Circle {
		/// Centre x.
		x: i32,
		/// Centre y.
		y: i32,
		/// Radius.
		r: i32,
	},
	/// `fill_circle`.
	FillCircle {
		/// Centre x.
		x: i32,
		/// Centre y.
		y: i32,
		/// Radius.
		r: i32,
	},
	/// `draw_arc`: part of the ellipse in the box, from `start` degrees through `span` degrees.
	Arc {
		/// Box left.
		x: i32,
		/// Box top.
		y: i32,
		/// Box width.
		w: i32,
		/// Box height.
		h: i32,
		/// Start angle in degrees.
		start: f64,
		/// Arc angle in degrees.
		span: f64,
	},
	/// `fill_arc`.
	FillArc {
		/// Box left.
		x: i32,
		/// Box top.
		y: i32,
		/// Box width.
		w: i32,
		/// Box height.
		h: i32,
		/// Start angle in degrees.
		start: f64,
		/// Arc angle in degrees.
		span: f64,
	},
	/// `draw_poly`: closed outline through the points.
	Poly(Vec<(i32, i32)>),
	/// `fill_poly`.
	FillPoly(Vec<(i32, i32)>),
	/// `draw_text` with its anchor at (x, y), the text's baseline-left corner.
	Text {
		/// Anchor x.
		x: i32,
		/// Anchor y (baseline).
		y: i32,
		/// The text.
		text: String,
	},
	/// `plot_xy`: TI symbol number 1-13 centred on (x, y).
	PlotXY {
		/// Centre x.
		x: i32,
		/// Centre y.
		y: i32,
		/// Symbol 1-13.
		shape: u8,
	},
	/// `clear()` (whole screen) or `clear(x, y, w, h)` / `clear_rect`.
	Clear(Option<(i32, i32, i32, i32)>),
	/// `set_color`.
	SetColor(Rgb),
	/// `set_pen`.
	SetPen(PenSize, PenStyle),
	/// `use_buffer()`: later drawing goes off-screen until `paint_buffer()`.
	UseBuffer,
	/// `paint_buffer()`: show the off-screen buffer.
	PaintBuffer,
	/// `image.show_image(x, y)`: RGB rows, three bytes per pixel.
	Image {
		/// Left.
		x: i32,
		/// Top.
		y: i32,
		/// Width in pixels.
		width: u32,
		/// Height in pixels.
		height: u32,
		/// `width * height * 3` bytes.
		rgb: Arc<[u8]>,
	},
}

impl DrawOp {
	/// Decodes `('d', op, *args)` minus the leading tag.
	pub(crate) fn from_wire(args: &[Value]) -> Option<DrawOp> {
		let (op, a) = args.split_first()?;
		let int = |i: usize| match a.get(i)? {
			Value::Int(v) => i32::try_from(*v).ok(),
			_ => None,
		};
		// NaN or infinite angles put Cairo in an error state that ends the painting of the whole screen.
		let float = |i: usize| match a.get(i)? {
			Value::Int(v) => Some(*v as f64),
			Value::Float(v) => Some(*v).filter(|v| v.is_finite()),
			_ => None,
		};
		let points = || -> Option<Vec<(i32, i32)>> {
			match (a.first()?, a.get(1)?) {
				(Value::List(xs), Value::List(ys)) if xs.len() == ys.len() => xs
					.iter()
					.zip(ys)
					.map(|(x, y)| match (x, y) {
						(Value::Int(x), Value::Int(y)) => Some((i32::try_from(*x).ok()?, i32::try_from(*y).ok()?)),
						_ => None,
					})
					.collect(),
				_ => None,
			}
		};
		let Value::Str(op) = op else { return None };
		Some(match op.as_str() {
			"line" => DrawOp::Line {
				x1: int(0)?,
				y1: int(1)?,
				x2: int(2)?,
				y2: int(3)?,
			},
			"rect" => DrawOp::Rect {
				x: int(0)?,
				y: int(1)?,
				w: int(2)?,
				h: int(3)?,
			},
			"frect" => DrawOp::FillRect {
				x: int(0)?,
				y: int(1)?,
				w: int(2)?,
				h: int(3)?,
			},
			"circle" => DrawOp::Circle {
				x: int(0)?,
				y: int(1)?,
				r: int(2)?,
			},
			"fcircle" => DrawOp::FillCircle {
				x: int(0)?,
				y: int(1)?,
				r: int(2)?,
			},
			"arc" => DrawOp::Arc {
				x: int(0)?,
				y: int(1)?,
				w: int(2)?,
				h: int(3)?,
				start: float(4)?,
				span: float(5)?,
			},
			"farc" => DrawOp::FillArc {
				x: int(0)?,
				y: int(1)?,
				w: int(2)?,
				h: int(3)?,
				start: float(4)?,
				span: float(5)?,
			},
			"poly" => DrawOp::Poly(points()?),
			"fpoly" => DrawOp::FillPoly(points()?),
			"text" => match a.get(2)? {
				Value::Str(text) => DrawOp::Text {
					x: int(0)?,
					y: int(1)?,
					// cairo's show_text panics on a NUL, inside a GTK callback.
					text: text.chars().filter(|&c| c != '\0').take(MAX_TEXT).collect(),
				},
				_ => return None,
			},
			"plot" => DrawOp::PlotXY {
				x: int(0)?,
				y: int(1)?,
				shape: u8::try_from(int(2)?).ok()?,
			},
			"clear" if a.is_empty() => DrawOp::Clear(None),
			"clear" => DrawOp::Clear(Some((int(0)?, int(1)?, int(2)?, int(3)?))),
			"color" => {
				let c = |i| u8::try_from(int(i)?).ok();
				DrawOp::SetColor(Rgb {
					r: c(0)?,
					g: c(1)?,
					b: c(2)?,
				})
			}
			"pen" => DrawOp::SetPen(
				[PenSize::Thin, PenSize::Medium, PenSize::Thick]
					.get(usize::try_from(int(0)?).ok()?)
					.copied()?,
				[PenStyle::Solid, PenStyle::Dotted, PenStyle::Dashed]
					.get(usize::try_from(int(1)?).ok()?)
					.copied()?,
			),
			"buffer" => DrawOp::UseBuffer,
			"paint" => DrawOp::PaintBuffer,
			"image" => {
				let (width, height) = (u32::try_from(int(2)?).ok()?, u32::try_from(int(3)?).ok()?);
				let Value::Str(hex) = a.get(4)? else { return None };
				let rgb = decode_hex(hex)?;
				if rgb.len() != width as usize * height as usize * 3 {
					return None;
				}
				DrawOp::Image {
					x: int(0)?,
					y: int(1)?,
					width,
					height,
					rgb: rgb.into(),
				}
			}
			_ => return None,
		})
	}
}

pub(crate) fn decode_hex(hex: &str) -> Option<Vec<u8>> {
	let digits = hex.as_bytes();
	if !digits.len().is_multiple_of(2) {
		return None;
	}
	digits
		.chunks(2)
		.map(|pair| Some((char::from(pair[0]).to_digit(16)? * 16 + char::from(pair[1]).to_digit(16)?) as u8))
		.collect()
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
	bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A visible drawing: an operation with the colour and pen that were current when it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
	/// One of the drawing variants of [`DrawOp`] (never a state change).
	pub op: DrawOp,
	/// Stroke or fill colour.
	pub color: Rgb,
	/// Pen for outlines and lines.
	pub pen: (PenSize, PenStyle),
}

impl Shape {
	/// About the memory the shape holds, so a screen can be bounded in bytes as well as in shapes.
	pub fn bytes(&self) -> usize {
		size_of::<Shape>()
			+ match &self.op {
				DrawOp::Poly(p) | DrawOp::FillPoly(p) => p.len() * size_of::<(i32, i32)>(),
				DrawOp::Text { text, .. } => text.len(),
				DrawOp::Image { rgb, .. } => rgb.len(),
				_ => 0,
			}
	}
}

/// The Python screen of one session.
#[derive(Clone, Debug)]
pub struct Canvas {
	screen: Vec<Shape>,
	back: Option<Vec<Shape>>,
	color: Rgb,
	pen: (PenSize, PenStyle),
	used: bool,
}

impl Default for Canvas {
	fn default() -> Self {
		Canvas {
			screen: Vec::new(),
			back: None,
			color: Rgb::BLACK,
			pen: (PenSize::Thin, PenStyle::Solid),
			used: false,
		}
	}
}

impl Canvas {
	/// An empty white screen with TI's defaults: black, thin, solid.
	pub fn new() -> Canvas {
		Canvas::default()
	}

	/// Applies a batch from [`crate::Event::Draw`].
	pub fn apply(&mut self, ops: &[DrawOp]) {
		for op in ops {
			self.used = true;
			let target = self.back.as_mut().unwrap_or(&mut self.screen);
			match op {
				DrawOp::SetColor(c) => self.color = *c,
				DrawOp::SetPen(size, style) => self.pen = (*size, *style),
				DrawOp::UseBuffer => {
					if self.back.is_none() {
						self.back = Some(self.screen.clone());
					}
				}
				DrawOp::PaintBuffer => {
					if let Some(back) = &self.back {
						self.screen = back.clone();
					}
				}
				DrawOp::Clear(None) => target.clear(),
				DrawOp::Clear(Some((x, y, w, h))) => target.push(Shape {
					op: DrawOp::FillRect {
						x: *x,
						y: *y,
						w: *w,
						h: *h,
					},
					color: Rgb::WHITE,
					pen: self.pen,
				}),
				op => target.push(Shape {
					op: op.clone(),
					color: self.color,
					pen: self.pen,
				}),
			}
		}
	}

	/// Replaces the shapes of the screen, and of the off-screen buffer, with the one shape `picture` paints them as
	/// once there are more than `limit` or they hold more than `max_bytes`: a program that draws without end holds a
	/// bounded list.
	pub fn compact(&mut self, limit: usize, max_bytes: usize, picture: impl Fn(&[Shape]) -> Option<Shape>) {
		for list in std::iter::once(&mut self.screen).chain(self.back.as_mut()) {
			if (list.len() > limit || list.iter().map(Shape::bytes).sum::<usize>() > max_bytes)
				&& let Some(p) = picture(list)
			{
				*list = vec![p];
			}
		}
	}

	/// What the screen shows now, bottom to top, on a white background.
	pub fn shapes(&self) -> &[Shape] {
		&self.screen
	}

	/// Whether the program drew at all (TI then shows the drawing screen instead of the Shell).
	pub fn is_used(&self) -> bool {
		self.used
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn op(items: Vec<Value>) -> DrawOp {
		DrawOp::from_wire(&items).unwrap()
	}

	#[test]
	fn buffer_hides_drawing_until_painted() {
		let mut c = Canvas::new();
		c.apply(&[
			DrawOp::Line {
				x1: 0,
				y1: 0,
				x2: 1,
				y2: 1,
			},
			DrawOp::UseBuffer,
		]);
		c.apply(&[
			DrawOp::SetColor(Rgb { r: 255, g: 0, b: 0 }),
			DrawOp::FillCircle { x: 5, y: 5, r: 2 },
		]);
		assert_eq!(c.shapes().len(), 1);
		c.apply(&[DrawOp::PaintBuffer]);
		assert_eq!(c.shapes().len(), 2);
		assert_eq!(c.shapes()[1].color, Rgb { r: 255, g: 0, b: 0 });
		c.apply(&[DrawOp::Clear(None)]);
		assert_eq!(c.shapes().len(), 2, "clear in buffer mode only clears the buffer");
		c.apply(&[DrawOp::PaintBuffer]);
		assert!(c.shapes().is_empty());
	}

	#[test]
	fn compacting_replaces_long_lists() {
		let mut c = Canvas::new();
		let dot = DrawOp::FillRect { x: 0, y: 0, w: 1, h: 1 };
		c.apply(&[dot.clone(), dot.clone(), DrawOp::UseBuffer, dot.clone()]);
		let picture = |s: &[Shape]| {
			Some(Shape {
				op: DrawOp::Text {
					x: 0,
					y: 0,
					text: s.len().to_string(),
				},
				color: Rgb::BLACK,
				pen: (PenSize::Thin, PenStyle::Solid),
			})
		};
		c.compact(2, usize::MAX, picture);
		assert_eq!(c.shapes().len(), 2, "within the limit");
		c.compact(1, usize::MAX, picture);
		assert!(matches!(&c.shapes()[0].op, DrawOp::Text { text, .. } if text == "2"));
		c.apply(&[DrawOp::PaintBuffer]);
		assert!(
			matches!(&c.shapes()[0].op, DrawOp::Text { text, .. } if text == "3"),
			"the buffer too"
		);
		// Few shapes that hold much memory (images, long polygons) are flattened too.
		let mut c = Canvas::new();
		let image = DrawOp::Image {
			x: 0,
			y: 0,
			width: 100,
			height: 100,
			rgb: vec![0; 30_000].into(),
		};
		c.apply(&[image.clone(), image]);
		c.compact(10, 50_000, picture);
		assert_eq!(c.shapes().len(), 1);
		assert_eq!(
			DrawOp::from_wire(&[
				"arc".into(),
				0.into(),
				0.into(),
				9.into(),
				9.into(),
				Value::Float(f64::NAN),
				1.into()
			]),
			None
		);
	}

	#[test]
	fn partial_clear_paints_background() {
		let mut c = Canvas::new();
		c.apply(&[DrawOp::Clear(Some((1, 2, 3, 4)))]);
		assert_eq!(
			c.shapes(),
			&[Shape {
				op: DrawOp::FillRect { x: 1, y: 2, w: 3, h: 4 },
				color: Rgb::WHITE,
				pen: (PenSize::Thin, PenStyle::Solid)
			}]
		);
	}

	#[test]
	fn wire_decoding_validates_ranges_and_sizes() {
		assert_eq!(
			op(vec!["color".into(), 1.into(), 2.into(), 3.into()]),
			DrawOp::SetColor(Rgb { r: 1, g: 2, b: 3 })
		);
		assert_eq!(
			DrawOp::from_wire(&["color".into(), 256.into(), 0.into(), 0.into()]),
			None
		);
		assert_eq!(DrawOp::from_wire(&["pen".into(), 3.into(), 0.into()]), None);
		assert_eq!(
			DrawOp::from_wire(&["image".into(), 0.into(), 0.into(), 1.into(), 1.into(), "00ff".into()]),
			None
		);
		assert_eq!(
			op(vec![
				"image".into(),
				0.into(),
				0.into(),
				1.into(),
				1.into(),
				"00ff10".into()
			]),
			DrawOp::Image {
				x: 0,
				y: 0,
				width: 1,
				height: 1,
				rgb: vec![0, 255, 16].into()
			}
		);
		assert_eq!(DrawOp::from_wire(&["nope".into()]), None);
		// Text far wider than the screen is cut, so painting and memory stay bounded.
		let long = op(vec!["text".into(), 0.into(), 10.into(), "x".repeat(100_000).into()]);
		assert!(matches!(long, DrawOp::Text { text, .. } if text.chars().count() == MAX_TEXT));
		// A NUL is dropped (defect row 68): cairo's show_text aborted the app on it.
		let nul = op(vec!["text".into(), 0.into(), 10.into(), "a\0b".into()]);
		assert!(matches!(nul, DrawOp::Text { text, .. } if text == "ab"));
	}

	#[test]
	fn hex_round_trip() {
		let bytes: Vec<u8> = (0..=255).collect();
		assert_eq!(decode_hex(&encode_hex(&bytes)).unwrap(), bytes);
		assert_eq!(decode_hex("0g"), None);
	}
}
