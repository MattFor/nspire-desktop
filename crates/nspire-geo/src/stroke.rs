//! A stroke drawn by hand, read as the object it stands for (Actions ▸ MathDraw).

use crate::Pt;

/// What a stroke stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Stroke {
	/// A straight stroke from one point to another.
	Line(Pt, Pt),
	/// A closed round stroke about as wide as high.
	Circle {
		/// Its middle.
		centre: Pt,
		/// The mean distance from it.
		radius: f64,
	},
	/// A longer closed round stroke: its middle and the ends of the long and the short half axis.
	Ellipse([Pt; 3]),
	/// A closed stroke with three corners.
	Triangle([Pt; 3]),
	/// Four right corners: the corners in order.
	Rectangle([Pt; 4]),
	/// Four right corners, all sides about as long: the middle and one corner.
	Square(Pt, Pt),
	/// An open curve: its start, its middle and its end.
	Arc([Pt; 3]),
	/// Left and right over what is to go: the lowest and the highest corner of the box.
	Erase(Pt, Pt),
}

/// Points a stroke is read at, the same distance apart: how fast the hand moved does not matter.
const SAMPLES: usize = 96;

/// Reads the points of a stroke; `None` when it has no length or stands for nothing.
pub fn read_stroke(points: &[Pt]) -> Option<Stroke> {
	let p = spread(points)?;
	let (first, last) = (p[0], p[SAMPLES - 1]);
	let total: f64 = p.windows(2).map(|w| w[0].dist(w[1])).sum();
	let chord = first.dist(last);
	let bend = p.iter().map(|&q| off_line(q, first, last)).fold(0.0, f64::max);
	if chord > 0.9 * total && bend < 0.08 * chord {
		return Some(Stroke::Line(first, last));
	}
	let lo = p.iter().fold(first, |a, q| Pt::new(a.x.min(q.x), a.y.min(q.y)));
	let hi = p.iter().fold(first, |a, q| Pt::new(a.x.max(q.x), a.y.max(q.y)));
	if turns(&p, 0.25 * (hi.x - lo.x)) >= 3 && hi.x - lo.x > hi.y - lo.y {
		return Some(Stroke::Erase(lo, hi));
	}
	if chord > 0.15 * total {
		return Some(Stroke::Arc([first, p[SAMPLES / 2], last]));
	}
	let round = ellipse(&p)?;
	let [centre, long, short] = round;
	let corners = corners(&p, centre, 0.14 * centre.dist(short));
	match *corners.as_slice() {
		[a, b, c] => return Some(Stroke::Triangle([a, b, c])),
		[a, b, c, d] => {
			if let Some(r) = rectangle([a, b, c, d]) {
				return Some(r);
			}
		}
		_ => {}
	}
	if centre.dist(long) > 1.25 * centre.dist(short) {
		return Some(Stroke::Ellipse(round));
	}
	let radius = p.iter().map(|q| q.dist(centre)).sum::<f64>() / p.len() as f64;
	Some(Stroke::Circle { centre, radius })
}

/// The stroke at [`SAMPLES`] points, the same distance apart.
fn spread(points: &[Pt]) -> Option<Vec<Pt>> {
	let mut ends = vec![0.0];
	for w in points.windows(2) {
		ends.push(ends[ends.len() - 1] + w[0].dist(w[1]));
	}
	let total = *ends.last()?;
	if !(total.is_finite() && total > 0.0) {
		return None;
	}
	let mut i = 0;
	let at = |s: usize| {
		let want = total * s as f64 / (SAMPLES - 1) as f64;
		while i + 2 < points.len() && ends[i + 1] < want {
			i += 1;
		}
		let part = ends[i + 1] - ends[i];
		let t = if part > 0.0 {
			((want - ends[i]) / part).min(1.0)
		} else {
			0.0
		};
		points[i] + (points[i + 1] - points[i]) * t
	};
	Some((0..SAMPLES).map(at).collect())
}

/// How far `q` is from the line through `a` and `b`, or from `a` when they are one point.
fn off_line(q: Pt, a: Pt, b: Pt) -> f64 {
	(b - a).unit().map_or(q.dist(a), |u| u.cross(q - a).abs())
}

/// How often the stroke turns back between left and right by more than `least`.
fn turns(p: &[Pt], least: f64) -> usize {
	let (mut edge, mut way, mut count) = (p[0].x, 0.0_f64, 0);
	for q in p {
		let d = q.x - edge;
		if way == 0.0 {
			if d.abs() > least {
				(edge, way) = (q.x, d.signum());
			}
		} else if d * way >= 0.0 {
			edge = q.x;
		} else if d.abs() > least {
			(edge, way) = (q.x, -way);
			count += 1;
		}
	}
	count
}

