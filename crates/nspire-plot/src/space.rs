//! A 3D graph without widgets: the box and its camera, surfaces cut to the box, and what to paint, far to near.
//!
//! The box lies around the origin; `x` goes right, `y` away and `z` up at the default camera. Equal ranges give a cube
//! of side 1. Screen coordinates are pixels, y growing downwards.

use crate::{end_label, ticks};

type Vec3 = [f64; 3];

fn dot(a: Vec3, b: Vec3) -> f64 {
	a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
	[a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mix(a: Vec3, b: Vec3, t: f64) -> Vec3 {
	std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn unit(a: Vec3) -> Vec3 {
	let l = dot(a, a).sqrt();
	if l > 0.0 { a.map(|v| v / l) } else { [0.0, 0.0, 1.0] }
}

/// The ranges a 3D page shows and the shape of its box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
	/// Lower ends of x, y and z.
	pub min: [f64; 3],
	/// Upper ends of x, y and z.
	pub max: [f64; 3],
	/// Distance between tick marks on each axis.
	pub step: [f64; 3],
	/// Side lengths of the box, relative to each other.
	pub aspect: [f64; 3],
}

impl Space {
	/// TI's box: −5 to 5 on each axis, a mark every 1, a cube.
	pub const STANDARD: Space = Space {
		min: [-5.0; 3],
		max: [5.0; 3],
		step: [1.0; 3],
		aspect: [1.0; 3],
	};

	/// Finite, each minimum below its maximum, with sides that can be drawn.
	pub fn is_valid(&self) -> bool {
		let finite = [self.min, self.max, self.aspect]
			.iter()
			.flatten()
			.all(|v| v.is_finite());
		let diagonal = self.sides().1;
		finite
			&& (0..3).all(|k| self.min[k] < self.max[k] && self.aspect[k] > 0.0)
			&& diagonal > 0.0
			&& diagonal.is_finite()
	}

	/// The box before it is scaled: each range times its part of the aspect ratio, and the diagonal.
	fn sides(&self) -> (Vec3, f64) {
		let sides: Vec3 = std::array::from_fn(|k| (self.max[k] - self.min[k]) * self.aspect[k]);
		(sides, sides[0].hypot(sides[1]).hypot(sides[2]))
	}

	/// The distance between marks that an axis gets by itself: about ten of them, 1, 2 or 5 apart in the last digit.
	pub fn auto_step(&self, axis: usize) -> f64 {
		let tenth = (self.max[axis] - self.min[axis]) / 10.0;
		let digit = 10f64.powf(tenth.log10().floor());
		let step = [1.0, 2.0, 5.0, 10.0]
			.map(|n| n * digit)
			.into_iter()
			.find(|s| *s >= tenth * 0.999);
		step.filter(|s| *s > 0.0 && s.is_finite()).unwrap_or(1.0)
	}

	/// Half the box's sides. As in TI every box has the same diagonal, that of a cube with sides of 1. A box that is
	/// not valid counts as a cube.
	fn half(&self) -> Vec3 {
		if !self.is_valid() {
			return [0.5; 3];
		}
		let (sides, diagonal) = self.sides();
		sides.map(|s| s / diagonal * 3f64.sqrt() / 2.0)
	}

	/// The place in the box of a point in graph units.
	pub fn place(&self, p: [f64; 3]) -> [f64; 3] {
		let half = self.half();
		std::array::from_fn(|k| ((p[k] - self.min[k]) / (self.max[k] - self.min[k]) * 2.0 - 1.0) * half[k])
	}
}

/// Where the box is seen from. Angles are in radians, as TI stores them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
	/// TI's eye θ: the turn about the z axis.
	pub theta: f64,
	/// TI's eye Φ: 180° looks along the xy plane, 90° looks down the z axis.
	pub phi: f64,
	/// From the eye to the middle of the box; a cube has sides of 1.
	pub distance: f64,
	/// Near parts larger; otherwise parallel lines stay parallel.
	pub perspective: bool,
}

/// Distances that Shrink Box and Magnify Box step through.
const DISTANCES: [f64; 27] = [
	1.0, 1.1, 1.32, 1.58, 1.9, 2.28, 2.74, 3.28, 3.94, 4.73, 5.67, 6.81, 8.17, 9.81, 11.77, 14.12, 16.95, 20.34, 24.4,
	29.28, 35.14, 42.17, 50.61, 60.73, 72.87, 87.45, 100.0,
];

impl Camera {
	/// TI's x-y-z Orientation: eye θ 35°, eye Φ 160°.
	pub const STANDARD: Camera = Camera {
		theta: 0.6109,
		phi: 2.7925,
		distance: 1.9,
		perspective: false,
	};

	/// Seen along an axis (0 to 2), the other two across the screen and up it.
	pub fn along(self, axis: usize) -> Camera {
		use std::f64::consts::{FRAC_PI_2, PI};
		let (theta, phi) = [(FRAC_PI_2, PI), (0.0, PI), (0.0, FRAC_PI_2)][axis.min(2)];
		Camera { theta, phi, ..self }
	}

	/// TI's place of the eye: x, z and the reverse of y.
	pub fn eye(&self) -> [f64; 3] {
		let t = self.basis()[2].map(|v| v * self.distance);
		[t[0], t[2], -t[1]]
	}

	/// The number of its distance among those that Shrink Box and Magnify Box step through.
	pub fn step(&self) -> Option<usize> {
		DISTANCES.iter().position(|d| (d - self.distance).abs() < 1e-6)
	}

	/// The camera as TI turns it: right, up and towards the eye, in box directions.
	fn basis(&self) -> [Vec3; 3] {
		let ((st, ct), (sp, cp)) = (self.theta.sin_cos(), self.phi.sin_cos());
		[[ct, st, 0.0], [-st * sp, ct * sp, -cp], [-st * cp, ct * cp, sp]]
	}

	/// The next smaller box (the eye further away).
	pub fn shrink(&mut self) {
		if let Some(d) = DISTANCES.iter().find(|d| **d > self.distance + 1e-6) {
			self.distance = *d;
		}
	}

	/// The next larger box.
	pub fn magnify(&mut self) {
		if let Some(d) = DISTANCES.iter().rev().find(|d| **d < self.distance - 1e-6) {
			self.distance = *d;
		}
	}

	/// How the camera shows the box on an area `width` × `height` pixels.
	pub fn view(&self, width: f64, height: f64) -> View {
		View {
			basis: self.basis(),
			distance: self.distance,
			perspective: self.perspective,
			size: width.min(height),
			// TI keeps room under the box.
			centre: [width / 2.0, height * 0.4],
		}
	}
}

/// A camera on an area of the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
	basis: [Vec3; 3],
	distance: f64,
	perspective: bool,
	size: f64,
	centre: [f64; 2],
}

