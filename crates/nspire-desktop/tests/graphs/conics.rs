//! Analyze Graph ▸ Analyze Conics.

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// Every item on an ellipse, a hyperbola and a circle; an item a conic does not have does nothing; a number waits for
/// its place; all of it follows the graph, a function's parabola too.
pub fn editor_graphs_conics(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let open = w.document_titles().len();
	let path = c.h.home.join("graphs-conics.tns");
	let mut doc = Document::new(NewApp::Graphs);
	let equation = |name: &str, text: &str, form: &str| Edit::Graphs {
		pane: PANE,
		edit: GraphsEdit::SetEquation {
			name: name.into(),
			relation: nspire_math::parse(text).expect("parses"),
			form: form.into(),
		},
	};
	for (name, text, form) in [
		("e1", "(x-1)^2/4^2+(y-0)^2/2^2=1", "ellip_center(1,4,0,2)"),
		("e2", "(x+5)^2+(y-3)^2=2^2", "cir_center((\u{2212}5),3,2)"),
	] {
		doc.apply(equation(name, text, form)).map_err(|e| e.to_string())?;
	}
	std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	w.open_computer_document(path);
	c.wait("opened", || w.document_titles().len() == open + 1)?;
	let t = tab(c)?;
	let view = || t.graphs_view().ok_or_else(|| "no Graphs view".to_owned());
	let menu = |cmd: &str| {
		gtk::prelude::WidgetExt::activate_action(&w.win, "win.graphs-menu", Some(&cmd.to_variant()))
			.map_err(|e| e.to_string())
	};
	let texts = || view().map(|v| v.conic_texts()).unwrap_or_default();
	let v = view()?;
	v.show_entry(false, true);
	c.h.pump(300);
	// The top of the ellipse: every item it has, in the menu's order.
	for (n, (item, shown)) in [
		("conic-center", "Center (1, 0) label (1, 0)"),
		(
			"conic-vertices",
			"Vertices (5, 0) (\u{2212}3, 0) label (5, 0) label (\u{2212}3, 0)",
		),
		(
			"conic-foci",
			"Foci (4.4641, 0) (\u{2212}2.4641, 0) label (2*√(3)+1, 0) label (1-2*√(3), 0)",
		),
		("conic-axes", "Axes y=0 x=1"),
		("conic-directrix", "Directrix x=8*√(3)/3+1 x=1-8*√(3)/3"),
		(
			"conic-latus-rectum",
			"LatusRectum (\u{2212}2.4641, 1)-(\u{2212}2.4641, \u{2212}1) (4.4641, 1)-(4.4641, \u{2212}1) label 2 u label 2 u",
		),
	]
	.into_iter()
	.enumerate()
	{
		menu(item)?;
		view()?.click_at(1.0, 2.0);
		c.wait(item, || texts().len() == n + 1)
			.map_err(|e| format!("{e}: {:?}", texts()))?;
		c.h.pump(100);
		let got = texts().pop().unwrap_or_default();
		check(got == shown, || format!("{item}: {got}"))?;
	}
	for item in ["conic-asymptotes", "conic-radius"] {
		menu(item)?;
		view()?.click_at(1.0, 2.0);
		c.h.pump(100);
		check(texts().len() == 6, || format!("{item}: {:?}", texts()))?;
	}
	// The radius and the eccentricity: the second click or Enter places the number.
	menu("conic-radius")?;
	view()?.click_at(-5.0, 1.0);
	c.h.pump(100);
	check(texts().len() == 6, || "the number waits for its place".into())?;
	view()?.click_at(-8.0, -1.0);
	c.wait("the radius", || {
		texts()
			.last()
			.is_some_and(|t| t == "Radius (\u{2212}5, 3) (\u{2212}5, 1) (\u{2212}5, 3)-(\u{2212}5, 1) 2")
	})
	.map_err(|e| format!("{e}: {:?}", texts()))?;
	menu("conic-eccentricity")?;
	view()?.click_at(1.0, 2.0);
	focus_main(c)?;
	view()?.area.grab_focus();
	c.h.xdotool(&["key", "Return"])?;
	c.wait("the eccentricity", || {
		texts().last().is_some_and(|t| t == "Eccentricity √(3)/2")
	})
	.map_err(|e| format!("{e}: {:?}", texts()))?;
	c.h.xdotool(&["key", "Escape"])?;
	view()?.set_attributes("e2".into(), vec![("apth", 1), ("apst", 2)], None);
	c.h.pump(200);
	c.h.shot("graphs-conics.png")?;
	// A page with a hyperbola and a parabola, each with all its parts, for a look in TI's software.
	if let Some(out) = std::env::var_os("NSPIRE_EDITOR_OUT") {
		let kept = t.doc.borrow().save().map_err(|e| e.to_string())?;
		for (name, text, form, at, items) in [
			(
				"e3",
				"(x-1)^2/2^2-(y+1)^2/1^2=1",
				"hyp_e_w(1,2,(\u{2212}1),1)",
				[3.0, -1.0],
				&[
					"center",
					"vertices",
					"foci",
					"axes",
					"directrix",
					"asymptotes",
					"latus-rectum",
				][..],
			),
			(
				"e4",
				"y=1*(x+6)^2-5",
				"par_vtx_x(1,(\u{2212}6),(\u{2212}5))",
				[-6.0, -5.0],
				&["vertices", "foci", "axes", "directrix", "latus-rectum"][..],
			),
		] {
			check(t.apply_from(equation(name, text, form), Some(PANE)), || name.into())?;
			view()?.reload();
			for item in items {
				let n = texts().len();
				menu(&format!("conic-{item}"))?;
				view()?.click_at(at[0], at[1]);
				c.wait(item, || texts().len() == n + 1)
					.map_err(|e| format!("{name} {e}: {:?}", texts()))?;
			}
			menu("conic-eccentricity")?;
			view()?.click_at(at[0], at[1]);
			view()?.click_at(at[0], at[1] + 5.0);
			c.h.pump(100);
		}
		c.h.shot("graphs-conics-all.png")?;
		let made = t.doc.borrow().save().map_err(|e| e.to_string())?;
		let out = std::path::PathBuf::from(out);
		std::fs::write(out.join("graphs-conics.tns"), kept).map_err(|e| e.to_string())?;
		std::fs::write(out.join("graphs-conics-all.tns"), made).map_err(|e| e.to_string())?;
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
		return c.wait("closed", || w.document_titles().len() == open);
	}
	// Another ellipse under the same name: its parts go with it.
	let edit = equation("e1", "(x-1)^2/5^2+(y-1)^2/3^2=1", "ellip_center(1,5,1,3)");
	check(t.apply_from(edit, Some(PANE)), || "redefined".into())?;
	view()?.reload();
	c.wait("the parts follow", || {
		let t = texts();
		t.first().is_some_and(|t| t == "Center (1, 1) label (1, 1)")
			&& t.last().is_some_and(|t| t == "Eccentricity 4/5")
	})
	.map_err(|e| format!("{e}: {:?}", texts()))?;
	// Saved as TI makes them.
	let xml = {
		let doc = t.doc.borrow();
		let bytes = doc.save().map_err(|e| e.to_string())?;
		let back = Document::open(&bytes).map_err(|e| e.to_string())?;
		back.problem(0).map_err(|e| e.to_string())?.element().to_xml()
	};
	for part in [
		"conic_ctr",
		"conic_foci",
		"conic_saxes",
		"conic_latusr",
		"conic_srad",
		"conic_nrad",
		"conic_ecc",
	] {
		check(xml.contains(&format!("<gg:{part}>")), || format!("no {part}"))?;
	}
	w.activate("close-document");
	c.h.answer("Save Document", "No")?;
	c.wait("closed", || w.document_titles().len() == open)
}