/// The middle and the half axes' ends of the ellipse nearest a closed stroke, the longer axis first.
fn ellipse(p: &[Pt]) -> Option<[Pt; 3]> {
	let n = p.len() as f64;
	let centre = p.iter().fold(Pt::new(0.0, 0.0), |a, &q| a + q) * (1.0 / n);
	let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
	for &q in p {
		let d = q - centre;
		xx += d.x * d.x;
		xy += d.x * d.y;
		yy += d.y * d.y;
	}
	// The direction the points spread most in.
	let turn = 0.5 * (2.0 * xy).atan2(xx - yy);
	let along = Pt::new(turn.cos(), turn.sin());
	let reach = |u: Pt| {
		let (lo, hi) = p
			.iter()
			.map(|&q| u.dot(q - centre))
			.fold((0.0, 0.0), |(lo, hi): (f64, f64), d| (lo.min(d), hi.max(d)));
		(lo, hi)
	};
	let ((l0, l1), (s0, s1)) = (reach(along), reach(along.perp()));
	let (long, short) = ((l1 - l0) / 2.0, (s1 - s0) / 2.0);
	let middle = centre + along * ((l0 + l1) / 2.0) + along.perp() * ((s0 + s1) / 2.0);
	(short > 0.0).then(|| [middle, middle + along * long, middle + along.perp() * short])
}

/// The corners of a closed stroke: the fewest of its points whose polygon stays within `eps` of it.
fn corners(p: &[Pt], centre: Pt, eps: f64) -> Vec<Pt> {
	let far = |from: Pt, of: &[Pt]| {
		let d = |i: &usize| of[*i].dist(from);
		(0..of.len()).max_by(|a, b| d(a).total_cmp(&d(b))).unwrap_or(0)
	};
	let start = far(centre, p);
	let mut ring: Vec<Pt> = p[start..].iter().chain(&p[..=start]).copied().collect();
	ring.dedup();
	let half = far(ring[0], &ring);
	let mut out = vec![ring[0]];
	split(&ring[..=half], eps, &mut out);
	split(&ring[half..], eps, &mut out);
	out.pop();
	// The two points the search began at need not be corners.
	loop {
		let n = out.len();
		let flat = (0..n).find(|&i| n > 3 && off_line(out[i], out[(i + n - 1) % n], out[(i + 1) % n]) < eps);
		match flat {
			Some(i) => out.remove(i),
			None => return out,
		};
	}
}

/// Adds the corners of an open part after its first point, its last point among them.
fn split(part: &[Pt], eps: f64, out: &mut Vec<Pt>) {
	let (Some(&a), Some(&b)) = (part.first(), part.last()) else {
		return;
	};
	let d = |i: &usize| off_line(part[*i], a, b);
	match (1..part.len().saturating_sub(1)).max_by(|i, j| d(i).total_cmp(&d(j))) {
		Some(i) if d(&i) > eps => {
			split(&part[..=i], eps, out);
			split(&part[i..], eps, out);
		}
		_ => out.push(b),
	}
}

/// Four corners as a rectangle or a square, when each is within 20° of a right angle.
fn rectangle(c: [Pt; 4]) -> Option<Stroke> {
	let side = |i: usize| c[(i + 1) % 4] - c[i % 4];
	let right = |i: usize| {
		let (u, v) = (side(i), side(i + 1));
		u.dot(v).abs() < 20_f64.to_radians().sin() * u.len() * v.len()
	};
	if !(0..4).all(right) {
		return None;
	}
	let centre = (c[0] + c[1] + c[2] + c[3]) * 0.25;
	let along = (side(0) - side(2)).unit()?;
	let (long, high) = ((side(0) - side(2)).len() / 4.0, (side(1) - side(3)).len() / 4.0);
	let up = along.perp() * along.perp().dot(side(1)).signum();
	if long.max(high) < 1.2 * long.min(high) {
		let half = (long + high) / 2.0;
		return Some(Stroke::Square(centre, centre - along * half - up * half));
	}
	let (u, v) = (along * long, up * high);
	Some(Stroke::Rectangle([
		centre - u - v,
		centre + u - v,
		centre + u + v,
		centre - u + v,
	]))
}

/// `[a, b, c]` of the parabola `y = ax² + bx + c` nearest an open stroke, when it is one: a single bow from left to
/// right, or back.
pub fn parabola_of(points: &[Pt]) -> Option<[f64; 3]> {
	let p = spread(points)?;
	let way = (p[SAMPLES - 1].x - p[0].x).signum();
	if p.windows(2).any(|w| (w[1].x - w[0].x) * way < 0.0) {
		return None;
	}
	let mid = (p[0].x + p[SAMPLES - 1].x) / 2.0;
	// Least squares about the middle, where the odd sums are small.
	let mut m = [[0.0; 4]; 3];
	for q in &p {
		let x = q.x - mid;
		let row = [x * x, x, 1.0, q.y];
		for i in 0..3 {
			for j in 0..4 {
				m[i][j] += row[i] * row[j];
			}
		}
	}
	for i in 0..3 {
		let pivot = (i..3).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
		m.swap(i, pivot);
		if m[i][i].abs() < 1e-12 {
			return None;
		}
		for r in 0..3 {
			if r != i {
				let f = m[r][i] / m[i][i];
				for j in i..4 {
					m[r][j] -= f * m[i][j];
				}
			}
		}
	}
	let [a, b, c] = [m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]];
	let (lo, hi) = p
		.iter()
		.fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.y), hi.max(q.y)));
	let near = |q: &Pt| {
		let x = q.x - mid;
		((a * x + b) * x + c - q.y).abs() < 0.08 * (hi - lo)
	};
	// The vertex lies on the stroke, or it is only a bent line.
	let inside = a != 0.0 && (b / (2.0 * a)).abs() < (p[SAMPLES - 1].x - p[0].x).abs() / 2.0;
	(inside && p.iter().all(near)).then_some([a, b - 2.0 * a * mid, (a * mid - b) * mid + c])
}
