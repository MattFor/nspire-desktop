//! Lines between the app and `nspire-lua-host`: tab-separated fields, each escaped so that it holds no tab or line
//! break.
//!
//! App to host: `start W H API HANDHELD STATE SOURCE (IMAGE W H)…`, `paint W H`, `ev NAME ARGS…`. The host answers each
//! with any number of the lines below, then `done`:
//!
//! - `op …` ([`DrawOp`]), `print TEXT`, `error TEXT`, `timer MS` (0 stops), `invalidate`;
//! - `call image ID W H STRIDE DATA` (TI's image data, one character a byte), `call drop ID`, `call background RGB`;
//! - `call cursor NAME`, `call clip TEXT`, `call changed`, `call state TEXT` (what `on.save` gave);
//! - `call menu ITEM…` (`bNAME` a tool box, `iNAME` an item, `-` a line), `call menuitem N 0|1`,
//!   `call edit cut|copy|paste 0|1`;
//! - `call monitor NAME 0|1`, `call veto CODE NAME…` (`on.varChange` refused);
//! - `call ed ID WHAT …`: a `D2Editor` (see `prelude.lua`).
//!
//! In between the host may ask the app: `ask NAME ARGS…`, and it waits for one line `answer FIELDS…`:
//! `measure FAMILY STYLE SIZE TEXT` (width and height), `clip`, `recall NAME`, `recallstr NAME`, `store NAME VALUE`
//! (`ok`), `list`, `settings`, `eval TEXT SETTING…` and `evalstr` (`value TEXT` or `error NUMBER`). Values are TI linear
//! text.
//!
//! `ev debug LINE…` sets breakpoints (none: off). At one the host asks `pause LINE CALLERS (GLOBAL TYPE VALUE)…` and
//! the script stands still until `run|into|over LINE…` comes with the breakpoints from then on.

/// Escapes one field.
pub fn escape(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	for c in s.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'\t' => out.push_str("\\t"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			c => out.push(c),
		}
	}
	out
}

/// The fields of one line, unescaped.
pub fn fields(line: &str) -> Vec<String> {
	line.split('\t').map(unescape).collect()
}

fn unescape(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	let mut chars = s.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('t') => out.push('\t'),
			Some('n') => out.push('\n'),
			Some('r') => out.push('\r'),
			Some(c) => out.push(c),
			None => {}
		}
	}
	out
}

/// One line of escaped fields.
pub fn line<S: AsRef<str>>(parts: &[S]) -> String {
	let mut out = parts.iter().map(|p| escape(p.as_ref())).collect::<Vec<_>>().join("\t");
	out.push('\n');
	out
}

/// A drawing call recorded in `on.paint`, in page pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp {
	/// `gc:setColorRGB`.
	Color(u8, u8, u8),
	/// `gc:setAlpha`.
	Alpha(u8),
	/// `gc:setFont`: serif family, bold, italic, size in points.
	Font {
		/// `serif` rather than `sansserif`.
		serif: bool,
		/// Style holds `b`.
		bold: bool,
		/// Style holds `i`.
		italic: bool,
		/// Size in points.
		size: f64,
	},
	/// `gc:setPen`: line width in pixels and TI's word for the line (`smooth`, `dotted`, `dashed`).
	Pen {
		/// 1 thin, 3 medium, 5 thick.
		width: f64,
		/// TI's word.
		style: String,
	},
	/// `gc:drawString` at `x, y` with the vertical alignment (`top`, `middle`, `bottom`, `baseline`).
	Text {
		/// The text.
		text: String,
		/// Left edge.
		x: f64,
		/// Position of the aligned edge.
		y: f64,
		/// TI's vertical alignment word.
		align: String,
	},
	/// `gc:drawRect` or `gc:fillRect`.
	Rect {
		/// Left.
		x: f64,
		/// Top.
		y: f64,
		/// Width.
		w: f64,
		/// Height.
		h: f64,
		/// Filled.
		fill: bool,
	},
	/// `gc:drawLine`.
	Line(f64, f64, f64, f64),
	/// `gc:drawPolyLine` or `gc:fillPolygon`.
	Poly {
		/// Corner points.
		points: Vec<(f64, f64)>,
		/// Filled.
		fill: bool,
	},
	/// `gc:drawArc` or `gc:fillArc`: the box, start angle and sweep in degrees.
	Arc {
		/// Box left, top, width, height.
		rect: [f64; 4],
		/// Start angle, degrees counter-clockwise from 3 o'clock.
		start: f64,
		/// Sweep in degrees.
		sweep: f64,
		/// Filled (a pie).
		fill: bool,
	},
	/// `gc:drawImage`.
	Image {
		/// The `image` call's number, or a negative one for a resource.
		id: i64,
		/// Where its middle goes.
		at: (f64, f64),
		/// `[a, b, c, d]`: a point (x, y) from its middle shows at (a x + b y, c x + d y).
		matrix: [f64; 4],
	},
	/// `gc:clipRect`: TI's word (`set`, `reset`, `intersect`, `null`) and the rectangle.
	Clip {
		/// TI's word.
		what: String,
		/// Left, top, width, height.
		rect: [f64; 4],
	},
}