/// TI's distance from the eye to the picture plane.
const NEAR: f64 = 0.1;

impl View {
	/// The pixel of a place in the box, and its distance from the eye.
	pub fn project(&self, p: [f64; 3]) -> ([f64; 2], f64) {
		let [right, up, towards] = self.basis;
		let depth = self.distance - dot(towards, p);
		// A place behind the eye would come out mirrored.
		let away = if self.perspective {
			depth.max(-NEAR / 2.0)
		} else {
			self.distance
		};
		let scale = self.size / (NEAR + away);
		let at = [
			self.centre[0] + dot(right, p) * scale,
			self.centre[1] - dot(up, p) * scale,
		];
		(at, depth)
	}

	/// From a place in the box towards the eye.
	fn towards(&self, p: Vec3) -> Vec3 {
		let t = self.basis[2];
		if self.perspective {
			unit(sub(t.map(|v| v * self.distance), p))
		} else {
			t
		}
	}
}

/// A grid of points on a surface, in graph units; NaN where the surface is not defined.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
	columns: usize,
	points: Vec<[f64; 3]>,
}

/// `count` values from `from` to `to`, both ends included.
fn spread([from, to]: [f64; 2], count: usize) -> Vec<f64> {
	let last = count.max(2) - 1;
	(0..=last)
		.map(|i| from + (to - from) * i as f64 / last as f64)
		.collect()
}

impl Mesh {
	/// Its points, one row after the other.
	pub fn points(&self) -> &[[f64; 3]] {
		&self.points
	}

	/// A surface over two parameters with `columns` × `rows` points. `row` gives the points for one value of the
	/// second parameter at each value of the first.
	pub fn parametric(
		(first, columns): ([f64; 2], usize),
		(second, rows): ([f64; 2], usize),
		mut row: impl FnMut(f64, &[f64]) -> Vec<[f64; 3]>,
	) -> Mesh {
		let across = spread(first, columns);
		let mut points = Vec::with_capacity(across.len() * rows);
		for v in spread(second, rows) {
			let mut line = row(v, &across);
			line.resize(across.len(), [f64::NAN; 3]);
			points.append(&mut line);
		}
		Mesh {
			columns: across.len(),
			points,
		}
	}

	/// The graph of z(x, y) over the box. `row` gives z for one y at each x.
	pub fn function(space: &Space, [columns, rows]: [usize; 2], mut row: impl FnMut(f64, &[f64]) -> Vec<f64>) -> Mesh {
		let range = |k: usize| [space.min[k], space.max[k]];
		Mesh::parametric((range(0), columns), (range(1), rows), |y, xs| {
			xs.iter().zip(row(y, xs)).map(|(x, z)| [*x, y, z]).collect()
		})
	}

	/// The surface with at most `most` points a side, which paints faster; none when it has no more.
	pub fn coarser(&self, most: usize) -> Option<Mesh> {
		let rows = self.points.len() / self.columns.max(1);
		if self.columns.max(rows) <= most || most < 2 {
			return None;
		}
		// Evenly spaced, from the first to the last.
		let pick = |n: usize| -> Vec<usize> {
			let m = n.min(most);
			(0..m).map(|i| i * (n - 1) / (m - 1).max(1)).collect()
		};
		let (across, down) = (pick(self.columns), pick(rows));
		let points = down
			.iter()
			.flat_map(|r| across.iter().map(move |c| self.points[r * self.columns + c]))
			.collect();
		Some(Mesh {
			columns: across.len(),
			points,
		})
	}

	/// The surface cut to the box, ready to paint: the parts below and above the height `cut`, or all in the first.
	pub fn solids(&self, space: &Space, cut: Option<f64>) -> [Solid; 2] {
		let (low, high) = (space.min[2], space.max[2]);
		match cut {
			Some(z) => [self.solid(space, [low, z]), self.solid(space, [z, high])],
			None => [self.solid(space, [low, high]), Solid::default()],
		}
	}

	fn solid(&self, space: &Space, [low, high]: [f64; 2]) -> Solid {
		let half = space.half();
		let heights = [low, high].map(|z| space.place([0.0, 0.0, z])[2].clamp(-half[2], half[2]));
		let walls = [
			(0, -half[0], half[0]),
			(1, -half[1], half[1]),
			(2, heights[0], heights[1]),
		];
		let (nx, rows) = (self.columns, self.points.len() / self.columns.max(1));
		let at: Vec<Vec3> = self.points.iter().map(|p| space.place(*p)).collect();
		let mut solid = Solid {
			half: half[2],
			..Solid::default()
		};
		// Along the first parameter, then along the second.
		let across = |i: usize, j: usize| j * nx + i;
		let along = |i: usize, j: usize| rows * nx + j * nx + i;
		solid.lines = vec![None; 2 * rows * nx];
		let mut polygon = Vec::new();
		for j in 0..rows.saturating_sub(1) {
			for i in 0..nx - 1 {
				let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| at[j * nx + i]);
				polygon.clear();
				polygon.extend(corners.iter().filter(|p| p.iter().all(|v| v.is_finite())));
				if polygon.len() < 3 {
					continue;
				}
				let normal = unit(newell(&polygon));
				for (axis, lo, hi) in walls {
					clip(&mut polygon, axis, lo, 1.0);
					clip(&mut polygon, axis, hi, -1.0);
				}
				// Of a cell that only touches a wall nothing is left; one that lies in the cut goes below it.
				let area = newell(&polygon);
				let in_cut = low > space.min[2] && polygon.iter().all(|p| p[2] <= heights[0] + 1e-9);
				if dot(area, area) < 1e-24 || in_cut {
					continue;
				}
				let start = solid.corners.len();
				solid.corners.extend(&polygon);
				let borders = [
					(across(i, j), corners[0], corners[1]),
					(along(i + 1, j), corners[1], corners[2]),
					(across(i, j + 1), corners[3], corners[2]),
					(along(i, j), corners[0], corners[3]),
				];
				for (id, a, b) in borders {
					solid.lines[id] = clip_line(a, b, &walls).map(|ends| Border {
						ends,
						faces: solid.lines[id].map_or(1, |b: Border| b.faces + 1),
					});
				}
				let n = polygon.len() as f64;
				solid.faces.push(Face {
					start,
					end: solid.corners.len(),
					borders: borders.map(|b| b.0),
					normal,
					middle: std::array::from_fn(|k| polygon.iter().map(|p| p[k]).sum::<f64>() / n),
				});
			}
		}
		solid
	}
}

