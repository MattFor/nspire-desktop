//! A random walk over the document side of the app: menu items, keys, clicks and dialogs in any order. The app must
//! stay up, every state must save and open again, and undo and redo must come back to the same document.
//! `NSPIRE_WALK_SEED` and `NSPIRE_WALK_STEPS` choose the walk; the log names each step before it runs.

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("walk_documents", walk_documents)];

struct Rng(u64);
impl Rng {
	fn below(&mut self, n: usize) -> usize {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(self.0 >> 33) as usize % n.max(1)
	}
	fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
		&of[self.below(of.len())]
	}
}

/// Actions that leave the document: files, the handheld, the web, the end of the app.
const OUTSIDE: &[&str] = &[
	"open",
	"save",
	"save-as",
	"quit",
	"visit-ti",
	"install-os",
	"check-os-update",
	"save-to-handheld",
	"save-to-computer",
	"capture",
	"capture-window",
	"tiles",
	"delete",
	"rename",
	"new-folder",
	"ce-open",
	"up",
	"print",
	"recent",
	"open-recent",
	"close-document",
	"python-install",
	"about",
	"help",
	"shortcuts",
	"document",
];

const KEYS: &[&str] = &[
	"Return",
	"Return",
	"Tab",
	"Escape",
	"Left",
	"Right",
	"Up",
	"Down",
	"BackSpace",
	"Delete",
	"Home",
	"End",
	"Page_Down",
	"Page_Up",
	"shift+Left",
	"shift+Right",
	"shift+Down",
	"shift+Up",
	"ctrl+z",
	"ctrl+z",
	"ctrl+y",
	"ctrl+c",
	"ctrl+x",
	"ctrl+v",
	"ctrl+a",
	"ctrl+t",
	"ctrl+g",
	"ctrl+Right",
	"ctrl+Left",
	"space",
	"shift+Tab",
	"ctrl+Return",
	"F2",
	"F9",
];

const TEXTS: &[&str] = &[
	"1",
	"2",
	"x",
	"a",
	"=",
	"(",
	")",
	"+",
	"-",
	"*",
	"/",
	"^",
	",",
	"{1,2,3}",
	"a:=3",
	"sin(x)",
	"x^2",
	"f1(x)",
	"b1",
	"=a1+1",
	"=xs^2",
	"\"t",
	"{",
	"}",
	"[",
	"]",
	"|",
	"<",
	">",
	"9999999999",
	".",
	"1e300",
	"solve(x^2=2,x)",
	"'",
	":",
	"for ",
	"If x>1 Then",
	"print(1)",
	"seq(k,k,1,50)",
	"xs",
	"ys",
	"_m",
	"@",
	"#",
	"\\",
	"e^(x)",
	"1/0",
	"y=x",
];

fn items(m: &gtk::gio::MenuModel, out: &mut Vec<(String, Option<glib::Variant>)>) {
	for i in 0..m.n_items() {
		if let Some(a) = m
			.item_attribute_value(i, gtk::gio::MENU_ATTRIBUTE_ACTION, Some(glib::VariantTy::STRING))
			.and_then(|v| v.get::<String>())
		{
			out.push((a, m.item_attribute_value(i, gtk::gio::MENU_ATTRIBUTE_TARGET, None)));
		}
		for link in [gtk::gio::MENU_LINK_SECTION, gtk::gio::MENU_LINK_SUBMENU] {
			if let Some(sub) = m.item_link(i, link) {
				items(&sub, out);
			}
		}
	}
}

fn buttons(w: &gtk::Widget, out: &mut Vec<gtk::Button>) {
	if let Some(b) = w.downcast_ref::<gtk::Button>()
		&& b.is_sensitive()
		&& b.is_visible()
	{
		out.push(b.clone());
	}
	let mut c = w.first_child();
	while let Some(ch) = c {
		buttons(&ch, out);
		c = ch.next_sibling();
	}
}

/// The front dialog: a modal window that shows.
fn dialog() -> Option<gtk::Window> {
	gtk::Window::list_toplevels()
		.into_iter()
		.filter_map(|w| w.downcast::<gtk::Window>().ok())
		.rfind(|w| w.is_visible() && w.is_modal())
}

/// Pumps `ms` and returns the most CPU time one turn of the main loop took.
fn turn(ms: u64) -> Duration {
	let ctx = glib::MainContext::default();
	let end = std::time::Instant::now() + Duration::from_millis(ms);
	let mut longest = Duration::ZERO;
	while std::time::Instant::now() < end {
		let start = nspire_test::CpuInstant::now();
		if ctx.iteration(false) {
			longest = longest.max(start.elapsed());
		} else {
			std::thread::sleep(Duration::from_millis(1));
		}
	}
	longest
}

