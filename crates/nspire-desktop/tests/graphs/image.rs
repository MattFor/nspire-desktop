//! Insert ▸ Image on a Graphs page, and Actions ▸ Select ▸ Image.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// A picture goes behind the page, is moved and resized by its corner, removed with its attachment, and undone.
pub fn editor_graphs_image(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-image.tns");
	let mut doc = Document::new(NewApp::Graphs);
	let line = GraphsEdit::SetFunction {
		name: "f1".into(),
		expr: nspire_math::parse("x/2").expect("parses"),
	};
	doc.apply(Edit::Graphs { pane: PANE, edit: line })
		.map_err(|e| e.to_string())?;
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let v = t.graphs_view().ok_or("no Graphs view")?;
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
	check(v.insert_image(nspire_doc::image::Image { width, height, rgba }), || {
		"not inserted".into()
	})?;
	c.wait("drawn", || v.pictures().0.len() == 1)?;
	let place = || v.pictures().0.first().copied();
	check(
		place() == Some([0.25, 0.25, 0.5, 0.5]) && v.pictures().1 == Some(0),
		|| format!("{:?}", v.pictures()),
	)?;
	c.wait("Select Image", || enabled("graphs-select-image"))?;
	c.h.pump(100);
	c.h.shot("graphs-image.png")?;
	focus_main(c)?;
	let size = (f64::from(v.area.width()), f64::from(v.area.height()));
	let drag = |from: (f64, f64), to: (f64, f64)| -> Result<(), String> {
		let move_to = |(x, y): (f64, f64)| -> Result<(), String> {
			let p = v
				.area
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
	drag((0.5, 0.5), (0.4, 0.6))?;
	near([0.15, 0.35, 0.5, 0.5])?;
	drag((0.645, 0.845), (0.845, 0.945))?;
	near([0.15, 0.35, 0.7, 0.6])?;
	c.h.pump(100);
	c.h.shot("graphs-image-resized.png")?;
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
	c.wait("removed", || v.pictures().0.is_empty() && files() == 0)
		.map_err(|e| format!("{e}: {:?}, {} attachments", v.pictures(), files()))?;
	w.activate("undo");
	// The undo built the page's view anew.
	let place = || t.graphs_view().and_then(|v| v.pictures().0.first().copied());
	c.wait("back", || {
		files() == 1 && place().is_some_and(|p| (p[2] - 0.7).abs() < 0.02 && (p[3] - 0.6).abs() < 0.02)
	})
	.map_err(|e| format!("{e}: {:?}, {} attachments", place(), files()))?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