/// The normal of a polygon that may not be flat, twice its area long.
fn newell(polygon: &[Vec3]) -> Vec3 {
	let mut n = [0.0; 3];
	for (i, a) in polygon.iter().enumerate() {
		let b = polygon[(i + 1) % polygon.len()];
		for (k, v) in n.iter_mut().enumerate() {
			let (p, q) = ((k + 1) % 3, (k + 2) % 3);
			*v += (a[p] - b[p]) * (a[q] + b[q]);
		}
	}
	n
}

/// Keeps the part of a polygon where `side · (p[axis] − wall)` is not negative.
fn clip(polygon: &mut Vec<Vec3>, axis: usize, wall: f64, side: f64) {
	let inside = |p: &Vec3| side * (p[axis] - wall) >= -1e-9;
	if polygon.iter().all(inside) {
		return;
	}
	let mut kept = Vec::with_capacity(polygon.len() + 1);
	for (i, a) in polygon.iter().enumerate() {
		let b = polygon[(i + 1) % polygon.len()];
		if inside(a) {
			kept.push(*a);
		}
		if inside(a) != inside(&b) {
			kept.push(mix(*a, b, (wall - a[axis]) / (b[axis] - a[axis])));
		}
	}
	*polygon = kept;
}

/// The part of a line between the walls.
fn clip_line(a: Vec3, b: Vec3, walls: &[(usize, f64, f64); 3]) -> Option<[Vec3; 2]> {
	if a.iter().chain(&b).any(|v| !v.is_finite()) {
		return None;
	}
	let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
	for &(axis, lo, hi) in walls {
		let (p, d) = (a[axis], b[axis] - a[axis]);
		if d == 0.0 {
			if p < lo - 1e-9 || p > hi + 1e-9 {
				return None;
			}
			continue;
		}
		let (s, e) = ((lo - p) / d, (hi - p) / d);
		t0 = t0.max(s.min(e));
		t1 = t1.min(s.max(e));
	}
	(t0 < t1).then(|| [mix(a, b, t0), mix(a, b, t1)])
}

#[derive(Debug, Clone)]
struct Face {
	/// Its corners in [`Solid::corners`].
	start: usize,
	end: usize,
	/// Its sides in [`Solid::lines`].
	borders: [usize; 4],
	normal: Vec3,
	middle: Vec3,
}

/// A side of a face: a piece of a grid line.
#[derive(Debug, Clone, Copy)]
struct Border {
	ends: [Vec3; 2],
	/// How many faces share it.
	faces: u8,
}

/// A surface cut to the box.
#[derive(Debug, Clone, Default)]
pub struct Solid {
	corners: Vec<Vec3>,
	faces: Vec<Face>,
	lines: Vec<Option<Border>>,
	/// Half the height of the box.
	half: f64,
}

impl Solid {
	/// How many faces it has.
	pub fn faces(&self) -> usize {
		self.faces.len()
	}
}

/// How a surface gets its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colouring {
	/// One `0xRRGGBB` for each side.
	Sides {
		/// Seen from above (for a parametric surface: from where t turns to u anticlockwise).
		top: u32,
		/// Seen from the other side.
		bottom: u32,
	},
	/// From blue at the bottom of the box to red at its top.
	Height,
	/// From blue where the surface is level to red where it is upright.
	Steepness,
}

/// How a surface looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
	/// The faces' colours; wires only when absent.
	pub fill: Option<Colouring>,
	/// The grid lines' colour; no lines when absent.
	pub wire: Option<u32>,
	/// 1 hides what is behind, 0 is invisible.
	pub opacity: f64,
	/// How much light changes the colours, 0 to 1.
	pub shading: f64,
}

/// Something to paint. Paint the items in order: each covers the ones before it.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
	/// A filled polygon.
	Face {
		/// Which of the surfaces it belongs to; none for the plane of z Trace.
		graph: Option<usize>,
		/// Its corners in [`Picture::corners`].
		corners: std::ops::Range<usize>,
		/// `0xRRGGBB`.
		colour: u32,
		/// 0 to 1.
		opacity: f64,
	},
	/// A line of a surface's grid.
	Wire {
		/// Which of the surfaces it belongs to.
		graph: usize,
		/// Its ends.
		ends: [[f64; 2]; 2],
		/// `0xRRGGBB`.
		colour: u32,
	},
	/// A line of the box or the axes.
	Line {
		/// Its ends.
		ends: [[f64; 2]; 2],
	},
	/// An arrow head.
	Arrow {
		/// The point first.
		corners: [[f64; 2]; 3],
	},
	/// A number or a letter, centred.
	Text {
		/// Its middle.
		at: [f64; 2],
		/// What it says.
		text: String,
	},
}

