//! Lines between the app and `nspire-lua-host`: tab-separated fields, each escaped so that it holds no tab or line
//! break.
//!
//! App to host: `start W H SOURCE`, `paint W H`, `ev NAME ARGS…`. The host answers each with any number of `op …`,
//! `print TEXT`, `error TEXT`, `timer MS` (0 stops) and `invalidate` lines, then `done`. In between it may ask the
//! app: `ask NAME ARGS…`, and it waits for one line `answer FIELDS…`. `ask measure FAMILY STYLE SIZE TEXT` answers
//! the text's width and height.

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
	/// `gc:setPen`: line width in pixels and whether it is dotted or dashed.
	Pen {
		/// 1 thin, 2 medium, 3 thick.
		width: f64,
		/// `dotted` or `dashed`.
		broken: bool,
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
}

impl DrawOp {
	/// The `op` line fields after `op`.
	pub fn encode(&self) -> Vec<String> {
		let n = |v: f64| v.to_string();
		match self {
			DrawOp::Color(r, g, b) => vec!["color".into(), r.to_string(), g.to_string(), b.to_string()],
			DrawOp::Font {
				serif,
				bold,
				italic,
				size,
			} => {
				let style = format!("{}{}", if *bold { "b" } else { "" }, if *italic { "i" } else { "" });
				vec![
					"font".into(),
					if *serif { "serif" } else { "sansserif" }.into(),
					style,
					n(*size),
				]
			}
			DrawOp::Pen { width, broken } => vec!["pen".into(), n(*width), u8::from(*broken).to_string()],
			DrawOp::Text { text, x, y, align } => vec!["text".into(), text.clone(), n(*x), n(*y), align.clone()],
			DrawOp::Rect { x, y, w, h, fill } => {
				vec![
					if *fill { "fillrect" } else { "rect" }.into(),
					n(*x),
					n(*y),
					n(*w),
					n(*h),
				]
			}
			DrawOp::Line(a, b, c, d) => vec!["line".into(), n(*a), n(*b), n(*c), n(*d)],
			DrawOp::Poly { points, fill } => {
				let mut v = vec![if *fill { "fillpoly" } else { "poly" }.into()];
				v.extend(points.iter().flat_map(|(x, y)| [n(*x), n(*y)]));
				v
			}
			DrawOp::Arc {
				rect,
				start,
				sweep,
				fill,
			} => {
				let mut v = vec![if *fill { "fillarc" } else { "arc" }.into()];
				v.extend(rect.iter().map(|x| n(*x)));
				v.extend([n(*start), n(*sweep)]);
				v
			}
		}
	}

	/// An op from the fields after `op`; `None` for a malformed one.
	pub fn decode(f: &[String]) -> Option<DrawOp> {
		let num = |i: usize| f.get(i)?.parse::<f64>().ok().filter(|v| v.is_finite());
		let byte = |i: usize| f.get(i)?.parse::<u8>().ok();
		Some(match f.first()?.as_str() {
			"color" => DrawOp::Color(byte(1)?, byte(2)?, byte(3)?),
			"font" => DrawOp::Font {
				serif: f.get(1)? == "serif",
				bold: f.get(2)?.contains('b'),
				italic: f.get(2)?.contains('i'),
				size: num(3)?,
			},
			"pen" => DrawOp::Pen {
				width: num(1)?,
				broken: f.get(2)? == "1",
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
				rect: [num(1)?, num(2)?, num(3)?, num(4)?],
				start: num(5)?,
				sweep: num(6)?,
				fill: k == "fillarc",
			},
			_ => return None,
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn fields_and_ops_round_trip() {
		let l = line(&["print", "a\tb\nc\\d"]);
		assert_eq!(fields(l.trim_end_matches('\n')), ["print", "a\tb\nc\\d"]);
		for op in [
			DrawOp::Color(1, 2, 3),
			DrawOp::Font {
				serif: false,
				bold: true,
				italic: false,
				size: 12.0,
			},
			DrawOp::Text {
				text: "0:00\t1".into(),
				x: 1.5,
				y: 2.0,
				align: "top".into(),
			},
			DrawOp::Poly {
				points: vec![(0.0, 0.0), (3.0, 4.0)],
				fill: true,
			},
			DrawOp::Arc {
				rect: [0.0, 0.0, 10.0, 10.0],
				start: 0.0,
				sweep: 90.0,
				fill: false,
			},
		] {
			let l = line(&op.encode());
			assert_eq!(DrawOp::decode(&fields(l.trim_end_matches('\n'))), Some(op));
		}
		assert_eq!(DrawOp::decode(&["poly".into(), "1".into()]), None);
		assert_eq!(
			DrawOp::decode(&["color".into(), "300".into(), "0".into(), "0".into()]),
			None
		);
	}
}
