//! Shade P Value in the dialogs of the Stat Tests.

use super::*;
use nspire_doc::apps::StatCurve;
use nspire_doc::sym::{VarKind, Variable};

/// t Test on a column with Shade P Value checked: the results, the test's variables and a Data & Statistics pane
/// with the shaded curve come as one undo step; new values of the variables move the page.
pub fn editor_lists_shade_p_value(c: &Ctx) -> Result<(), String> {
	let mut doc = Document::new(NewApp::Lists);
	for row in 1..=3u32 {
		let cell = Cell {
			row,
			formula: row.to_string(),
			data: row.to_string(),
		};
		let edit = ListsEdit::SetCell { column: 0, cell };
		doc.apply(Edit::Lists { pane: PANE, edit }).map_err(|e| e.to_string())?;
	}
	let bytes = doc.save().map_err(|e| e.to_string())?;
	open_timed(c, "sheet-p-value.tns", &bytes, |t| t.lists_view().is_some())?;
	let t = tab(c)?;
	let v = t.lists_view().ok_or("lists")?;
	v.select(Selection::at(Pos::new(0, 1)));
	crate::activate_with(c, "lists-menu", "stat:tTest")?;
	let (stage, _) = c.h.dialog("t Test", 10)?;
	crate::common::find_button(stage.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	c.wait("the form", || {
		c.h.dialog("t Test", 1)
			.is_ok_and(|(d, _)| crate::find_named(d.upcast_ref(), "Draw:").is_some())
	})?;
	let (dlg, _) = c.h.dialog("t Test", 10)?;
	let named = |name: &str| crate::find_named(dlg.upcast_ref(), name).ok_or_else(|| format!("no {name}"));
	let field = named("μ0:")?;
	let entry = field.clone().downcast::<gtk::Entry>().ok();
	entry
		.or_else(|| field.first_child().and_downcast::<gtk::Entry>())
		.ok_or("μ0: is no entry")?
		.set_text("1");
	let draw = named("Draw:")?.downcast::<gtk::CheckButton>().map_err(|_| "Draw")?;
	check(
		draw.label().as_deref() == Some("Shade P Value") && !draw.is_active(),
		|| format!("{:?}", draw.label()),
	)?;
	draw.set_active(true);
	c.h.pump(100);
	c.h.shot("lists-p-value-form.png")?;
	crate::common::find_button(dlg.upcast_ref(), "OK")
		.ok_or("OK")?
		.emit_clicked();
	let curve = || -> Option<StatCurve> {
		let doc = t.doc.borrow();
		match doc.pane(PaneId { pane: 1, ..PANE }).ok()?.app().ok()? {
			App::DataStats(d) => d.plots.first()?.curves.first().cloned(),
			_ => None,
		}
	};
	let held = || -> Vec<(String, String)> {
		let vars = t.doc.borrow().problem(0).map(|p| p.variables()).unwrap_or_default();
		let own = vars.into_iter().filter(|v| v.name.starts_with("zzz_p"));
		own.map(|v| (v.name, v.value)).collect()
	};
	c.wait("the test's page", || curve().is_some())
		.map_err(|e| format!("{e}: {} panes, {:?}", t.pane_count(), held()))?;
	let test = curve().ok_or("curve")?;
	check(
		test.subtype == 19 && test.label == "t = 1.7321\nPVal = 0.2254" && test.hypothesis() == Some("zzz_p4"),
		|| format!("{test:?}"),
	)?;
	let values: Vec<String> = held().into_iter().map(|v| v.1).collect();
	check(values == ["1", "{1,2,3}", "1", "0"], || format!("{:?}", held()))?;
	let xml = || {
		let doc = t.doc.borrow();
		doc.pane(PANE).map(|p| p.element().to_xml()).unwrap_or_default()
	};
	let link = "<tb:functionName>tTest</tb:functionName><tb:symbolNames> zzz_p1 zzz_p2 zzz_p3 zzz_p4</tb:symbolNames><tb:paramValues> 1 a[] 1 0</tb:paramValues><tb:numberOfParams>4</tb:numberOfParams><tb:statIndex>16</tb:statIndex><tb:stat>0</tb:stat></tb:dnsLink><tb:formula>=tTest(1,a[],1,0): CopyVar Stat., Stat1.</tb:formula>";
	check(xml().contains(link), xml)?;
	let drawn = |line: &'static str| {
		let t = t.clone();
		move || {
			t.datastats_view().is_some_and(|v| {
				let (areas, texts) = v.curve_drawn();
				areas == 2 && texts.iter().any(|x| x.contains(line))
			})
		}
	};
	t.set_active(1);
	c.wait("both tails shaded", drawn("PVal = 0.2254"))?;
	c.h.pump(300);
	c.h.shot("lists-p-value.png")?;
	t.apply(Edit::SetVariable {
		problem: 0,
		variable: Variable::new("zzz_p1", VarKind::Function, "0"),
	});
	c.wait("the page follows its variables", drawn("t = 3.4641"))?;
	t.undo();
	t.undo();
	c.wait("one undo takes the test back", || {
		t.pane_count() == 1 && held().is_empty()
	})?;
	check(!xml().contains("dnsLink"), xml)?;
	close_unsaved(c)
}
