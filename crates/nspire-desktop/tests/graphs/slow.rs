//! Pages whose graphs take long to work out.

use std::cell::Cell;
use std::time::{Duration, Instant};

use super::*;

const PANE: PaneId = PaneId {
	problem: 0,
	page: 0,
	pane: 0,
};

/// CPU time of this thread, which other programs on the machine do not change.
fn cpu() -> Duration {
	let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
	let ns = stat.split_whitespace().next().and_then(|n| n.parse().ok());
	Duration::from_nanos(ns.unwrap_or(0))
}

/// Runs the main loop until `done` and returns the most CPU time one turn of it took. How long it all takes says
/// nothing on a busy machine: the limit only ends a test that would never end.
fn longest_turn(done: impl Fn() -> bool) -> Duration {
	let ctx = gtk::glib::MainContext::default();
	let end = Instant::now() + Duration::from_secs(300);
	let mut longest = Duration::ZERO;
	while Instant::now() < end && !done() {
		let start = cpu();
		if ctx.iteration(false) {
			longest = longest.max(cpu() - start);
		} else {
			std::thread::sleep(Duration::from_millis(2));
		}
	}
	longest
}

fn relations(n: usize, text: impl Fn(usize) -> String) -> Result<Vec<Edit>, String> {
	let relation = |i| {
		let relation = nspire_math::parse(&text(i)).map_err(|e| e.to_string())?;
		let edit = GraphsEdit::SetRelation { name: None, relation };
		Ok(Edit::Graphs { pane: PANE, edit })
	};
	(0..n).map(relation).collect()
}

fn functions(texts: [String; 2]) -> Result<Vec<Edit>, String> {
	let function = |(i, text): (usize, &String)| {
		let expr = nspire_math::parse(text).map_err(|e| e.to_string())?;
		let name = format!("f{}", i + 1);
		let edit = GraphsEdit::SetFunction { name, expr };
		Ok(Edit::Graphs { pane: PANE, edit })
	};
	texts.iter().enumerate().map(function).collect()
}

/// A page with costly relations or functions pans without a stop of the window: a thread makes the pictures, and the
/// next pan stops it.
pub fn editor_graphs_slow(c: &Ctx) -> Result<(), String> {
	let w = &c.w;
	let sum = |n: usize, term: &dyn Fn(usize) -> String| (1..=n).map(term).collect::<Vec<_>>().join("+");
	let long = |i: usize| format!("{}<={i}", sum(900, &|k| format!("sin({k}*x*y)")));
	let shifted = [
		sum(300, &|k| format!("sin({k}*x)/{k}")),
		format!("({})/100", sum(100, &|k| format!("f1(x+{k})"))),
	];
	for (what, edits) in [
		("99 circles", relations(99, |i| format!("x^2+y^2<={}", i + 1))?),
		("10 relations of 900 terms", relations(10, long)?),
		(
			"99 relations of dots",
			relations(99, |i| format!("sin({}*x*y)>0", i + 1000))?,
		),
		("a sum of 100 functions", functions(shifted)?),
	] {
		let mut doc = Document::new(NewApp::Graphs);
		for e in edits {
			doc.apply(e).map_err(|e| e.to_string())?;
		}
		let path = c.h.home.join("graphs-slow.tns");
		std::fs::write(&path, doc.save().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
		let open = w.document_titles().len();
		w.open_computer_document(path);
		c.wait("opened", || w.document_titles().len() == open + 1)?;
		let t = tab(c)?;
		// A page that is not on the screen yet has nothing to work out.
		c.wait("the page", || {
			t.graphs_view()
				.is_some_and(|v| v.area.is_mapped() && v.area.width() > 1)
		})?;
		let v = t.graphs_view().ok_or("no Graphs view")?;
		let mut longest = Duration::ZERO;
		for _ in 0..3 {
			let mut window = v.window();
			window.xmin += 0.5;
			window.xmax += 0.5;
			v.set_window(window);
			let until = Instant::now() + Duration::from_millis(400);
			longest = longest.max(longest_turn(|| Instant::now() > until));
		}
		let start = Instant::now();
		// Done is done for good: a new layout or a late answer of the engine starts the work again.
		let busy = Cell::new(start);
		longest = longest.max(longest_turn(|| {
			if !v.is_drawn() {
				busy.set(Instant::now());
			}
			busy.get().elapsed() > Duration::from_millis(300)
		}));
		println!(
			"{what}: {longest:?} in one turn, all drawn after {:?}",
			busy.get() - start
		);
		check(v.is_drawn(), || format!("{what}: still at work"))?;
		c.h.shot(&format!("graphs-slow-{}.png", what.replace(' ', "-")))?;
		check(longest < Duration::from_secs(2), || {
			format!("{what}: the window stopped for {longest:?}")
		})?;
		check(v.relation_shapes().iter().all(|s| s.0 + s.1 > 0), || {
			format!("{what}: {:?}", v.relation_shapes())
		})?;
		w.activate("close-document");
		c.h.answer("Save Document", "No")?;
		c.wait("closed", || w.document_titles().len() == open)?;
	}
	Ok(())
}