fn walk_documents(c: &Ctx) -> Result<(), String> {
	let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
	let seed = env("NSPIRE_WALK_SEED", 1);
	let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
	let mut faults: Vec<String> = Vec::new();
	let mut menubar = Vec::new();
	if let Some(m) = c.h.app.menubar() {
		items(&m, &mut menubar);
	}
	let steps = env("NSPIRE_WALK_STEPS", 400);
	close_documents(c, &[]);
	c.w.new_document();
	// `NSPIRE_WALK_DOCS`: folders of documents; the walk opens a copy of another one every 100 steps.
	let mut docs: Vec<PathBuf> = std::env::var_os("NSPIRE_WALK_DOCS")
		.iter()
		.flat_map(std::env::split_paths)
		.filter_map(|d| std::fs::read_dir(d).ok())
		.flatten()
		.filter_map(|e| e.ok().map(|e| e.path()))
		.filter(|p| p.extension().is_some_and(|x| x == "tns"))
		.collect();
	docs.sort();
	for n in 0..steps {
		if n % 100 == 0 && !docs.is_empty() {
			let from = rng.pick(&docs).clone();
			println!("{n}: open {}", from.display());
			close_dialogs(c);
			close_documents(c, &[]);
			let to = c.docs.join(format!("walk-{n}.tns"));
			std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
			let open = c.w.document_titles().len();
			c.w.open_computer_document(to);
			if c.h.wait("opened", 60, || c.w.document_titles().len() > open).is_err() {
				println!("not opened: {}", from.display());
				close_dialogs(c);
				c.w.new_document();
			}
			c.h.pump(300);
		}
		let Some(t) = c.w.current_tab() else {
			c.w.new_document();
			c.h.pump(200);
			continue;
		};
		let said;
		if let Some(d) = dialog() {
			let title = d.title().map(|s| s.to_string()).unwrap_or_default();
			let mut all = Vec::new();
			buttons(d.upcast_ref(), &mut all);
			let what = rng.below(5);
			if what == 0 || all.is_empty() {
				said = format!("close dialog {title:?}");
				println!("{n}: {said}");
				d.close();
			} else if what == 1 {
				let text = *rng.pick(TEXTS);
				said = format!("type {text:?} in dialog {title:?}");
				println!("{n}: {said}");
				let _ = c.h.focus(&d);
				let _ = c.h.xdotool(&["type", "--delay", "2", text]);
			} else {
				let b = rng.pick(&all).clone();
				said = format!(
					"press {:?} in dialog {title:?}",
					b.label().or(b.tooltip_text()).unwrap_or_default()
				);
				println!("{n}: {said}");
				b.emit_clicked();
			}
		} else {
			match rng.below(20) {
				0 if t.pane_count() < 3 && rng.below(2) == 0 => {
					said = "insert an application".to_owned();
					let name = *rng.pick(&[
						"insert-calculator",
						"insert-graphs",
						"insert-geometry",
						"insert-notes",
						"insert-lists",
						"insert-datastats",
						"insert-python",
						"insert-shell",
						"insert-program",
						"insert-page",
						"insert-problem",
					]);
					println!("{n}: {name}");
					c.w.activate(name);
				}
				0..=7 => {
					let mut all = Vec::new();
					if let Some(m) = t.tools_menu().filter(|_| rng.below(6) > 0) {
						items(m.upcast_ref(), &mut all);
					} else {
						all.clone_from(&menubar);
					}
					let name = |a: &str| {
						a.trim_start_matches("win.")
							.split(['(', ':'])
							.next()
							.unwrap_or("")
							.to_owned()
					};
					all.retain(|(a, _)| a.starts_with("win.") && !OUTSIDE.contains(&name(a).as_str()));
					if all.is_empty() {
						continue;
					}
					let (a, target) = rng.pick(&all).clone();
					said = format!("menu {a} {target:?}");
					println!("{n}: {said}");
					let on =
						c.w.win
							.lookup_action(a.trim_start_matches("win."))
							.is_some_and(|a| a.is_enabled());
					if on {
						let _ = WidgetExt::activate_action(&c.w.win, &a, target.as_ref());
					}
				}
				8..=11 => {
					let key = *rng.pick(KEYS);
					said = format!("key {key}");
					println!("{n}: {said}");
					let _ = c.h.focus(&c.w.win);
					let _ = c.h.xdotool(&["key", key]);
				}
				12..=15 => {
					let text = *rng.pick(TEXTS);
					said = format!("type {text:?}");
					println!("{n}: {said}");
					let _ = c.h.focus(&c.w.win);
					let _ = c.h.xdotool(&["type", "--delay", "2", text]);
					if rng.below(2) == 0 {
						let _ = c.h.xdotool(&["key", "Return"]);
					}
				}
				16..=18 => {
					// A click or a drag on the work area.
					let b = c.w.win.upcast_ref::<gtk::Widget>();
					let area = t.root.compute_bounds(b);
					let Some(area) = area else { continue };
					let mut at = || {
						let x = area.x() as i32 + rng.below(area.width().max(1.0) as usize) as i32;
						let y = area.y() as i32 + rng.below(area.height().max(1.0) as usize) as i32;
						(x.to_string(), y.to_string())
					};
					let ((x, y), (x2, y2)) = (at(), at());
					let drag = rng.below(3) == 0;
					said = if drag {
						format!("drag {x},{y} to {x2},{y2}")
					} else {
						format!("click {x},{y}")
					};
					println!("{n}: {said}");
					let _ = c.h.focus(&c.w.win);
					let _ = c.h.xdotool(&["mousemove", &x, &y, "mousedown", "1"]);
					if drag {
						c.h.pump(30);
						let _ = c.h.xdotool(&["mousemove", &x2, &y2]);
						c.h.pump(30);
					}
					let _ = c.h.xdotool(&["mouseup", "1"]);
					if rng.below(6) == 0 {
						let _ = c.h.xdotool(&["click", "1"]);
					}
				}
				_ => {
					said = "page or undo".to_owned();
					let name = *rng.pick(&["undo", "undo", "redo", "prev-page", "next-page"]);
					println!("{n}: {name}");
					c.w.activate(name);
				}
			}
		}
		let took = turn(60);
		if took > Duration::from_secs(1) {
			faults.push(format!(
				"step {n} ({said}): one turn of the main loop took {took:?} of CPU"
			));
			println!("SLOW {}", faults[faults.len() - 1]);
		}
		if n % 10 == 9 && dialog().is_none() {
			let Some(t) = c.w.current_tab() else { continue };
			let what = |e: String| format!("after step {n} ({said}): {e}");
			// Enter what is typed but not entered yet; a cell reaches the document once the engine has answered.
			t.flush();
			let settled = std::cell::Cell::new(t.doc.borrow().save().unwrap_or_default());
			for _ in 0..20 {
				c.h.pump(150);
				let now = t.doc.borrow().save().unwrap_or_default();
				if settled.replace(now.clone()) == now {
					break;
				}
				println!("LATE after step {n} ({said}) on {:?}", t.active_kind());
			}
			let bytes = match t.bytes() {
				Ok(b) => b,
				Err(e) => {
					faults.push(what(format!("the document does not save: {e}")));
					println!("FAULT {}", faults[faults.len() - 1]);
					continue;
				}
			};
			if t.doc.borrow().save().ok().as_ref() != Some(&bytes) {
				faults.push(what("two saves in a row differ".into()));
			}
			match Document::open(&bytes) {
				Ok(mut d) => {
					if d.save().ok().as_ref() != Some(&bytes) {
						faults.push(what("the saved document changes when it is opened and saved".into()));
					}
					for p in d.problems() {
						for g in p.pages() {
							for w in g.panes() {
								if let Err(e) = w.app() {
									faults.push(what(format!("an application does not read back: {e}")));
								}
							}
						}
					}
					let _ = d.undo();
				}
				Err(e) => faults.push(what(format!("the saved document does not open: {e}"))),
			}
			if n % 50 == 49 {
				let mut steps = 0;
				while t.doc.borrow().can_undo() && steps < 40 {
					t.undo();
					steps += 1;
				}
				c.h.pump(50);
				for _ in 0..steps {
					t.redo();
				}
				c.h.pump(50);
				// Values that follow the cells and entries may still be on their way.
				let same = || t.doc.borrow().save().ok().as_ref() == Some(&bytes);
				if c.h.wait("the same document", 5, same).is_err() {
					let now = t.doc.borrow().save().unwrap_or_default();
					let _ = std::fs::write(c.docs.join(format!("before-{n}.tns")), &bytes);
					let _ = std::fs::write(c.docs.join(format!("after-{n}.tns")), &now);
					let text = |b: &[u8]| -> Vec<String> {
						let doc = Document::open(b).expect("opens");
						doc.problems()
							.flat_map(|p| {
								let head = p.variables().iter().map(|v| format!("{v:?}")).collect::<Vec<_>>();
								let panes: Vec<_> = p
									.pages()
									.flat_map(|g| g.panes().map(|w| w.element().to_xml()).collect::<Vec<_>>())
									.collect();
								head.into_iter().chain(panes)
							})
							.collect()
					};
					for (a, b) in text(&bytes).iter().zip(&text(&now)) {
						if a != b {
							let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
							let cut = |s: &str| {
								String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(200)..s.len().min(at + 200)])
									.into_owned()
							};
							println!("DIFFERS before: {}\nDIFFERS after:  {}", cut(a), cut(b));
						}
					}
					faults.push(what(format!(
						"{steps} times Undo and Redo do not come back to the same document"
					)));
				}
			}
			for f in &faults {
				println!("FAULT {f}");
			}
		}
	}
	println!("walk {seed}: {steps} steps, {} faults", faults.len());
	close_dialogs(c);
	close_documents(c, &[]);
	check(faults.is_empty(), || faults.join("\n"))
}