/// The colours from blue over cyan, green and yellow to red.
fn rainbow(t: f64) -> [f64; 3] {
	let t = t.clamp(0.0, 1.0) * 4.0;
	let part = |v: f64| v.clamp(0.0, 1.0) * 255.0;
	[part(t - 2.0), part(if t < 2.0 { t } else { 4.0 - t }), part(2.0 - t)]
}

/// TI's light comes over the viewer's right shoulder: right, up and towards the eye.
const LIGHT: Vec3 = [1.0, 1.0, 2.0];

/// What a 3D page shows, sorted far to near.
#[derive(Debug, Clone, Default)]
pub struct Picture {
	/// Corners of the faces, in pixels.
	pub corners: Vec<[f64; 2]>,
	/// What to paint, in order.
	pub items: Vec<Item>,
	/// Distance of each item since the last `sort`.
	depths: Vec<f64>,
	sorted: usize,
}

impl Picture {
	fn push(&mut self, depth: f64, item: Item) {
		self.depths.push(depth);
		self.items.push(item);
	}

	/// Puts everything added since the last call in order, far to near, on top of what was there before.
	fn sort(&mut self) {
		let mut order: Vec<(f64, Item)> = self.depths.drain(..).zip(self.items.drain(self.sorted..)).collect();
		order.sort_by(|a, b| b.0.total_cmp(&a.0));
		self.items.extend(order.into_iter().map(|i| i.1));
		self.sorted = self.items.len();
	}

	/// Adds a surface.
	fn surface(&mut self, view: &View, graph: usize, solid: &Solid, look: &Look) {
		let mut order: Vec<(f64, &Face)> = solid.faces.iter().map(|f| (view.project(f.middle).1, f)).collect();
		order.sort_by(|a, b| b.0.total_cmp(&a.0));
		let mut left: Vec<u8> = solid.lines.iter().map(|l| l.map_or(0, |l| l.faces)).collect();
		let [right, up, _] = view.basis;
		let light = unit(LIGHT);
		for (depth, face) in order {
			if let Some(colouring) = look.fill {
				let towards = view.towards(face.middle);
				let top = dot(face.normal, towards) >= 0.0;
				let seen = if top { face.normal } else { face.normal.map(|v| -v) };
				let base = match colouring {
					Colouring::Sides { top: t, bottom } => {
						let c = if top { t } else { bottom };
						[16, 8, 0].map(|s| f64::from((c >> s) & 0xFF))
					}
					Colouring::Height => rainbow((face.middle[2] / solid.half + 1.0) / 2.0),
					Colouring::Steepness => rainbow(1.0 - face.normal[2].abs()),
				};
				let lit = dot([dot(seen, right), dot(seen, up), dot(seen, towards)], light).max(0.0);
				let more = look.shading * 255.0 * lit.powi(3);
				let colour = base.iter().fold(0, |c, v| c << 8 | (v + more).clamp(0.0, 255.0) as u32);
				let start = self.corners.len();
				self.corners
					.extend(solid.corners[face.start..face.end].iter().map(|p| view.project(*p).0));
				self.push(
					depth,
					Item::Face {
						graph: Some(graph),
						corners: start..self.corners.len(),
						colour,
						opacity: look.opacity,
					},
				);
			}
			let Some(colour) = look.wire else { continue };
			for id in face.borders {
				// A line is painted after the nearer of its two faces, or that face would cover half of it.
				left[id] = left[id].saturating_sub(1);
				if let (0, Some(line)) = (left[id], &solid.lines[id]) {
					let ends = line.ends.map(|p| view.project(p).0);
					self.push(depth, Item::Wire { graph, ends, colour });
				}
			}
		}
	}
}

/// Which lines and labels a 3D page shows besides its graphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Show {
	/// The box, with its marks and letters.
	pub frame: bool,
	/// The axes through the origin.
	pub axes: bool,
	/// The small axes in the corner.
	pub legend: bool,
	/// The numbers at the ends of the box's sides.
	pub ends: bool,
	/// The number at the first mark of each side.
	pub mark: bool,
	/// Heads on the axes.
	pub arrows: bool,
}

/// The plane that z Trace moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
	/// Its height, in graph units.
	pub z: f64,
	/// `0xRRGGBB`.
	pub colour: u32,
	/// 0 to 1.
	pub opacity: f64,
}

const LETTERS: [&str; 3] = ["x", "y", "z"];

/// What a 3D page paints. `surfaces` are cut at the plane's height ([`Mesh::solids`]); `px` is the size of a
/// handheld's pixel on the area.
pub fn picture(
	view: &View,
	space: &Space,
	show: Show,
	surfaces: &[(&[Solid; 2], Look)],
	plane: Option<Plane>,
	px: f64,
) -> Picture {
	let mut out = Picture::default();
	let half = space.half();
	let cut = plane.map_or(half[2], |p| space.place([0.0, 0.0, p.z])[2]);
	let above = if view.perspective {
		view.basis[2][2] * view.distance >= cut
	} else {
		view.basis[2][2] >= 0.0
	};
	let sides = if above { [0, 1] } else { [1, 0] };
	for (turn, side) in sides.into_iter().enumerate() {
		if plane.is_none() && side == 1 {
			continue;
		}
		if let (1, Some(plane)) = (turn, plane) {
			let start = out.corners.len();
			let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
			out.corners
				.extend(corners.map(|[x, y]| view.project([x * half[0], y * half[1], cut]).0));
			out.items.push(Item::Face {
				graph: None,
				corners: start..out.corners.len(),
				colour: plane.colour,
				opacity: plane.opacity,
			});
			out.sorted = out.items.len();
		}
		let heights = if side == 0 {
			[f64::NEG_INFINITY, cut]
		} else {
			[cut, f64::INFINITY]
		};
		for (i, (solids, look)) in surfaces.iter().enumerate() {
			out.surface(view, i, &solids[side], look);
		}
		let mut furniture = Furniture {
			out: &mut out,
			view,
			space,
			heights,
			px,
		};
		if show.frame {
			furniture.frame(show);
		}
		if show.axes {
			furniture.axes(show);
		}
		out.sort();
	}
	if show.legend {
		out.legend(view, px);
		out.sort();
	}
	out
}