impl DrawOp {
	/// An op from the fields after `op`; `None` for a malformed one.
	pub fn decode(f: &[String]) -> Option<DrawOp> {
		let num = |i: usize| f.get(i)?.parse::<f64>().ok().filter(|v| v.is_finite());
		let four = |i: usize| Some([num(i)?, num(i + 1)?, num(i + 2)?, num(i + 3)?]);
		let byte = |i: usize| f.get(i)?.parse::<u8>().ok();
		Some(match f.first()?.as_str() {
			"color" => DrawOp::Color(byte(1)?, byte(2)?, byte(3)?),
			"alpha" => DrawOp::Alpha(byte(1)?),
			"font" => DrawOp::Font {
				serif: f.get(1)? == "serif",
				bold: f.get(2)?.contains('b'),
				italic: f.get(2)?.contains('i'),
				size: num(3)?,
			},
			"pen" => DrawOp::Pen {
				width: num(1)?,
				style: f.get(2)?.clone(),
			},
			"text" => DrawOp::Text {
				text: f.get(1)?.clone(),
				x: num(2)?,
				y: num(3)?,
				align: f.get(4)?.clone(),
			},
			k @ ("rect" | "fillrect") => DrawOp::Rect {
				x: num(1)?,
				y: num(2)?,
				w: num(3)?,
				h: num(4)?,
				fill: k == "fillrect",
			},
			"line" => DrawOp::Line(num(1)?, num(2)?, num(3)?, num(4)?),
			k @ ("poly" | "fillpoly") => DrawOp::Poly {
				points: (1..f.len())
					.step_by(2)
					.map(|i| Some((num(i)?, num(i + 1)?)))
					.collect::<Option<_>>()?,
				fill: k == "fillpoly",
			},
			k @ ("arc" | "fillarc") => DrawOp::Arc {
				rect: four(1)?,
				start: num(5)?,
				sweep: num(6)?,
				fill: k == "fillarc",
			},
			"image" => DrawOp::Image {
				id: f.get(1)?.parse().ok()?,
				at: (num(2)?, num(3)?),
				matrix: four(4)?,
			},
			"clip" => DrawOp::Clip {
				what: f.get(1)?.clone(),
				rect: four(2)?,
			},
			_ => return None,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_line_keeps_every_character() {
		let l = line(&["print", "a\tb\nc\\d"]);
		assert_eq!(l.matches(['\t', '\n']).count(), 2);
		assert_eq!(fields(l.trim_end_matches('\n')), ["print", "a\tb\nc\\d"]);
	}

	#[test]
	fn a_malformed_call_is_no_drawing() {
		let op = |s: &str| DrawOp::decode(&s.split(' ').map(str::to_owned).collect::<Vec<_>>());
		assert_eq!(op("color 1 2 3"), Some(DrawOp::Color(1, 2, 3)));
		assert_eq!(
			op("poly 0 0 3 4"),
			Some(DrawOp::Poly {
				points: vec![(0.0, 0.0), (3.0, 4.0)],
				fill: false
			})
		);
		for bad in [
			"poly 1",
			"color 300 0 0",
			"line 1 2 3 inf",
			"image 1 0 0 nan 0 0 1",
			"unknown",
		] {
			assert_eq!(op(bad), None, "{bad}");
		}
	}
}
