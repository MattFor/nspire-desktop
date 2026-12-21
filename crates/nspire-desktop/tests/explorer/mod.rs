//! The Content Explorer at its limits: folders with thousands of files and a handheld that leaves during a
//! transfer.

use super::*;

/// The cases of this file.
pub(super) const TESTS: &[(&str, Test)] = &[
	("explorer_many_files", explorer_many_files),
	("explorer_unplugged_in_transfer", explorer_unplugged_in_transfer),
];

/// Files in the big folders.
const MANY: usize = 2000;

/// A folder with 2000 documents opens, selects and filters at once, on the computer and on the handheld.
fn explorer_many_files(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	c.connect()?;
	let folder = c.docs.join("many");
	std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
	let sim = c.sim();
	sim.add_dir("/Many").map_err(|e| e.to_string())?;
	for i in 0..MANY {
		let name = format!("doc-{i:04}.tns");
		std::fs::write(folder.join(&name), b"x").map_err(|e| e.to_string())?;
		sim.add_file(&format!("/Many/{name}"), b"x")
			.map_err(|e| e.to_string())?;
	}
	// CPU time, so a busy machine does not fail it; about 0.1 s each in a debug build.
	let within = |what: &str, f: &dyn Fn() -> Result<(), String>| -> Result<(), String> {
		let at = CpuInstant::now();
		f()?;
		let took = at.elapsed();
		check(took < Duration::from_secs(2), || format!("{what}: {took:?}"))
	};
	for (pane, at) in [
		(&w.computer, Location::Folder(Place::Computer(folder.clone()))),
		(&w.handheld, c.handheld_at("/Many")),
	] {
		let name = format!("{:?}", pane.side);
		within(&format!("{name}: opened"), &|| {
			w.navigate(pane, at.clone());
			c.wait("2000 rows", || pane.location() == at && pane.rows().len() == MANY)
		})?;
		w.set_active(pane.side);
		pane.view.grab_focus();
		within(&format!("{name}: all selected"), &|| {
			w.activate("select-all");
			c.wait("2000 selected", || pane.selected().len() == MANY)?;
			c.h.pump(1);
			Ok(())
		})?;
		within(&format!("{name}: one selected"), &|| {
			pane.select_names(&["doc-1999.tns"]);
			c.h.pump(1);
			check(pane.selected().len() == 1, || "one row".into())
		})?;
		c.h.shot(&format!("explorer-many-{name}.png").to_lowercase())?;
	}
	Ok(())
}

/// The handheld is unplugged inside a file, in both directions: the transfer ends with TI's message, the computer
/// keeps no part of the file, and the handheld works again once it is back.
fn explorer_unplugged_in_transfer(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	if w.selected_handheld().is_none() {
		c.connect()?;
	}
	let big: Vec<u8> = (0..200 * 1024u32).map(|i| (i * 7 % 251) as u8).collect();
	std::fs::write(c.docs.join("leave.tns"), &big).map_err(|e| e.to_string())?;
	c.sim().add_file("/leave-hh.tns", &big).map_err(|e| e.to_string())?;
	let old = b"the older copy".to_vec();
	std::fs::write(c.docs.join("leave-hh.tns"), &old).map_err(|e| e.to_string())?;
	for (from, name, to) in [
		(&w.computer, "leave.tns", Side::Handheld),
		(&w.handheld, "leave-hh.tns", Side::Computer),
	] {
		if w.selected_handheld().is_none() {
			c.connect()?;
		}
		c.go(&w.handheld, c.handheld_root())?;
		c.go(&w.computer, Location::Folder(Place::Computer(c.docs.clone())))?;
		c.select(from, &[name])?;
		w.activate("copy");
		w.set_active(to);
		let fault = nspire_sim::Fault::DisconnectAfterBytes(100_000);
		if to == Side::Computer {
			w.activate("paste");
			c.wait("the Replace question", || c.h.window("Warning").is_some())?;
			c.sim().inject(fault);
			c.h.answer("Warning", "Yes")?;
		} else {
			c.sim().inject(fault);
			w.activate("paste");
		}
		c.h.wait("the transfer ended", 30, || {
			c.h.window("Error").is_some() && c.h.window("Copying 1 of 1").is_none()
		})?;
		let text = c.h.answer("Error", "OK")?;
		check(text.contains(errors::NOT_RESPONDING), || format!("{name}: {text}"))?;
		c.sim().clear_faults();
		c.backend.detach(PORT);
		c.wait("unplugged", || w.selected_handheld().is_none())?;
		c.sim().plug();
	}
	check(std::fs::read(c.docs.join("leave-hh.tns")).ok() == Some(old), || {
		"the older copy on the computer changed".into()
	})?;
	c.connect()?;
	c.go(&w.handheld, c.handheld_at("/School"))?;
	c.wait("the handheld lists again", || !w.handheld.rows().is_empty())
}
