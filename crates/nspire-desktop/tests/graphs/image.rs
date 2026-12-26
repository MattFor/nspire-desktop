//! Insert ▸ Image on a Graphs and on a Geometry page, and Actions ▸ Select ▸ Image.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A picture goes behind the page, is moved and resized by its corner, removed with its attachment, and undone.
pub fn editor_graphs_image(c: &Ctx) -> Result<(), String> {
	image_on(c, "graphs", NewApp::Graphs)
}

/// The same on a Geometry page, with and without the analytic window.
pub fn editor_geometry_image(c: &Ctx) -> Result<(), String> {
	image_on(c, "geometry", NewApp::Geometry)
}

fn image_on(c: &Ctx, name: &str, app: NewApp) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join(format!("{name}-image.tns"));
	let graph = app == NewApp::Graphs;
	let mut doc = Document::new(app);
	let line = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse("x/2").expect("parses"),
	};
	if graph {
		doc.apply(Edit::Graphs { pane: PANE, edit: line })
			.map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let area = t
		.graphs_view()
		.map(|v| v.area.clone())
		.or_else(|| t.geometry_view().map(|v| v.area.clone()))
		.ok_or("no view")?;
	let pictures = || {
		t.graphs_view()
			.map(|v| v.pictures())
			.or_else(|| t.geometry_view().map(|v| v.pictures()))
			.unwrap_or_default()
	};
	let enabled = |name: &str| w.win.lookup_action(name).is_some_and(|a| a.is_enabled());
	check(enabled("insert-image") && !enabled("graphs-select-image"), || {
		"Image is off or Select Image on".into()
	})?;
	let (width, height) = (159, 106);
	let rgba = (0..height)
		.flat_map(|y| {
			(0..width).map(move |x| {
				if (x / 20 + y / 20) % 2 == 0 {
					[200, 60, 40, 255]
				} else {
					[240, 220, 120, 255]
				}
			})
		})
		.flatten()
		.collect();
	let image = nspire_doc::image::Image { width, height, rgba };
	let inserted = match (t.graphs_view(), t.geometry_view()) {
		(Some(v), _) => v.insert_image(image),
		(_, Some(v)) => v.insert_image(image),
		_ => false,
	};
	check(inserted, || "not inserted".into())?;
	c.wait("drawn", || pictures().0.len() == 1)?;
	let place = || pictures().0.first().copied();
	check(place() == Some([0.0, 0.0, 1.0, 1.0]) && pictures().1 == Some(0), || {
		format!("{:?}", pictures())
	})?;
	c.wait("Select Image", || enabled("graphs-select-image"))?;
	c.h.pump(100);
	c.h.shot(&format!("{name}-image.png"))?;
	focus_main(c)?;
	let size = (f64::from(area.width()), f64::from(area.height()));
	let drag = |from: (f64, f64), to: (f64, f64)| -> Result<(), String> {
		let move_to = |(x, y): (f64, f64)| -> Result<(), String> {
			let p = area
				.compute_point(
					&w.win,
					&gtk::graphene::Point::new((x * size.0) as f32, (y * size.1) as f32),
				)
				.ok_or("no place")?;
			let (x, y) = (p.x().round() as i32, p.y().round() as i32);
			c.h.xdotool(&["mousemove", &x.to_string(), &y.to_string()])?;
			c.h.pump(40);
			Ok(())
		};
		move_to(from)?;
		c.h.pump(120);
		c.h.xdotool(&["mousedown", "1"])?;
		c.h.pump(120);
		for i in 1..=5 {
			let part = f64::from(i) / 5.0;
			move_to((from.0 + part * (to.0 - from.0), from.1 + part * (to.1 - from.1)))?;
		}
		c.h.xdotool(&["mouseup", "1"])?;
		Ok(())
	};
	let near = |want: [f64; 4]| {
		c.wait(&format!("{want:?}"), || {
			place().is_some_and(|p| p.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02))
		})
		.map_err(|e| format!("{e}: {:?}", place()))
	};
	drag((0.99, 0.99), (0.49, 0.49))?;
	near([0.0, 0.0, 0.5, 0.5])?;
	drag((0.25, 0.25), (0.4, 0.6))?;
	near([0.15, 0.35, 0.5, 0.5])?;
	drag((0.645, 0.845), (0.845, 0.945))?;
	near([0.15, 0.35, 0.7, 0.6])?;
	c.h.pump(100);
	c.h.shot(&format!("{name}-image-resized.png"))?;
	let files = || {
		t.doc
			.borrow()
			.files()
			.iter()
			.filter(|f| f.name.ends_with(".BMP"))
			.count()
	};
	check(files() == 1, || format!("{} attachments", files()))?;
	c.h.xdotool(&["key", "Delete"])?;
	c.wait("removed", || pictures().0.is_empty() && files() == 0)
		.map_err(|e| format!("{e}: {:?}, {} attachments", pictures(), files()))?;
	w.activate("undo");
	c.wait("back", || {
		files() == 1 && place().is_some_and(|p| (p[2] - 0.7).abs() < 0.02 && (p[3] - 0.6).abs() < 0.02)
	})
	.map_err(|e| format!("{e}: {:?}, {} attachments", place(), files()))?;
	if !graph {
		// The analytic window lies over the picture, which is faint inside it, and has none of its own.
		// The document keeps five bits of each colour.
		let strong = |shot: &str| crate::lua::count(c, shot, [197, 61, 41]);
		let before = strong("geometry-image-back.png")?;
		w.activate_with("geometry-menu", "analytic-window");
		let window = || t.geometry_view().and_then(|v| v.graphs());
		c.wait("the analytic window", || window().is_some())?;
		c.h.pump(300);
		let after = strong("geometry-image-window.png")?;
		check(after > 0 && after * 10 < before * 9, || {
			format!("{after} of {before} pixels stay strong")
		})?;
		check(
			pictures().0.len() == 1 && window().is_some_and(|g| g.pictures().0.is_empty()),
			|| format!("{:?}", pictures()),
		)?;
		check(enabled("graphs-select-image"), || "Select Image is off".into())?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
