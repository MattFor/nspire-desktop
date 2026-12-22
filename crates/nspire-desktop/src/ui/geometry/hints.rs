//! A line in the page's corner that names the tool in use and says what its clicks are.

use super::*;

/// The empty line.
pub(super) fn label() -> gtk::Label {
	let l = gtk::Label::builder()
		.halign(gtk::Align::Start)
		.valign(gtk::Align::Start)
		.margin_start(3)
		.margin_top(0)
		.xalign(0.0)
		.wrap(true)
		.can_target(false)
		.visible(false)
		.build();
	l.set_widget_name("geometry-hint");
	// A picture can be behind it.
	l.add_css_class("tool-hint");
	l
}

/// The tool's name and its clicks.
fn words(tool: Tool) -> Option<[&'static str; 2]> {
	Some(match tool {
		// Point by Coordinates shows its own prompt.
		Tool::Pointer | Tool::ByCoordinates => return None,
		Tool::HideShow => ["Hide/Show", "click objects to hide them or show them again"],
		Tool::Conditions => ["Set Conditions", "click the object"],
		Tool::Redefine => ["Redefine", "click the point, then its new place or object"],
		Tool::MathDraw => ["MathDraw", "draw a point, line, circle, ellipse, triangle or rectangle"],
		Tool::Region => ["Select Region", "click two opposite corners of the box"],
		Tool::Image => [
			"Select Image",
			"drag the picture to move it, or its corner to resize it",
		],
		Tool::Trace => ["Geometry Trace", "click the object to trace, then drag"],
		Tool::Text => ["Text", "click the place, type the text, then press Enter"],
		Tool::Coordinates => [
			"Coordinates and Equations",
			"click a point or line, then the place of the text",
		],
		Tool::Calculate => [
			"Calculate",
			"click the expression, then each value it asks for, then the place",
		],
		Tool::Attach => ["Attach", "click a handle beside or below the text that holds this one"],
		Tool::Attributes => ["Attributes", "click the object"],
		Tool::Point => ["Point", "click its place"],
		Tool::PointOn => ["Point On", "click the object, then the place on it"],
		Tool::Intersection => ["Intersection Point(s)", "click two objects that cross"],
		Tool::Segment => ["Segment", "click its two ends"],
		Tool::Line => ["Line", "click a point, then a place the line goes through"],
		Tool::Ray => ["Ray", "click its end, then a place the ray goes through"],
		Tool::Vector => ["Vector", "click its start, then its end"],
		Tool::Tangent => ["Tangent", "click the curve, then the place on it"],
		Tool::Arc => ["Circle Arc", "click its start, a point on it, then its end"],
		Tool::Circle => ["Circle", "click the centre, then a place on the circle"],
		Tool::Triangle => ["Triangle", "click three corners"],
		Tool::Rectangle => ["Rectangle", "click two corners, then the other side"],
		Tool::Polygon => ["Polygon", "click each corner, then the first one again"],
		Tool::RegularPolygon => [
			"Regular Polygon",
			"click the centre, then a corner; move to set the number of sides, then click",
		],
		Tool::Ellipse => ["Ellipse", "click both foci, then a point on it"],
		Tool::Hyperbola => ["Hyperbola", "click both foci, then a point on it"],
		Tool::Parabola => [
			"Parabola",
			"click the focus, then the vertex or the line that is the directrix",
		],
		Tool::Conic5 => ["Conic by Five Points", "click five points on it"],
		Tool::Length => ["Length", "click the object or two points, then the place of the text"],
		Tool::Area => ["Area", "click the shape, then the place of the text"],
		Tool::Slope => ["Slope", "click the line, then the place of the text"],
		Tool::Angle => [
			"Angle",
			"click a point on one side, the vertex, then a point on the other side",
		],
		Tool::DirAngle => [
			"Directed Angle",
			"click a point on the first side, the vertex, then a point on the last side",
		],
		Tool::Perpendicular => ["Perpendicular", "click a line and a point"],
		Tool::Parallel => ["Parallel", "click a line, then the point"],
		Tool::PerpBisector => ["Perpendicular Bisector", "click a segment or two points"],
		Tool::AngleBisector => [
			"Angle Bisector",
			"click a point on one side, the vertex, then a point on the other side",
		],
		Tool::Midpoint => ["Midpoint", "click a segment or two points"],
		Tool::Locus => [
			"Locus",
			"click the point or object that draws, then the point that moves",
		],
		Tool::Compass => ["Compass", "click the segment that is the radius, then the centre"],
		Tool::Transfer => [
			"Measurement Transfer",
			"click the value or type it, then the ray, vector, axis, circle or polygon",
		],
		Tool::Symmetry => ["Symmetry", "click the object, then the centre"],
		Tool::Reflection => ["Reflection", "click the mirror line, then the object"],
		Tool::Translation => ["Translation", "click the object, then the vector"],
		Tool::Rotation => ["Rotation", "click the object, then the centre, then type the angle"],
		Tool::Dilation => ["Dilation", "click the object, then the centre, then type the factor"],
	})
}

impl GeometryView {
	/// Shows the line for the tool in use.
	pub(super) fn place_hint(&self) {
		let words = words(self.tool.get());
		self.hint.set_visible(words.is_some());
		if let Some([name, clicks]) = words {
			let next = self.next_value();
			let clicks = next.as_deref().unwrap_or(clicks);
			self.hint
				.set_markup(&format!("<small>{name}: {}</small>", glib::markup_escape_text(clicks)));
		}
	}

	/// What Calculate waits for once it has its expression.
	fn next_value(&self) -> Option<String> {
		let taken = self.taken.borrow();
		let (&text, values) = taken.split_first().filter(|_| self.tool.get() == Tool::Calculate)?;
		let names = self.page.borrow().as_ref()?.variables(text)?;
		Some(match names.get(values.len()) {
			Some(name) => format!("click a value for {name}"),
			None => "click the place of the result".to_owned(),
		})
	}

	/// For tests: the line in the page's corner.
	pub fn hint_shown(&self) -> Option<String> {
		self.hint.is_visible().then(|| self.hint.text().to_string())
	}
}
