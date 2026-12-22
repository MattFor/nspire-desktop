//! GUI case for View ▸ 3D Graphing of a Graphs page.

use gtk::prelude::*;
use nspire_desktop::ui::threed::Tool;
use nspire_doc::apps::{Body3d, Camera, Edit3d, Format3d, View3d, palette, view_3d};
use nspire_doc::sym::{VarKind, Variable};
use nspire_doc::{Document, Edit, NewApp, PageId, PaneId};

use super::{Ctx, Test, check, find_named, focus_main, tab};

/// The cases of this file.
pub(super) const TESTS: &[(&str, Test)] = &[("editor_graphs_3d", editor_graphs_3d)];

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// The switch from 2D and back, two graphs typed by keys, a turn by a drag, by the arrow keys and by itself, the
/// orientations, the size of the box, z Trace, the dialogs, Hide/Show by a click, a parametric graph and Undo.
fn editor_graphs_3d(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.docs.join("graphs-3d.tns");
	let mut doc = Document::new(NewApp::Graphs);
	for edit in [
		Edit::SetVariable {
			problem: 0,
			variable: Variable::new("z5", VarKind::Number, "3"),
		},
		Edit::AddPage {
			at: PageId { problem: 0, page: 1 },
			app: Some(NewApp::Graphs),
		},
		Edit::Graphs3d {
			pane: PaneId { page: 1, ..PANE },
			edit: Edit3d::SetFunction {
				name: "z3".into(),
				expr: nspire_math::parse("x*y").map_err(|e| e.to_string())?,
			},
		},
	] {
		doc.apply(edit).map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path.clone());
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.threed-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let stored = || -> Result<View3d, String> {
		let doc = t.doc.borrow();
		let pane = doc.pane(PANE).map_err(|e| e.to_string())?;
		view_3d(pane.element()).ok_or_else(|| "no 3D view".to_owned())
	};
	let key = |keys: &[&str]| c.h.xdotool(&[&["key"], keys].concat()).map(drop);
	menu("open")?;
	c.wait("3D view", || t.space_view().is_some())?;
	let v = t.space_view().ok_or("no 3D view")?;
	check(v.entry_shown() && v.prompts[0].label() == "z1(x,y)=", || {
		v.prompts[0].label().into()
	})?;
	focus_main(c)?;
	v.entries[0].grab_focus();
	c.h.xdotool(&["type", "--delay", "20", "0.2*(x+y)*(x-y)"])?;
	c.h.pump(150);
	c.h.shot("graphs3d-entry.png")?;
	key(&["Return"])?;
	let drawn = |n: usize| {
		let f = v.faces();
		f.len() == n && f.iter().all(|f| f.1 > 100)
	};
	c.wait("surface drawn", || drawn(1))?;
	check(!v.entry_shown() && v.area.has_focus(), || {
		"Enter hides the entry line".into()
	})?;
	key(&["ctrl+g"])?;
	c.wait("the next name", || {
		v.entry_shown() && v.prompts[0].label() == "z2(x,y)="
	})?;
	c.h.xdotool(&["type", "--delay", "20", "sqrt(16-x*x-y*y)"])?;
	key(&["Return"])?;
	c.wait("dome drawn", || drawn(2))?;
	c.h.pump(150);
	c.h.shot("graphs3d-two.png")?;
	// The other page has z3: a new graph leaves it alone, and Up shows what it is.
	key(&["ctrl+g"])?;
	c.wait("a name free in the problem", || v.prompts[0].label() == "z4(x,y)=")?;
	key(&["Up"])?;
	c.wait("the other page's function", || {
		v.prompts[0].label() == "z3(x,y)=" && v.entries[0].text() == "x*y"
	})?;
	// z5 is a number: Down goes past it, and a new line whose name is taken moves on with its text.
	key(&["Down"])?;
	c.h.xdotool(&["type", "7"])?;
	c.wait("typed", || {
		v.prompts[0].label() == "z4(x,y)=" && v.entries[0].text() == "7"
	})?;
	t.apply(Edit::Graphs3d {
		pane: PaneId { page: 1, ..PANE },
		edit: Edit3d::SetFunction {
			name: "z4".into(),
			expr: nspire_math::parse("x").map_err(|e| e.to_string())?,
		},
	});
	c.wait("the next free name", || {
		v.prompts[0].label() == "z6(x,y)=" && v.entries[0].text() == "7"
	})?;
	key(&["ctrl+g"])?;
	c.wait("the entry line hidden", || !v.entry_shown())?;

	// A drag across a tenth of the page is a tenth of half a turn.
	let (width, height) = (f64::from(v.area.width()), f64::from(v.area.height()));
	let at = |x: f64, y: f64| -> Result<[String; 2], String> {
		let p = gtk::graphene::Point::new(x as f32, y as f32);
		let v = t.space_view().ok_or("no 3D view")?;
		let p = v.area.compute_point(&w.win, &p).ok_or("area position")?;
		Ok([p.x(), p.y()].map(|v| (v.round() as i32).to_string()))
	};
	let mouse = |to: &[String; 2]| c.h.xdotool(&["mousemove", &to[0], &to[1]]).map(drop);
	mouse(&at(width * 0.6, height * 0.6)?)?;
	c.h.xdotool(&["mousedown", "1"])?;
	mouse(&at(width * 0.55, height * 0.6)?)?;
	c.h.pump(50);
	mouse(&at(width * 0.5, height * 0.6)?)?;
	c.h.pump(50);
	c.h.xdotool(&["mouseup", "1"])?;
	let turned = Camera::STANDARD.theta + 0.1 * std::f64::consts::PI;
	c.wait("turned by the drag", || {
		stored()
			.is_ok_and(|s| (s.camera.theta - turned).abs() < 0.02 && (s.camera.phi - Camera::STANDARD.phi).abs() < 0.02)
	})
	.map_err(|e| format!("{e}; {:?}", stored().map(|s| s.camera)))?;
	w.activate("undo");
	c.wait("the turn undone", || {
		stored().is_ok_and(|s| s.camera == Camera::STANDARD)
	})?;
	// Undo draws the page anew.
	let v = t.space_view().ok_or("no 3D view")?;
	let drawn = |n: usize| {
		let f = v.faces();
		f.len() == n && f.iter().all(|f| f.1 > 100)
	};
	check(v.camera() == Camera::STANDARD, || format!("{:?}", v.camera()))?;
	c.wait("both drawn", || drawn(2))?;
	// A function that changes elsewhere changes in the view: 100 is above the box.
	let mut variable = Variable::new("z1", VarKind::Function, "100");
	variable.params = Some("x,y".into());
	t.apply(Edit::SetVariable { problem: 0, variable });
	c.wait("z1 out of the box", || {
		// The page is drawn anew.
		let faces = t.space_view().map(|v| v.faces()).unwrap_or_default();
		faces.iter().any(|f| f.0 == "z1" && f.1 == 0) && faces.iter().any(|f| f.1 > 100)
	})?;
	w.activate("undo");
	let v = t.space_view().ok_or("no 3D view")?;
	c.wait("z1 back in the box", || v.faces().iter().all(|f| f.1 > 100))?;

	// Rotate turns 0.05 a press; Escape ends it and stores the turn once.
	v.area.grab_focus();
	key(&["r"])?;
	c.wait("rotate", || v.tool() == Tool::Rotate)?;
	key(&["Right", "Right", "Up"])?;
	// The document keeps four decimals, as TI.
	let near = |a: Camera, theta: f64, phi: f64| (a.theta - theta).abs() < 1e-4 && (a.phi - phi).abs() < 1e-4;
	let Camera { theta, phi, .. } = Camera::STANDARD;
	c.wait("three presses", || near(v.camera(), theta - 0.1, phi + 0.05))?;
	key(&["Escape"])?;
	c.wait("stored", || {
		stored().is_ok_and(|s| near(s.camera, theta - 0.1, phi + 0.05))
	})?;
	// Undo while it turns takes back the turn before, not one of the places it passes.
	key(&["a"])?;
	c.wait("turns by itself", || v.camera().theta < theta - 0.15)?;
	w.activate("undo");
	c.wait("the arrow keys undone", || {
		stored().is_ok_and(|s| s.camera == Camera::STANDARD)
	})?;
	let v = t.space_view().ok_or("no 3D view")?;
	c.wait("both drawn after Undo", || v.faces().iter().all(|f| f.1 > 100))?;
	v.area.grab_focus();
	key(&["a"])?;
	c.wait("turns again", || v.camera().theta < theta - 0.15)?;
	key(&["Escape"])?;
	// Stored between 0 and a full turn; a slow machine turns past 0.
	let turned = |to: f64| (theta - to).rem_euclid(std::f64::consts::TAU) > 0.15;
	c.wait("stands still", || {
		v.tool() == Tool::Pointer && stored().is_ok_and(|s| turned(s.camera.theta))
	})?;
	key(&["z"])?;
	c.wait("from above", || near(v.camera(), 0.0, std::f64::consts::FRAC_PI_2))?;
	key(&["o", "greater"])?;
	c.wait("magnified", || {
		near(v.camera(), theta, phi) && v.camera().distance < Camera::STANDARD.distance
	})?;
	key(&["less"])?;
	c.wait("as before", || v.camera() == Camera::STANDARD)?;

	menu("z-trace")?;
	c.wait("trace", || v.tool() == Tool::Trace && v.readout.label() == "z=0")?;
	key(&["shift+Up"])?;
	c.wait("half a unit up", || v.readout.label() == "z=0.5")?;
	c.h.pump(150);
	c.h.shot("graphs3d-trace.png")?;
	key(&["Escape"])?;
	c.wait("height kept", || {
		!v.readout.is_visible() && stored().is_ok_and(|s| s.trace.z == 0.5)
	})?;

	// A dialog keeps itself open on a range TI refuses.
	menu("range-settings")?;
	let field = |name: &str, text: &str| -> Result<(), String> {
		let (dialog, _) = c.h.dialog("3D Range Settings", 5)?;
		let e = find_named(dialog.upcast_ref(), name).and_downcast::<gtk::Entry>();
		e.ok_or_else(|| format!("no field {name}"))?.set_text(text);
		Ok(())
	};
	field("xmin", "9")?;
	c.h.shot("graphs3d-range.png")?;
	c.h.answer("3D Range Settings", "OK")?;
	c.h.answer("Error", "OK")?;
	field("xmin", "-2")?;
	field("xmax", "2")?;
	c.h.answer("3D Range Settings", "OK")?;
	c.wait("range stored", || {
		stored().is_ok_and(|s| (s.space.min[0], s.space.max[0], s.space.step[0]) == (-2.0, 2.0, 0.5))
	})
	.map_err(|e| format!("{e}; {:?}", stored().map(|s| s.space)))?;
	c.wait("drawn in the new range", || drawn(2))?;
	w.activate("undo");
	c.wait("range undone", || stored().is_ok_and(|s| s.space.min[0] == -5.0))?;
	let v = t.space_view().ok_or("no 3D view")?;
	c.wait("both drawn again", || v.faces().iter().all(|f| f.1 > 100))?;
	// Attributes asks for a graph by a click; at the near corner of the box that is z1.
	menu("pick-attributes")?;
	let spot = stored()?.space.place([4.0, -4.0, 0.0]);
	let ([x, y], _) = v.camera().view(width, height).project(spot);
	mouse(&at(x, y)?)?;
	c.h.xdotool(&["click", "1"])?;
	{
		let (dialog, _) = c.h.dialog("Attributes of z1", 5)?;
		let format = find_named(dialog.upcast_ref(), "format").and_downcast::<gtk::DropDown>();
		format.ok_or("no format")?.set_selected(2);
	}
	c.h.shot("graphs3d-attributes.png")?;
	c.h.answer("Attributes of z1", "OK")?;
	c.wait("wire only", || {
		stored().is_ok_and(|s| s.graphs[0].look.format == Format3d::Wire)
	})?;

	menu("pick-conditions")?;
	c.h.xdotool(&["click", "1"])?;
	{
		let (dialog, _) = c.h.dialog("Conditional Attributes", 5)?;
		let line = find_named(dialog.upcast_ref(), "line-color").and_downcast::<gtk::Entry>();
		line.ok_or("no line colour")?.set_text("7");
	}
	c.h.answer("Conditional Attributes", "OK")?;
	c.wait("red lines", || {
		stored().is_ok_and(|s| s.graphs[0].conditions.line == "7")
	})?;

	menu("box")?;
	menu("projection")?;
	c.wait("no box, perspective", || {
		stored().is_ok_and(|s| !s.show.frame && s.camera.perspective)
	})?;
	c.h.pump(150);
	c.h.shot("graphs3d-perspective.png")?;

	// A click hides the dome, which covers the middle of the page.
	menu("hide-show")?;
	menu("view-z")?;
	c.h.pump(200);
	let middle = at(width * 0.5, height * 0.4)?;
	mouse(&middle)?;
	c.h.xdotool(&["click", "1"])?;
	c.wait("the dome hidden", || {
		stored().is_ok_and(|s| s.graphs.iter().map(|g| g.visible).collect::<Vec<_>>() == [true, false])
	})?;
	key(&["Escape"])?;
	c.h.xdotool(&["click", "3"])?;
	c.h.pump(400);
	c.h.shot("graphs3d-context.png")?;
	key(&["Escape"])?;
	menu("delete-all")?;
	c.h.answer("Delete all", "Yes")?;
	focus_main(c)?;
	c.wait("empty", || v.faces().is_empty())?;
	w.activate("undo");
	c.wait("both back", || t.space_view().is_some_and(|v| v.faces().len() == 2))?;

	// Back to 2D and again to 3D: the page keeps its graphs.
	menu("graphing")?;
	c.wait("2D view", || t.graphs_view().is_some() && t.space_view().is_none())?;
	menu("open")?;
	c.wait("3D view", || t.space_view().is_some())?;
	menu("plane-geometry")?;
	c.wait("Plane Geometry", || {
		t.geometry_view().is_some() && t.space_view().is_none()
	})?;
	menu("open")?;
	c.wait("3D view again", || t.space_view().is_some_and(|v| v.faces().len() == 2))?;
	let v = t.space_view().ok_or("no 3D view")?;
	check(!v.entry_shown(), || {
		"a page with 3D graphs opens without the entry line".into()
	})?;
	// Enter goes from row to row of a parametric graph and draws it from the last one.
	menu("parametric")?;
	let prompts = || v.prompts.each_ref().map(|p| p.label().to_string());
	c.wait("three rows", || {
		v.entry_shown() && prompts() == ["xp1(t,u)=", "yp1(t,u)=", "zp1(t,u)="]
	})?;
	for (row, expr) in ["(3+cos(u))*cos(t)", "(3+cos(u))*sin(t)", "sin(u)"]
		.into_iter()
		.enumerate()
	{
		c.wait("the next row", || v.entries[row].has_focus())?;
		c.h.xdotool(&["type", "--delay", "20", expr])?;
		if row == 2 {
			c.h.shot("graphs3d-parametric-entry.png")?;
		}
		key(&["Return"])?;
	}
	c.wait("a torus drawn", || {
		let f = v.faces();
		f.len() == 3 && f[2].0 == "xp1" && f[2].1 >= 400
	})
	.map_err(|e| format!("{e}; {:?}", v.faces()))?;
	c.h.pump(150);
	c.h.shot("graphs3d-torus.png")?;
	key(&["ctrl+g"])?;
	c.wait("the next names", || prompts()[0] == "xp2(t,u)=")?;
	key(&["Up"])?;
	c.wait("the torus in the entry line", || {
		prompts()[2] == "zp1(t,u)=" && v.entries[2].text() == "sin(u)"
	})?;
	v.ranges_button.emit_clicked();
	{
		let (dialog, _) = c.h.dialog("3D Plot Parameters", 5)?;
		let umax = find_named(dialog.upcast_ref(), "umax").and_downcast::<gtk::Entry>();
		let umax = umax.ok_or("no umax")?;
		check(umax.text() == "3.141593", || umax.text().into())?;
		umax.set_text("2*π");
	}
	c.h.answer("3D Plot Parameters", "OK")?;
	let whole = || {
		stored().is_ok_and(|s| {
			matches!(s.graphs[2].body, Body3d::Parametric { ranges, .. }
				if ranges.iter().all(|r| (r[1] - std::f64::consts::TAU).abs() < 1e-6))
		})
	};
	c.wait("the whole torus", whole)?;
	v.entries[0].grab_focus();
	key(&["Return"])?;
	c.wait("entered again", || !v.entry_shown())?;
	check(whole(), || "Enter keeps the parameters".into())?;
	while stored()?.graphs.len() > 2 {
		w.activate("undo");
		c.h.pump(50);
	}
	c.wait("two graphs again", || {
		t.space_view()
			.is_some_and(|v| v.faces().iter().filter(|f| f.1 > 100).count() == 2)
	})?;
	let v = t.space_view().ok_or("no 3D view")?;
	menu("background")?;
	{
		let (dialog, _) = c.h.dialog("Background Color", 5)?;
		let colour = find_named(dialog.upcast_ref(), "color").and_downcast::<gtk::DropDown>();
		let light_grey = palette().position(|p| p.1 == 0xE0E0E0).ok_or("no light grey")?;
		colour.ok_or("no colours")?.set_selected(light_grey as u32);
	}
	c.h.answer("Background Color", "OK")?;
	c.wait("grey page", || stored().is_ok_and(|s| s.background == 0xE0E0E0))?;
	c.wait("black on grey", || v.area.color() == gtk::gdk::RGBA::BLACK)?;
	c.h.pump(150);
	c.h.shot("graphs3d-background.png")?;
	menu("settings")?;
	c.h.answer("Graphs & Geometry Settings", "Cancel")?;

	menu("insert-slider")?;
	c.h.answer("Slider Settings", "OK")?;
	c.wait("a slider", || v.sliders.controls().len() == 1)?;
	c.h.pump(200);
	c.h.shot("graphs3d-slider.png")?;
	key(&["Return"])?;
	w.activate("undo");
	c.wait("no slider", || {
		t.space_view().is_some_and(|v| v.sliders.controls().is_empty())
	})?;
	let v = t.space_view().ok_or("no 3D view")?;
	c.wait("both graphs", || v.faces().iter().filter(|f| f.1 > 100).count() == 2)?;

	t.apply(Edit::SetSetting {
		name: "readOnlyMode".into(),
		value: "1".into(),
	});
	let v = t.space_view().ok_or("no 3D view")?;
	c.wait("read-only", || t.is_read_only() && !v.check.is_sensitive())?;
	let before = stored()?;
	v.entries[0].set_text("9");
	v.entries[0].emit_activate();
	menu("delete-all")?;
	v.area.grab_focus();
	key(&["x"])?;
	let (theta, phi) = (std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
	c.wait("a read-only page turns", || near(v.camera(), theta, phi))?;
	c.h.pump(200);
	check(stored()? == before && c.h.window("Delete all").is_none(), || {
		"a read-only page changed".into()
	})?;
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)?;
	std::fs::remove_file(&path).map_err(|e| e.to_string())
}