struct Furniture<'a> {
	out: &'a mut Picture,
	view: &'a View,
	space: &'a Space,
	/// Only what is between these places on the z axis.
	heights: [f64; 2],
	px: f64,
}

impl Furniture<'_> {
	/// A line in pieces, so that each part goes behind or in front of a surface by itself.
	fn line(&mut self, a: Vec3, b: Vec3) {
		const PIECES: usize = 20;
		let everywhere = (0, f64::NEG_INFINITY, f64::INFINITY);
		let walls = [everywhere, everywhere, (2, self.heights[0], self.heights[1])];
		for i in 0..PIECES {
			let part = [i, i + 1].map(|i| mix(a, b, i as f64 / PIECES as f64));
			if let Some([p, q]) = clip_line(part[0], part[1], &walls) {
				let (ends, depth) = (
					[p, q].map(|p| self.view.project(p).0),
					self.view.project(mix(p, q, 0.5)).1,
				);
				self.out.push(depth, Item::Line { ends });
			}
		}
	}

	/// Whether something at this height is painted now.
	fn holds(&self, p: Vec3) -> bool {
		p[2] >= self.heights[0] && (p[2] < self.heights[1] || self.heights[1] >= self.space.half()[2])
	}

	/// A text `away` handheld pixels from `p`, in the direction `out` on the screen.
	fn text(&mut self, p: Vec3, out: [f64; 2], away: f64, text: String) {
		if self.holds(p) {
			let (at, depth) = self.view.project(p);
			let at = [at[0] + out[0] * away * self.px, at[1] + out[1] * away * self.px];
			self.out.push(depth, Item::Text { at, text });
		}
	}

	/// A mark of `long` handheld pixels at `p`.
	fn mark(&mut self, p: Vec3, out: [f64; 2], long: f64) {
		if self.holds(p) {
			let (at, depth) = self.view.project(p);
			let end = [at[0] + out[0] * long * self.px, at[1] + out[1] * long * self.px];
			self.out.push(depth, Item::Line { ends: [at, end] });
		}
	}

	/// The direction on the screen from one place to another; none when they (nearly) coincide there.
	fn heading(&self, from: Vec3, to: Vec3) -> Option<[f64; 2]> {
		let (a, b) = (self.view.project(from).0, self.view.project(to).0);
		let d = [b[0] - a[0], b[1] - a[1]];
		let l = d[0].hypot(d[1]);
		(l > 4.0 * self.px).then(|| d.map(|v| v / l))
	}

	/// Values of `axis` with a mark, and their places between −half and half.
	fn marks(&self, axis: usize) -> Vec<(f64, f64)> {
		let along = |v: f64| {
			let mut p = self.space.min;
			p[axis] = v;
			self.space.place(p)[axis]
		};
		let all = ticks(self.space.min[axis], self.space.max[axis], self.space.step[axis]);
		// More marks than this run into each other.
		if all.len() > 100 {
			Vec::new()
		} else {
			all.into_iter().map(|v| (v, along(v))).collect()
		}
	}

	fn frame(&mut self, show: Show) {
		let half = self.space.half();
		let signs = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];
		// The middle and half the width of the end values so far, in handheld pixels.
		let mut ends: Vec<([f64; 2], f64)> = Vec::new();
		for (axis, letter) in LETTERS.into_iter().enumerate() {
			let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
			let at = |s: [f64; 2], along: f64| {
				let mut p = [0.0; 3];
				(p[axis], p[u], p[v]) = (along, s[0] * half[u], s[1] * half[v]);
				p
			};
			for s in signs {
				self.line(at(s, -half[axis]), at(s, half[axis]));
			}
			// The marks go on the lowest side for x and y, on the rightmost for z.
			let place = |s: &[f64; 2]| {
				let p = self.view.project(at(*s, 0.0)).0;
				if axis == 2 { p[0] } else { p[1] }
			};
			let Some(side) = signs.into_iter().max_by(|a, b| place(a).total_cmp(&place(b))) else {
				continue;
			};
			let Some(along_side) = self.heading(at(side, -half[axis]), at(side, half[axis])) else {
				continue;
			};
			// Marks point out of the box, square to their side: of the two such directions, the one that shows best.
			let outwards = [[side[0], 0.0], [0.0, side[1]]].map(|d| {
				let (a, b) = (self.view.project([0.0; 3]).0, self.view.project(at(d, 0.0)).0);
				[b[0] - a[0], b[1] - a[1]]
			});
			let long = outwards.map(|d| d[0].hypot(d[1]));
			let best = usize::from(long[1] > long[0]);
			let out = outwards[best].map(|v| v / long[best].max(1e-9));
			let marks = self.marks(axis);
			for (_, along) in &marks {
				self.mark(at(side, *along), out, 3.0);
			}
			self.text(at(side, 0.0), out, 11.0, letter.into());
			if show.ends {
				for (end, value) in [(-1.0, self.space.min[axis]), (1.0, self.space.max[axis])] {
					let (corner, text) = (at(side, end * half[axis]), end_label(value));
					// A little inwards or outwards: two sides that meet at a corner have their end values there.
					let away = |by: f64| [0, 1].map(|i| out[i] * 9.0 - end * by * along_side[i]);
					let (on, half) = (self.view.project(corner).0, 3.0 * text.chars().count() as f64);
					let middle = |by: f64| {
						let away = away(by);
						[0, 1].map(|i| on[i] / self.px + away[i])
					};
					let free = |by: &f64| {
						let m = middle(*by);
						ends.iter()
							.all(|(p, other)| (m[0] - p[0]).abs() >= half + other || (m[1] - p[1]).abs() >= 8.0)
					};
					let by = [6.0, -6.0, 14.0].into_iter().find(free).unwrap_or(6.0);
					ends.push((middle(by), half));
					self.text(corner, away(by), 1.0, text);
				}
			}
			let step = self.space.step[axis];
			let first = marks.iter().find(|(v, _)| (v - step).abs() < step * 1e-6);
			if let (true, Some((v, along))) = (show.mark, first) {
				self.text(at(side, *along), out, -8.0, end_label(*v));
			}
		}
	}

	fn axes(&mut self, show: Show) {
		let half = self.space.half();
		let (min, max) = (self.space.min, self.space.max);
		// Through the origin, or along the nearest side of the box.
		let origin = self.space.place(std::array::from_fn(|k| 0.0_f64.clamp(min[k], max[k])));
		for (axis, letter) in LETTERS.into_iter().enumerate() {
			let at = |along: f64| {
				let mut p = origin;
				p[axis] = along;
				p
			};
			self.line(at(-half[axis]), at(half[axis]));
			let Some(ahead) = self.heading(at(-half[axis]), at(half[axis])) else {
				continue;
			};
			let across = [-ahead[1], ahead[0]];
			for (_, along) in self.marks(axis) {
				self.mark(at(along), across, 2.0);
			}
			let end = at(half[axis]);
			if show.arrows && self.holds(end) {
				let (tip, depth) = self.view.project(end);
				let corners = arrow(tip, ahead, self.px);
				self.out.push(depth, Item::Arrow { corners });
			}
			self.text(end, ahead, 7.0, letter.into());
		}
	}
}

/// An arrow head with its point at `tip`.
fn arrow(tip: [f64; 2], [dx, dy]: [f64; 2], px: f64) -> [[f64; 2]; 3] {
	let (long, wide) = (7.0 * px, 2.0 * px);
	let base = [tip[0] - dx * long, tip[1] - dy * long];
	[
		tip,
		[base[0] - dy * wide, base[1] + dx * wide],
		[base[0] + dy * wide, base[1] - dx * wide],
	]
}

impl Picture {
	/// The surface on top at a pixel; a wire counts as far as 3 pixels from it.
	pub fn graph_at(&self, [x, y]: [f64; 2]) -> Option<usize> {
		self.items.iter().rev().find_map(|item| match item {
			Item::Face { graph, corners, .. } => {
				let c = &self.corners[corners.clone()];
				// Even-odd: how often a line to the right crosses the border.
				let crossed = (0..c.len()).filter(|&i| {
					let (a, b) = (c[i], c[(i + 1) % c.len()]);
					(a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
				});
				graph.filter(|_| crossed.count() % 2 == 1)
			}
			Item::Wire {
				graph, ends: [a, b], ..
			} => {
				let d = [b[0] - a[0], b[1] - a[1]];
				let t = ((x - a[0]) * d[0] + (y - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9);
				let t = t.clamp(0.0, 1.0);
				((x - a[0] - t * d[0]).hypot(y - a[1] - t * d[1]) <= 3.0).then_some(*graph)
			}
			_ => None,
		})
	}

	/// The small axes at the top right.
	fn legend(&mut self, view: &View, px: f64) {
		let from = [view.centre[0] * 2.0 - 32.0 * px, 32.0 * px];
		let [right, up, towards] = view.basis;
		for (axis, letter) in LETTERS.into_iter().enumerate() {
			let d = [right[axis] * 20.0 * px, -up[axis] * 20.0 * px];
			let (tip, long) = ([from[0] + d[0], from[1] + d[1]], d[0].hypot(d[1]));
			let depth = -towards[axis];
			self.push(depth, Item::Line { ends: [from, tip] });
			// An axis that points at the viewer has no direction to draw.
			if long > 4.0 * px {
				let ahead = d.map(|v| v / long);
				let corners = arrow(tip, ahead, px);
				self.push(depth, Item::Arrow { corners });
				let at = [tip[0] + ahead[0] * 6.0 * px, tip[1] + ahead[1] * 6.0 * px];
				self.push(
					depth,
					Item::Text {
						at,
						text: letter.into(),
					},
				);
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const TI: Camera = Camera::STANDARD;
	const PLAIN: Look = Look {
		fill: Some(Colouring::Sides {
			top: 0x0000FF,
			bottom: 0xFF0000,
		}),
		wire: Some(0),
		opacity: 0.7,
		shading: 0.0,
	};
	const NOTHING: Show = Show {
		frame: false,
		axes: false,
		legend: false,
		ends: false,
		mark: false,
		arrows: false,
	};

	fn surface(z: impl Fn(f64, f64) -> f64) -> Mesh {
		Mesh::function(&Space::STANDARD, [21, 21], |y, xs| {
			xs.iter().map(|x| z(*x, y)).collect()
		})
	}

	#[test]
	fn a_coarser_mesh_keeps_the_border() {
		let fine = Mesh::function(&Space::STANDARD, [100, 41], |y, xs| xs.iter().map(|x| x + y).collect());
		let m = fine.coarser(51).expect("coarser");
		assert_eq!((m.columns, m.points().len()), (51, 51 * 41));
		assert_eq!((m.points[0], m.points.last()), (fine.points[0], fine.points.last()));
		assert_eq!(m.points[50], fine.points[99]);
		assert!(m.coarser(51).is_none());
	}

	fn colours(p: &Picture) -> Vec<u32> {
		let colour = |i: &Item| {
			if let Item::Face { colour, .. } = i {
				Some(*colour)
			} else {
				None
			}
		};
		p.items.iter().filter_map(colour).collect()
	}

	#[test]
	fn the_default_camera_shows_the_box_as_ti() {
		// Corners of the box in the guidebook's two figures, on a page 318 pixels high (measured, ±2).
		let near = |perspective, corner: [f64; 3], ti: [f64; 2]| {
			let view = Camera { perspective, ..TI }.view(318.0, 318.0);
			let (at, _) = view.project(Space::STANDARD.place(corner));
			let at = [at[0] - 159.0, at[1] - 0.4 * 318.0];
			assert!(
				(at[0] - ti[0]).abs() < 2.0 && (at[1] - ti[1]).abs() < 2.0,
				"{at:?} {ti:?}"
			);
		};
		near(false, [-5.0, -5.0, -5.0], [-110.7, 82.0]);
		near(false, [5.0, -5.0, -5.0], [20.0, 113.0]);
		near(false, [5.0, 5.0, 5.0], [111.0, -82.0]);
		near(true, [5.0, -5.0, 5.0], [32.7, -63.0]);
		near(true, [5.0, -5.0, -5.0], [26.7, 148.0]);
		near(true, [-5.0, -5.0, -5.0], [-108.3, 79.0]);
	}

	#[test]
	fn a_box_of_unequal_ranges_has_tis_size() {
		// Half the width and height of the box along y on a handheld page (TI draws whole pixels).
		let near = |ranges: [f64; 3], distance, ti: [f64; 2]| {
			let half = ranges.map(|r| r / 2.0);
			let space = Space {
				min: half.map(|h| -h),
				max: half,
				..Space::STANDARD
			};
			let view = Camera { distance, ..TI }.along(1).view(318.0, 212.0);
			let (at, _) = view.project(space.place(half));
			let at = [at[0] - 159.0, 0.4 * 212.0 - at[1]];
			assert!(
				at.iter().zip(ti).all(|(a, t)| (a.abs() - t).abs() < 0.7),
				"{ranges:?} {at:?} {ti:?}"
			);
		};
		near([10.0, 1.0, 10.0], 1.9, [65.0, 65.0]);
		near([10.0, 20.0, 10.0], 1.9, [37.0, 37.0]);
		near([10.0, 40.0, 10.0], 1.9, [22.0, 22.0]);
		near([10.0, 10.0, 10.0], 5.0, [21.0, 21.0]);
		near([20.0, 10.0, 10.0], 5.0, [29.0, 15.0]);
		near([10.0, 10.0, 40.0], 5.0, [8.0, 34.0]);
		near([5.0, 1.0, 20.0], 5.0, [9.0, 35.0]);
		near([10.0, 100.0, 10.0], 5.0, [4.0, 4.0]);
		// The aspect ratio works as the range does.
		let half = |max: [f64; 3], aspect| {
			Space {
				min: [0.0; 3],
				max,
				aspect,
				..Space::STANDARD
			}
			.half()
		};
		assert_eq!(half([10.0, 20.0, 10.0], [1.0; 3]), half([10.0; 3], [1.0, 2.0, 1.0]));
	}

	#[test]
	fn a_box_of_any_size_can_be_drawn() {
		let big = 1.7e308;
		let mut drawn = 0;
		for (lo, hi) in [
			(-big, big),
			(0.0, 1e-320),
			(1e308, big),
			(1e15, 1e15 + 1.0),
			(-5.0, 5.0),
		] {
			for aspect in [[1.0; 3], [1e300, 1.0, 1e-300], [1e-320; 3]] {
				let mut s = Space {
					min: [lo; 3],
					max: [hi; 3],
					aspect,
					..Space::STANDARD
				};
				// A box that is refused must not stop the window either.
				let valid = s.is_valid();
				drawn += usize::from(valid);
				s.step = [0, 1, 2].map(|k| s.auto_step(k));
				for step in [s.step, [1e-300; 3], [1.0; 3]] {
					s.step = step;
					let solids = Mesh::function(&s, [20, 20], |_, xs| xs.to_vec()).solids(&s, None);
					let show = Show {
						frame: true,
						axes: true,
						legend: true,
						ends: true,
						mark: true,
						arrows: true,
					};
					let look = Look {
						fill: Some(Colouring::Height),
						wire: Some(0),
						opacity: 1.0,
						shading: 0.5,
					};
					let view = Camera::STANDARD.view(318.0, 212.0);
					let p = picture(&view, &s, show, &[(&solids, look)], None, 1.0);
					let case = format!("{lo:e} to {hi:e}, aspect {aspect:?}, step {step:?}");
					assert!(p.items.len() < 10_000, "{case}: {} items", p.items.len());
					assert!(!valid || p.corners.iter().flatten().all(|v| v.is_finite()), "{case}");
				}
			}
		}
		assert!(drawn > 8, "{drawn}");
		// Numbers of a foreign document whose sides overflow, or vanish.
		let odd = |max: f64, aspect: f64| Space {
			min: [-max; 3],
			max: [max; 3],
			aspect: [aspect; 3],
			..Space::STANDARD
		};
		assert!(!odd(big, 1.0).is_valid() && !odd(1e-200, 1e-200).is_valid());
	}

	#[test]
	fn cameras_are_tis() {
		// What TI stores for its views (session files): the eye at the default, then along x.
		let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-4);
		assert!(near(TI.eye(), [1.0241, 0.6498, 1.4625]), "{:?}", TI.eye());
		assert!(near(TI.along(0).eye(), [1.9, 0.0, 0.0]), "{:?}", TI.along(0).eye());
		// Along each axis: which axis goes right, which goes up.
		for (axis, across, up) in [(0, 1, 2), (1, 0, 2), (2, 0, 1)] {
			let basis = TI.along(axis).basis();
			assert!(
				(basis[0][across] - 1.0).abs() < 1e-9 && (basis[1][up] - 1.0).abs() < 1e-9,
				"{axis}"
			);
		}
		let mut c = TI;
		assert_eq!(c.step(), Some(4));
		c.shrink();
		assert_eq!(c.distance, 2.28);
		c.magnify();
		c.magnify();
		assert_eq!(c.distance, 1.58);
		c.distance = 1.0;
		c.magnify();
		assert_eq!(c.distance, 1.0);
	}

	#[test]
	fn a_surface_is_cut_at_the_box() {
		let whole = surface(|x, y| (x + y) / 2.0).solids(&Space::STANDARD, None);
		assert_eq!((whole[0].faces.len(), whole[1].faces.len()), (400, 0));
		let steep = surface(|x, y| x * x - y * y).solids(&Space::STANDARD, None);
		assert!(steep[0].faces.len() < 400);
		assert!(steep[0].corners.iter().all(|p| p[2].abs() <= 0.5 + 1e-6));
		// z = 0 cuts z = x along x = 0: half of the faces on each side.
		let halves = surface(|x, _| x).solids(&Space::STANDARD, Some(0.0));
		assert_eq!((halves[0].faces.len(), halves[1].faces.len()), (200, 200));
		let level = surface(|_, _| 0.0).solids(&Space::STANDARD, Some(0.0));
		assert_eq!((level[0].faces.len(), level[1].faces.len()), (400, 0));
	}

	#[test]
	fn holes_stay_open() {
		// A half sphere, nothing outside its circle.
		let dome = surface(|x, y| (9.0 - x * x - y * y).sqrt());
		let [solid, _] = dome.solids(&Space::STANDARD, None);
		assert!(!solid.faces.is_empty());
		assert!(solid.corners.iter().all(|p| p[0].hypot(p[1]) <= 0.3 + 1e-9));
		assert!(
			surface(|_, _| f64::NAN).solids(&Space::STANDARD, None)[0]
				.faces
				.is_empty()
		);
		assert!(surface(|x, _| 1.0 / x).solids(&Space::STANDARD, None)[0].faces.len() < 400);
	}

	#[test]
	fn a_torus_is_painted_once_far_to_near() {
		let turn = ([0.0, std::f64::consts::TAU], 21);
		let torus = Mesh::parametric(turn, turn, |u, ts| {
			let r = 4.0 - u.sin();
			ts.iter().map(|t| [r * t.cos(), r * t.sin(), u.cos()]).collect()
		});
		let solids = torus.solids(&Space::STANDARD, None);
		let view = TI.view(318.0, 318.0);
		let p = picture(&view, &Space::STANDARD, NOTHING, &[(&solids, PLAIN)], None, 1.0);
		// 20 lines of 21 points each way, in 20 pieces.
		assert_eq!((colours(&p).len(), p.items.len()), (400, 400 + 2 * 20 * 21));
		// The nearest side of the ring is low on the screen, the farthest is high.
		let height = |i: &Item| match i {
			Item::Face { corners, .. } => p.corners[corners.start][1],
			_ => f64::NAN,
		};
		// The middle of the ring is open.
		let middle = view.project([0.0; 3]).0;
		assert_eq!(p.graph_at(middle), None);
		assert_eq!(p.graph_at([middle[0], middle[1] + 21.0]), Some(0));
		let faces: Vec<f64> = p.items.iter().map(height).filter(|h| !h.is_nan()).collect();
		assert!(faces[0] < faces[399] - 15.0, "{} {}", faces[0], faces[399]);
	}

	#[test]
	fn colours_follow_side_height_and_light() {
		let paint = |camera: Camera, look: Look| {
			let solids = surface(|_, _| 0.0).solids(&Space::STANDARD, None);
			let mut c = colours(&picture(
				&camera.view(300.0, 300.0),
				&Space::STANDARD,
				NOTHING,
				&[(&solids, look)],
				None,
				1.0,
			));
			c.dedup();
			c
		};
		assert_eq!(paint(TI, PLAIN), [0x0000FF]);
		assert_eq!(paint(Camera { phi: 3.4, ..TI }, PLAIN), [0xFF0000], "from below");
		let by = |c| Look { fill: Some(c), ..PLAIN };
		assert_eq!(paint(TI, by(Colouring::Height)), [0x00FF00]);
		assert_eq!(paint(TI, by(Colouring::Steepness)), [0x0000FF]);
		let lit = paint(TI, Look { shading: 1.0, ..PLAIN });
		assert!(lit[0] > 0x3030FF && lit[0] < 0x6060FF, "{:06X}", lit[0]);
		assert_eq!(rainbow(1.0), [255.0, 0.0, 0.0]);
	}

	#[test]
	fn the_trace_plane_lies_between_the_halves() {
		let solids = surface(|x, _| x).solids(&Space::STANDARD, Some(0.0));
		let plane = Plane {
			z: 0.0,
			colour: 0x1E90FF,
			opacity: 0.8,
		};
		for phi in [2.7925, 3.4] {
			let view = Camera { phi, ..TI }.view(300.0, 300.0);
			let p = picture(&view, &Space::STANDARD, NOTHING, &[(&solids, PLAIN)], Some(plane), 1.0);
			assert_eq!(colours(&p).iter().position(|c| *c == 0x1E90FF), Some(200));
		}
	}

	#[test]
	fn the_box_has_its_labels() {
		let show = Show {
			frame: true,
			ends: true,
			mark: true,
			..NOTHING
		};
		let texts = |camera: Camera| -> Vec<String> {
			let p = picture(&camera.view(318.0, 212.0), &Space::STANDARD, show, &[], None, 1.0);
			let text = |i: Item| {
				if let Item::Text { text, .. } = i {
					Some(text)
				} else {
					None
				}
			};
			let mut t: Vec<String> = p.items.into_iter().filter_map(text).collect();
			t.sort();
			t
		};
		let all = [
			"1",
			"1",
			"1",
			"5",
			"5",
			"5",
			"x",
			"y",
			"z",
			"\u{2212}5",
			"\u{2212}5",
			"\u{2212}5",
		];
		assert_eq!(texts(TI), all);
		// Two end values at one corner do not lie on each other: a digit is about 6 wide and 8 high.
		for turn in 0..36 {
			let camera = Camera {
				theta: f64::from(turn) * 10f64.to_radians(),
				..TI
			};
			let p = picture(&camera.view(318.0, 212.0), &Space::STANDARD, show, &[], None, 1.0);
			let ends: Vec<_> = p
				.items
				.iter()
				.filter_map(|i| match i {
					Item::Text { at, text } if text.ends_with('5') => Some((*at, 3.0 * text.chars().count() as f64)),
					_ => None,
				})
				.collect();
			for (i, (a, half)) in ends.iter().enumerate() {
				for (b, other) in &ends[..i] {
					let apart = (a[0] - b[0]).abs() >= half + other || (a[1] - b[1]).abs() >= 8.0;
					assert!(apart, "turn {turn}: {a:?} {b:?}");
				}
			}
		}
		// Down the z axis there is no z side to label.
		let top = Camera {
			theta: 0.0,
			phi: std::f64::consts::FRAC_PI_2,
			..TI
		};
		assert!(!texts(top).contains(&"z".to_owned()));
	}
}
