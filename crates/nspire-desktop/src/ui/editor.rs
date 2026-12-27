//! An open document in a work-area tab: the page frame (`◀ 1.1 ▶`, document name, angle mode), the current
//! page's applications, edits with undo and redo through `nspire-doc`'s journal, one CAS engine per problem and
//! the Python session of the document's Shell pages.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_doc::apps::{App, AppKind, MathBox, NewApp};
use nspire_doc::deps::Dependent;
use nspire_doc::{
	AppClip, Change, Document, Edit, Layout, PageClip, PageId, PageRef, PageSize, PaneId, ProblemClip, ProblemMark,
};

use super::window::{WeakWindow, Window};
use super::{calc, datastats, dialogs, geometry, graphs, lists, notes, preview, program, python, slider, threed};
use crate::cas::{CasWorker, InUse};
use crate::model::doc::{self as model, Steps};
use crate::model::{errors, files};

/// The time the Page Sorter takes of one frame for its pictures.
const SORTER_WORK: std::time::Duration = std::time::Duration::from_millis(8);

/// The Insert items of TI's Page Sorter menus **\[TI\]** (`CardTreeMenu`, `ProblemTreeMenu`).
const INSERT_ITEMS: &[(&str, &str)] = &[("Page", "win.insert-page"), ("Problem", "win.insert-problem")];

/// TI's name of an application, as the Page Sorter and Insert menu show it.
pub fn app_name(kind: &AppKind) -> &'static str {
	match kind {
		AppKind::Notes => "Notes",
		AppKind::Calculator => "Calculator",
		AppKind::PythonEditor | AppKind::PythonShell => "Python",
		AppKind::ProgramEditor => "Program Editor",
		AppKind::Lua => "Widget",
		AppKind::Lists => "Lists & Spreadsheet",
		AppKind::Graphs => "Graphs",
		AppKind::DataStats => "Data & Statistics",
		AppKind::Question => "Question",
		AppKind::Vernier => "Vernier DataQuest\u{2122}",
		AppKind::Unknown(_) => "Unknown",
	}
}

/// `app_name` of a pane, with a Geometry page told from a Graphs page by its mode.
fn pane_name(pane: &nspire_doc::PaneRef) -> &'static str {
	let mode = || nspire_doc::apps::graphs_mode(pane.element());
	match pane.kind() {
		AppKind::Graphs if mode().is_some_and(|m| matches!(m.trim(), "2" | "0")) => "Geometry",
		kind => app_name(&kind),
	}
}

/// An application of a page with the table a Lists page shows of a graph.
type PageApp = (PaneId, Result<App, String>, Option<nspire_doc::apps::FunctionTable>);

/// One application on the current page.
#[derive(Clone)]
enum View {
	Calc(calc::CalcView),
	Notes(notes::NotesView),
	Python(python::EditorView),
	Shell(python::ShellView),
	Graphs(graphs::GraphsView),
	Geometry(geometry::GeometryView),
	Space(threed::SpaceView),
	Lists(lists::ListsView),
	Program(program::ProgramView),
	DataStats(datastats::DataStatsView),
	Question(super::question::QuestionView),
	DataQuest(super::dataquest::DataQuestView),
	Lua(super::luaview::LuaView),
	Other(gtk::Widget),
}

impl View {
	fn widget(&self) -> gtk::Widget {
		match self {
			View::Calc(v) => v.root.clone().upcast(),
			View::Notes(v) => v.root.clone().upcast(),
			View::Python(v) => v.root.clone().upcast(),
			View::Shell(v) => v.root.clone().upcast(),
			View::Graphs(v) => v.root.clone().upcast(),
			View::Geometry(v) => v.root.clone().upcast(),
			View::Space(v) => v.root.clone().upcast(),
			View::Lists(v) => v.root.clone().upcast(),
			View::Program(v) => v.root.clone().upcast(),
			View::DataStats(v) => v.root.clone().upcast(),
			View::Question(v) => v.root.clone().upcast(),
			View::DataQuest(v) => v.root.clone().upcast(),
			View::Lua(v) => v.root.clone(),
			View::Other(w) => w.clone(),
		}
	}

	/// Store what the user typed and the document does not have yet.
	fn flush(&self) {
		match self {
			View::Calc(v) => v.flush(),
			View::Notes(v) => v.flush(),
			View::Python(v) => v.flush(),
			View::Lists(v) => v.flush(),
			View::Program(v) => v.flush(),
			View::Graphs(v) => v.flush(),
			View::Geometry(v) => v.flush(),
			View::DataStats(v) => {
				v.sliders.flush();
				v.end_text();
			}
			View::Space(v) => v.flush(),
			View::Question(v) => v.flush(),
			View::DataQuest(v) => v.flush(),
			_ => {}
		}
	}

	/// The view is going away: what stands in its entry line is there again when its application shows next.
	fn keep_line(&self) {
		match self {
			View::Calc(v) => v.keep_line(),
			View::Graphs(v) => v.keep_line(),
			View::Geometry(v) => v.graphs().iter().for_each(graphs::GraphsView::keep_line),
			View::Space(v) => v.keep_line(),
			_ => {}
		}
	}

	/// The view is going away: it must not store its (now stale) text any more.
	fn detach(&self) {
		match self {
			View::DataStats(v) => v.drop_typing(),
			View::Calc(v) => v.detach(),
			View::Notes(v) => v.detach(),
			View::Python(v) => v.detach(),
			View::Lists(v) => v.detach(),
			View::Program(v) => v.detach(),
			View::Question(v) => v.detach(),
			View::DataQuest(v) => v.detach(),
			_ => {}
		}
	}
}

/// A document tab. Clones share it.
#[derive(Clone)]
pub struct DocTab(Rc<TabInner>);

/// A weak [`DocTab`].
#[derive(Clone)]
pub struct WeakTab(Weak<TabInner>);

impl WeakTab {
	/// The tab, if it is still open.
	pub fn upgrade(&self) -> Option<DocTab> {
		self.0.upgrade().map(DocTab)
	}

	/// Whether both are the same tab.
	pub fn is(&self, other: &WeakTab) -> bool {
		self.0.ptr_eq(&other.0)
	}
}

/// The tab's state and widgets.
pub struct TabInner {
	window: WeakWindow,
	/// The document.
	pub doc: RefCell<Document>,
	name: RefCell<String>,
	path: RefCell<Option<PathBuf>>,
	/// What the file at `path` held when this tab read or wrote it.
	seen: RefCell<Option<files::Seen>>,
	steps: RefCell<Steps>,
	page: Cell<PageId>,
	active: Cell<usize>,
	/// The document's page with its tab bar: in the notebook page `holder`, or in a tile.
	pub root: gtk::Box,
	/// The notebook page; holds `root` while the documents show as tabs.
	pub holder: gtk::Box,
	/// The name in the notebook tab.
	pub tab_label: gtk::Label,
	page_label: gtk::Label,
	title: gtk::Label,
	angle: gtk::Label,
	/// The page: what Capture Page takes.
	pub content: gtk::Box,
	/// Holds the active pane's format bar, above the page.
	format_bar: gtk::Box,
	page_area: gtk::Box,
	aspect: gtk::AspectFrame,
	magnifier: super::zoom::Zoom,
	zoom: Cell<Option<u32>>,
	preview: Cell<PageSize>,
	/// A layout chosen with more slots than the page has applications; stored once the slots are filled.
	pending: Cell<Option<Layout>>,
	/// The free pane that had the keyboard last.
	free_pane: Cell<Option<usize>>,
	/// A divider drag is being stored: the page keeps its views.
	resizing: Cell<bool>,
	/// Select Application marked the active application: Ctrl+C copies it.
	app_selected: Cell<bool>,
	/// The [`Stamp`] of each page, dropped when the page may have changed.
	stamps: RefCell<HashMap<PageId, Stamp>>,
	/// Page Sorter pictures of pages shown before, taken when the page was left.
	pub(super) thumbs: RefCell<HashMap<Stamp, gtk::gdk::Paintable>>,
	/// The Page Sorter's rows of this document, in order.
	rows: RefCell<Vec<SorterRow>>,
	/// The page the Page Sorter scrolled to last.
	sorter_at: Cell<Option<PageId>>,
	/// The Page Sorter's pictures are being drawn.
	drawing: Cell<bool>,
	/// The rows of the last fill have their places.
	laid_out: Cell<bool>,
	frames: RefCell<Vec<gtk::Frame>>,
	views: RefCell<Vec<View>>,
	cas: RefCell<HashMap<usize, InUse>>,
	/// The Calculator entries that run.
	pub(super) runs: RefCell<Vec<calc::Run>>,
	/// The values of sliders that move, by problem and name: the document gets them at rest, an engine that starts
	/// meanwhile at once.
	pub(super) moving: RefCell<HashMap<(usize, String), nspire_cas::Definition>>,
	/// Spreadsheet stores that wait for their values.
	pub(super) stores: RefCell<Vec<Rc<super::sheetstore::Pending>>>,
	/// A step has cells without their values, which Undo and Redo can bring back.
	pub(super) bare_steps: Cell<bool>,
	/// A question about what was typed is open: the text is not in the document.
	pub(super) asking: Cell<bool>,
	/// Set once a variable or the TI compatibility mode changed: math box results stored before may be out of date.
	pub vars_changed: Cell<bool>,
	/// The math boxes whose run made the change that is being applied ([`notes::follow`] takes them).
	pub own_boxes: RefCell<Vec<MathBox>>,
	/// Which stored results of math boxes are of older values ([`DocTab::outdated`]).
	ages: RefCell<Ages>,
	/// The math boxes whose last run failed ([`notes::without_stale`]).
	pub(super) failed: RefCell<Vec<MathBox>>,
	/// The changes of variables whose math boxes have to run, or ran for a later step.
	pub(super) follows: RefCell<Vec<notes::Follow>>,
	/// How often in a row the results of math boxes led spreadsheets on.
	rounds: Cell<u8>,
	/// How often variables changed, but for what ran on their engine.
	pub(super) sets: Cell<u64>,
	/// Graphs entry lines shown or hidden with Ctrl+G: view state outside the undo journal, as in TI. By
	/// [`DocTab::app_number`], as the next three.
	entry_lines: RefCell<HashMap<u64, bool>>,
	/// Graphs typed in an entry line without Enter.
	pub(super) entry_texts: RefCell<HashMap<u64, graphs::Typed>>,
	/// The same of the 3D view.
	pub(super) space_lines: RefCell<HashMap<u64, threed::Typed>>,
	/// What stands in the entry lines of Calculators that do not show.
	pub(super) calc_lines: RefCell<HashMap<u64, String>>,
	/// Where Go Back leads from a Program Editor: by problem and lowercase program name.
	pub(super) program_back: RefCell<HashMap<(usize, String), super::progactions::From>>,
	/// The cases (rows of its lists) selected on the Data & Statistics pages of a problem, view state too.
	pub(super) cases: RefCell<HashMap<usize, std::collections::BTreeSet<usize>>>,
	/// The document's Python session, transcript and Shell state.
	pub python: python::PythonState,
	/// The Lua pages shown so far: a script goes on where it was when its page comes back.
	scripts: RefCell<HashMap<PaneId, super::luaview::LuaView>>,
}

impl Drop for TabInner {
	fn drop(&mut self) {
		// Nothing runs on for a closed document.
		for c in self.cas.get_mut().values() {
			c.0.interrupt();
		}
	}
}

impl std::ops::Deref for DocTab {
	type Target = TabInner;

	fn deref(&self) -> &TabInner {
		&self.0
	}
}

impl PartialEq for DocTab {
	fn eq(&self, other: &Self) -> bool {
		Rc::ptr_eq(&self.0, &other.0)
	}
}

/// TI's three-letter angle mode of the document.
fn angle_text(doc: &Document) -> &'static str {
	match doc.display_settings().angle {
		nspire_math::format::AngleMode::Radian => "RAD",
		nspire_math::format::AngleMode::Degree => "DEG",
		nspire_math::format::AngleMode::Gradian => "GRAD",
	}
}

/// When variables changed, and when the math boxes last stored a result: counted in changes.
#[derive(Default)]
struct Ages {
	now: u64,
	names: HashMap<String, u64>,
	/// By the text of the box.
	boxes: HashMap<String, u64>,
}

impl Ages {
	/// `ran`: the boxes whose run made the changes.
	fn changed(&mut self, changes: &[Change], ran: &[MathBox]) {
		self.now += 1;
		for c in changes {
			if let Change::Variables { names, .. } = c {
				let names = names.iter().map(|n| (nspire_math::name_key(n), self.now));
				self.names.extend(names);
			}
		}
		self.boxes.extend(ran.iter().map(|m| (m.text().to_owned(), self.now)));
	}

	/// The variables that changed after `m` stored its result.
	fn since(&self, m: &MathBox) -> Vec<&str> {
		let stored = self.boxes.get(m.text()).copied().unwrap_or(0);
		let later = self.names.iter().filter(|n| *n.1 > stored);
		later.map(|n| n.0.as_str()).collect()
	}
}

/// What reads the variables of a step again.
#[derive(Clone, Copy, PartialEq)]
enum Follow {
	/// The math boxes that define from them, and the formulas of spreadsheets.
	All,
	/// Both, after math boxes that followed a change stored their results.
	Ran,
	/// The math boxes: a spreadsheet stored its own values.
	Boxes,
	/// The spreadsheets: the math boxes of a document that opened stored their results.
	Sheets,
	/// Undo and Redo bring the results along, and a document that opens keeps its own.
	Nothing,
}

/// A math box and a cell that read each other stop after this many rounds.
const MAX_ROUNDS: u8 = 8;

impl DocTab {
	/// A tab for `doc`, named `name` (the file name without `.tns`, or `Document1`).
	pub fn new(window: &Window, doc: Document, name: &str, path: Option<PathBuf>) -> DocTab {
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let header = gtk::CenterBox::new();
		header.add_css_class("page-header");
		let nav = gtk::Box::new(gtk::Orientation::Horizontal, 2);
		let prev = gtk::Button::builder()
			.icon_name("nspire-previous-symbolic")
			.tooltip_text("Go to previous page")
			.action_name("win.prev-page")
			.css_classes(["flat"])
			.build();
		let next = gtk::Button::builder()
			.icon_name("nspire-next-symbolic")
			.tooltip_text("Go to next page")
			.action_name("win.next-page")
			.css_classes(["flat"])
			.build();
		let page_label = gtk::Label::new(Some("1.1"));
		page_label.add_css_class("page-number");
		nav.append(&prev);
		nav.append(&page_label);
		nav.append(&next);
		let title = gtk::Label::new(Some(name));
		title.set_ellipsize(gtk::pango::EllipsizeMode::End);
		let angle = gtk::Label::new(Some(angle_text(&doc)));
		angle.set_margin_end(8);
		header.set_start_widget(Some(&nav));
		header.set_center_widget(Some(&title));
		header.set_end_widget(Some(&angle));
		let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
		content.set_vexpand(true);
		content.set_hexpand(true);
		content.add_css_class("page-content");
		// GTK takes an arrow key to what is next in the window: a tab, then the status bar. One that the page has no
		// use for moves the keyboard inside the page only.
		let arrows = gtk::EventControllerKey::new();
		arrows.connect_key_pressed(|c, key, _, state| {
			use gtk::gdk::{Key, ModifierType};
			let to = match key {
				Key::Left | Key::KP_Left => gtk::DirectionType::Left,
				Key::Right | Key::KP_Right => gtk::DirectionType::Right,
				Key::Up | Key::KP_Up => gtk::DirectionType::Up,
				Key::Down | Key::KP_Down => gtk::DirectionType::Down,
				_ => return glib::Propagation::Proceed,
			};
			if state.intersects(ModifierType::CONTROL_MASK | ModifierType::ALT_MASK) {
				return glib::Propagation::Proceed;
			}
			if let Some(page) = c.widget() {
				page.child_focus(to);
			}
			glib::Propagation::Stop
		});
		content.add_controller(arrows);
		let page_area = gtk::Box::new(gtk::Orientation::Vertical, 0);
		page_area.set_vexpand(true);
		page_area.set_hexpand(true);
		// The handheld's page area is 320 x 217.
		let aspect = gtk::AspectFrame::new(0.5, 0.5, 320.0 / 217.0, false);
		aspect.set_vexpand(true);
		aspect.set_hexpand(true);
		let format_bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&header);
		root.append(&format_bar);
		root.append(&page_area);
		let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
		holder.append(&root);
		add_css();
		let (open, zoom) = {
			let c = window.config.borrow();
			(c.open_preview(), c.zoom())
		};
		let preview = open.unwrap_or_else(|| doc.page_size_kind());
		let magnifier = super::zoom::Zoom::default();
		magnifier.set_zoom(zoom);
		let weak = window.downgrade();
		magnifier.connect_scale(move || {
			if let Some(w) = weak.upgrade() {
				w.zoom_shown();
			}
		});
		let tab_label = gtk::Label::new(Some(name));
		let steps = Steps::of(&doc);
		let t = DocTab(Rc::new(TabInner {
			window: window.downgrade(),
			doc: RefCell::new(doc),
			name: RefCell::new(name.to_owned()),
			path: RefCell::new(path),
			seen: RefCell::default(),
			steps: RefCell::new(steps),
			stores: RefCell::default(),
			bare_steps: Cell::default(),
			asking: Cell::default(),
			page: Cell::new(PageId { problem: 0, page: 0 }),
			active: Cell::new(0),
			root,
			holder,
			tab_label,
			page_label,
			title,
			angle,
			content,
			format_bar,
			page_area,
			aspect,
			magnifier,
			zoom: Cell::new(zoom),
			preview: Cell::new(preview),
			pending: Cell::new(None),
			free_pane: Cell::new(None),
			resizing: Cell::new(false),
			app_selected: Cell::new(false),
			thumbs: RefCell::default(),
			stamps: RefCell::default(),
			rows: RefCell::default(),
			sorter_at: Cell::default(),
			drawing: Cell::default(),
			laid_out: Cell::default(),
			frames: RefCell::new(Vec::new()),
			views: RefCell::new(Vec::new()),
			cas: RefCell::new(HashMap::new()),
			runs: RefCell::default(),
			moving: RefCell::default(),
			vars_changed: Cell::new(false),
			own_boxes: RefCell::default(),
			ages: RefCell::default(),
			failed: RefCell::default(),
			follows: RefCell::default(),
			rounds: Cell::default(),
			sets: Cell::default(),
			entry_lines: RefCell::default(),
			entry_texts: RefCell::default(),
			space_lines: RefCell::default(),
			calc_lines: RefCell::default(),
			program_back: RefCell::default(),
			cases: RefCell::default(),
			python: python::PythonState::default(),
			scripts: RefCell::default(),
		}));
		t.place_content();
		// Capture phase: text views and the notebook bind Ctrl+Tab themselves.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = t.downgrade();
		keys.connect_key_pressed(move |_, key, _, state| {
			use gtk::gdk::Key;
			let tab = matches!(key, Key::Tab | Key::ISO_Left_Tab | Key::KP_Tab);
			let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
			let Some(t) = weak.upgrade() else {
				return glib::Propagation::Proceed;
			};
			let w = t.window();
			match key {
				_ if tab && ctrl => {
					t.unselect_app();
					let back = key == Key::ISO_Left_Tab || state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
					t.cycle_pane(if back { -1 } else { 1 })
				}
				Key::c | Key::C if ctrl && t.app_selected.get() => {
					if let (Some(w), Some(app)) = (w, t.copy_app()) {
						w.set_app_clip(app);
					}
					glib::Propagation::Stop
				}
				// TI pastes a copied application with Ctrl+V on an empty page.
				Key::v | Key::V if ctrl && t.pane_count() == 0 => {
					if w.and_then(|w| w.app_clip()).is_some_and(|app| t.paste_app(app)) {
						glib::Propagation::Stop
					} else {
						glib::Propagation::Proceed
					}
				}
				Key::Escape if t.app_selected.get() => {
					t.unselect_app();
					glib::Propagation::Stop
				}
				Key::Control_L | Key::Control_R | Key::Shift_L | Key::Shift_R => glib::Propagation::Proceed,
				_ => {
					t.unselect_app();
					glib::Propagation::Proceed
				}
			}
		});
		t.root.add_controller(keys);
		let click = gtk::GestureClick::new();
		click.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = t.downgrade();
		click.connect_pressed(move |_, _, _, _| {
			if let Some(t) = weak.upgrade() {
				t.unselect_app();
			}
		});
		t.root.add_controller(click);
		// Every page of the problem waits for an entry that runs, so Break works from each.
		let keys = super::keypad::controller();
		let weak = t.downgrade();
		keys.connect_key_pressed(move |_, key, _, _| {
			let runs = weak
				.upgrade()
				.filter(|_| key == gdk::Key::F12)
				.map(|t| t.runs.borrow().clone());
			let Some(runs) = runs.filter(|r| !r.is_empty()) else {
				return glib::Propagation::Proceed;
			};
			runs.iter().for_each(calc::Run::stop);
			glib::Propagation::Stop
		});
		t.root.add_controller(keys);
		t.render();
		t
	}

	/// The Document Preview: the page at the handheld's proportions, or filling the work area.
	pub fn preview(&self) -> PageSize {
		self.preview.get()
	}

	/// View ▸ Document Preview ▸ Handheld / Computer. Only the view changes, not the document.
	pub fn set_preview(&self, preview: PageSize) {
		if self.preview.replace(preview) != preview {
			self.place_content();
			self.focus_page();
			self.refresh_window();
		}
	}

	/// View ▸ Zoom in percent, `None` for Fit; the Handheld preview follows it.
	pub fn set_zoom(&self, zoom: Option<u32>) {
		if self.zoom.replace(zoom) != zoom {
			self.magnifier.set_zoom(zoom);
			if self.preview.get() == PageSize::Handheld {
				self.place_content();
				self.focus_page();
			}
		}
	}

	/// The status bar's Boldness, the document's `boldnessFactor` in percent (TI's default 150).
	pub fn boldness(&self) -> u32 {
		self.doc
			.borrow()
			.setting("boldnessFactor")
			.and_then(|v| v.trim().parse().ok())
			.unwrap_or(150)
	}

	/// Store Boldness in the document, as TI does.
	pub fn set_boldness(&self, percent: u32) {
		self.apply(Edit::SetSetting {
			name: "boldnessFactor".into(),
			value: percent.to_string(),
		});
	}

	/// Capture Page: the page as shown, at the zoom shown and with its background, as TI captures it (TI's image
	/// also holds the handheld's tab bar, which the app draws outside the page).
	pub fn capture_page(&self) -> Option<nspire_link::Screenshot> {
		// The window, which paints the background, cut to the page.
		let area: gtk::Widget = self.content.root()?.upcast();
		let b = self.content.compute_bounds(&area)?;
		let (tw, th) = (b.width().round(), b.height().round());
		if tw < 1.0 || th < 1.0 {
			return None;
		}
		let snap = gtk::Snapshot::new();
		snap.translate(&gtk::graphene::Point::new(-b.x(), -b.y()));
		gtk::WidgetPaintable::new(Some(&area)).snapshot(&snap, f64::from(area.width()), f64::from(area.height()));
		let node = snap.to_node()?;
		let rect = gtk::graphene::Rect::new(0.0, 0.0, tw, th);
		let texture = area.native()?.renderer()?.render_texture(node, Some(&rect));
		let mut d = gtk::gdk::TextureDownloader::new(&texture);
		d.set_format(gtk::gdk::MemoryFormat::R8g8b8);
		let (bytes, stride) = d.download_bytes();
		let (width, height) = (texture.width(), texture.height());
		let row = usize::try_from(width).ok()? * 3;
		let rgb = bytes
			.chunks(stride)
			.take(usize::try_from(height).ok()?)
			.flat_map(|r| &r[..row])
			.copied()
			.collect();
		Some(nspire_link::Screenshot {
			width: u16::try_from(width).ok()?,
			height: u16::try_from(height).ok()?,
			rgb,
		})
	}

	/// The Computer preview at the document's Boldness: TI lays the page out at the view's size ÷ boldness and
	/// draws it magnified by it **\[TI\]**; 150 % is the app's own size.
	pub fn show_boldness(&self) {
		let (low, high) = super::window::BOLDNESS;
		let scale = f64::from(self.boldness().clamp(low, high)) / 150.0;
		self.magnifier
			.set_bold((self.preview.get() == PageSize::Computer).then_some(scale));
	}

	/// The page is magnified anew: the pictures of its scripts follow.
	pub fn rescale(&self) {
		for v in self.views.borrow().iter() {
			if let View::Lua(l) = v {
				l.rescale();
			}
		}
	}

	/// The zoom the Handheld preview shows, in percent; `None` in the Computer preview.
	pub fn zoom_shown(&self) -> Option<u32> {
		(self.preview.get() == PageSize::Handheld).then(|| super::zoom::percent(self.magnifier.shown()))
	}

	fn place_content(&self) {
		if let Some(w) = self.window() {
			w.release_focus(self.page_area.upcast_ref());
		}
		self.aspect.set_child(None::<&gtk::Widget>);
		if let Some(v) = self.magnifier.parent().and_downcast::<gtk::Viewport>() {
			v.set_child(None::<&gtk::Widget>);
		}
		self.magnifier.set_child(None::<&gtk::Widget>);
		while let Some(c) = self.page_area.first_child() {
			self.page_area.remove(&c);
		}
		self.show_boldness();
		self.magnifier.set_child(Some(&self.content));
		// The Computer preview's page fills the work area.
		let computer = self.preview.get() == PageSize::Computer;
		if computer {
			self.magnifier.remove_css_class("handheld-view");
		} else {
			self.magnifier.add_css_class("handheld-view");
		}
		self.magnifier.set_hexpand(computer);
		self.magnifier.set_vexpand(computer);
		if computer {
			self.magnifier.set_halign(gtk::Align::Fill);
			self.magnifier.set_valign(gtk::Align::Fill);
			self.page_area.append(&self.magnifier);
			return;
		}
		if self.zoom.get().is_some() {
			// A fixed zoom keeps its size: centred, scrolled when larger than the work area.
			self.magnifier.set_halign(gtk::Align::Center);
			self.magnifier.set_valign(gtk::Align::Center);
			let scroll = gtk::ScrolledWindow::builder()
				.child(&self.magnifier)
				.hexpand(true)
				.vexpand(true)
				.build();
			self.page_area.append(&scroll);
		} else {
			self.magnifier.set_halign(gtk::Align::Fill);
			self.magnifier.set_valign(gtk::Align::Fill);
			self.aspect.set_child(Some(&self.magnifier));
			self.page_area.append(&self.aspect);
		}
	}

	/// Ctrl+Tab: make the next (`1`) or previous (`-1`) application on the page the active one.
	fn cycle_pane(&self, delta: isize) -> glib::Propagation {
		let n = self.views.borrow().len();
		if n < 2 {
			return glib::Propagation::Proceed;
		}
		let next = (self.active.get() + n).checked_add_signed(delta).unwrap_or(0) % n;
		self.set_active(next);
		self.focus_page();
		glib::Propagation::Stop
	}

	/// A weak handle.
	pub fn downgrade(&self) -> WeakTab {
		WeakTab(Rc::downgrade(&self.0))
	}

	/// The window, while it exists.
	pub fn window(&self) -> Option<Window> {
		self.window.upgrade()
	}

	/// The document's name (no `.tns`).
	pub fn name(&self) -> String {
		self.name.borrow().clone()
	}

	/// The name shown in the window, page frame and document tab.
	pub fn display_name(&self) -> String {
		let name = self.name();
		if self.is_read_only() {
			format!("{name} (Read Only)")
		} else {
			name
		}
	}

	/// Whether the document is marked read-only: it takes every change, but Save asks for another name.
	pub fn is_read_only(&self) -> bool {
		self.doc.borrow().read_only()
	}

	/// Where it is saved on the computer.
	pub fn path(&self) -> Option<PathBuf> {
		self.path.borrow().clone()
	}

	/// Whether this is the tab of the file `path`, whatever links name it.
	pub fn is_file(&self, path: &std::path::Path) -> bool {
		self.path.borrow().as_deref().is_some_and(|p| files::same(p, path))
	}

	/// The file was read as `seen`.
	pub fn set_seen(&self, seen: files::Seen) {
		*self.seen.borrow_mut() = Some(seen);
	}

	/// Whether `path` is this tab's file and another program has changed it since the tab read or wrote it.
	pub fn changed_outside(&self, path: &std::path::Path) -> bool {
		self.is_file(path) && self.seen.borrow().as_ref().is_some_and(|s| s.changed(path))
	}

	/// Whether there are unsaved changes. The Scratchpad never asks to be saved.
	pub fn dirty(&self) -> bool {
		(self.steps.borrow().dirty() || self.asking.get()) && !self.is_scratchpad()
	}

	fn is_scratchpad(&self) -> bool {
		self.window().is_some_and(|w| w.is_scratchpad(self))
	}

	/// The page shown.
	pub fn page(&self) -> PageId {
		self.page.get()
	}

	/// The pane the menus act on.
	pub fn active_pane(&self) -> PaneId {
		let p = self.page.get();
		PaneId {
			problem: p.problem,
			page: p.page,
			pane: self.active.get(),
		}
	}

	/// Make `pane` the one the menus act on.
	pub fn set_active(&self, pane: usize) {
		if self.active.replace(pane) != pane {
			self.mark_active();
			self.refresh_window();
		}
	}

	/// The frame of the active application is marked when the page has several.
	fn mark_active(&self) {
		let frames = self.frames.borrow();
		for (i, f) in frames.iter().enumerate() {
			if frames.len() > 1 && i == self.active.get() {
				f.add_css_class("active-pane");
			} else {
				f.remove_css_class("active-pane");
			}
		}
		drop(frames);
		self.show_format_bar();
	}

	/// The active application's format bar, above the page and outside its zoom, as TI has it.
	fn show_format_bar(&self) {
		let bar = self.notes_view().and_then(|v| v.format_bar.clone());
		let shown = self.format_bar.first_child();
		if shown != bar.clone().map(Cast::upcast) {
			if let Some(old) = shown {
				self.format_bar.remove(&old);
			}
			if let Some(new) = bar {
				self.format_bar.append(&new);
			}
		}
	}

	/// Edit ▸ Page Layout ▸ Select Application (Ctrl+K): the active application's frame turns dark, and Ctrl+C
	/// copies the application. A key other than Ctrl+C, or a click, ends the selection.
	pub fn select_app(&self) {
		// The page takes the keys, so Ctrl+C reaches it from wherever Ctrl+K was pressed.
		self.focus_page();
		if let Some(f) = self.frames.borrow().get(self.active.get()) {
			f.add_css_class("selected-app");
			self.app_selected.set(true);
			self.refresh_window();
		}
	}

	/// Whether Select Application marked an application.
	pub fn app_selected(&self) -> bool {
		self.app_selected.get()
	}

	fn unselect_app(&self) {
		if self.app_selected.replace(false) {
			for f in self.frames.borrow().iter() {
				f.remove_css_class("selected-app");
			}
			self.refresh_window();
		}
	}

	/// The active application with what it needs, for Ctrl+V on an empty page of any open document.
	pub fn copy_app(&self) -> Option<AppClip> {
		self.flush();
		self.doc.borrow().copy_app(self.active_pane()).ok()
	}

	/// A copied application into the free pane that had the keyboard last, else the page's next one; `false` when
	/// the page has none.
	pub fn paste_app(&self, app: AppClip) -> bool {
		self.flush();
		let p = self.page.get();
		let n = self.pane_count();
		let free = self.free_slots(n);
		let pane = PaneId {
			problem: p.problem,
			page: p.page,
			pane: free.map_or(0, |(layout, _)| self.next_place(layout).1),
		};
		let ok = match free {
			Some((layout, slots)) => {
				let edits = vec![Edit::PasteApp { pane, app }, Edit::SetLayout { page: p, layout }];
				self.fill_slot(edits, layout, slots, "Paste")
			}
			None if n == 0 => self.apply(Edit::PasteApp { pane, app }),
			None => false,
		};
		self.focus_page();
		ok
	}

	/// The pending or stored layout of the current page and its pane count, when it has panes beyond the `n` filled.
	fn free_slots(&self, n: usize) -> Option<(Layout, usize)> {
		let (stored, _, _) = self.layout_info();
		self.pending
			.get()
			.or((n > 0).then_some(stored))
			.and_then(|l| l.slots().filter(|&s| s > n).map(|s| (l, s)))
	}

	/// The panes of `layout` that the applications of page `id` stand in.
	fn places(&self, id: PageId, layout: Layout) -> Vec<usize> {
		let doc = self.doc.borrow();
		let page = doc.problem(id.problem).and_then(|p| p.page(id.page));
		page.map(|p| p.places(layout)).unwrap_or_default()
	}

	/// The pane for the next application of the current page, and its place among them.
	fn next_place(&self, layout: Layout) -> (usize, usize) {
		model::free_place(&self.places(self.page.get(), layout), self.free_pane.get())
	}

	/// Put an application into the pane of [`DocTab::next_place`] with `edits`, which also set `layout` of `slots`
	/// panes: TI drops the applications a card's layout has no slot for, and keeps empty slots.
	fn fill_slot(&self, mut edits: Vec<Edit>, layout: Layout, slots: usize, label: &str) -> bool {
		if self.pane_count() + 1 == slots {
			self.pending.set(None);
		}
		let page = self.page.get();
		let (slot, at) = self.next_place(layout);
		let mut places = self.places(page, layout);
		places.insert(at, slot);
		edits.push(Edit::SetPlaces { page, places });
		let before = self.active.replace(at);
		let ok = self.transaction(label, edits, None, false);
		if !ok {
			self.active.set(before);
			self.pending.set(Some(layout));
		}
		ok
	}

	/// Whether the frame of pane `pane` is marked as the active application.
	pub fn pane_marked(&self, pane: usize) -> bool {
		self.frames
			.borrow()
			.get(pane)
			.is_some_and(|f| f.has_css_class("active-pane"))
	}

	/// The kind of the active pane, if the page has one.
	pub fn active_kind(&self) -> Option<AppKind> {
		self.doc.borrow().pane(self.active_pane()).ok().map(|p| p.kind())
	}

	/// Store pending typing of every view on the page.
	pub fn flush(&self) {
		self.flush_views(true);
	}

	/// [`DocTab::flush`], and what a spreadsheet still computes is in the document too: before Save and Close.
	pub fn flush_all(&self) {
		self.flush();
		super::sheetstore::settle(self);
	}

	/// Undo and Redo leave Calculator and Graphs entry lines alone: storing one would become the step they act on.
	fn flush_views(&self, entry_lines: bool) {
		let views = self.views.borrow().clone();
		for v in views {
			match &v {
				View::Graphs(g) if !entry_lines => g.sliders.flush(),
				View::Geometry(g) if !entry_lines => g.sliders.flush(),
				View::Space(g) if !entry_lines => {
					g.sliders.flush();
					g.store_camera();
				}
				View::Calc(_) if !entry_lines => {}
				_ => v.flush(),
			}
		}
	}

	/// Write the document to `path`, or to the file that a link there names; marks it saved under that name. After an
	/// error the file is as it was and the document is still unsaved. The copy of a read-only document is a normal
	/// one, as TI saves it.
	pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
		let locked = self.is_read_only();
		if locked {
			self.doc.borrow_mut().set_read_only(false);
		}
		let written = self.bytes().and_then(|b| {
			files::write(path, &b).map_err(|e| errors::save(path, &e))?;
			Ok(b)
		});
		if locked && written.is_err() {
			self.doc.borrow_mut().set_read_only(true);
		}
		let bytes = written?;
		*self.seen.borrow_mut() = std::fs::metadata(path).ok().map(|m| files::Seen::new(&m, &bytes));
		self.steps.borrow_mut().saved();
		let name = path
			.file_stem()
			.map_or_else(|| self.name(), |s| s.to_string_lossy().into_owned());
		*self.name.borrow_mut() = name;
		*self.path.borrow_mut() = Some(path.to_owned());
		self.refresh_window();
		Ok(())
	}

	/// The document as `.tns` bytes, pending typing and entries that still run included.
	pub fn bytes(&self) -> Result<Vec<u8>, String> {
		self.flush_all();
		let doc = self.doc.borrow();
		let stopped = super::calc::with_runs(self, &doc);
		let doc = stopped.as_ref().unwrap_or(&doc);
		let fresh = notes::without_stale(self, doc);
		fresh.as_ref().unwrap_or(doc).save().map_err(|e| e.to_string())
	}

	// ----- edits -----

	/// Apply an edit as one undo step. `origin` is the pane that made it and already shows it.
	pub fn apply_from(&self, edit: Edit, origin: Option<PaneId>) -> bool {
		self.transaction(edit.label(), vec![edit], origin, false)
	}

	/// Apply an edit as one undo step and refresh everything it touched.
	pub fn apply(&self, edit: Edit) -> bool {
		self.apply_from(edit, None)
	}

	/// Apply edits as one undo step `label`. `cas_sync` marks variable edits that mirror the CAS (its engine stays).
	pub fn transaction(&self, label: &str, edits: Vec<Edit>, origin: Option<PaneId>, cas_sync: bool) -> bool {
		self.transaction_then(label, edits, |_| Vec::new(), origin, cas_sync)
	}

	/// The same, and in the same step the edits that `then` finds in the document after `edits`.
	pub fn transaction_then(
		&self,
		label: &str,
		edits: Vec<Edit>,
		then: impl FnOnce(&Document) -> Vec<Edit>,
		origin: Option<PaneId>,
		cas_sync: bool,
	) -> bool {
		self.store_step(label, edits, then, origin, cas_sync, Follow::All)
	}

	/// Stores what a spreadsheet computed; it has the values of its own cells already. `origin` is the page the user
	/// edits, none for a page that follows a change.
	pub(super) fn store_sheet(&self, label: &str, edits: Vec<Edit>, origin: Option<PaneId>) -> bool {
		self.store_step(label, edits, |_| Vec::new(), origin, false, Follow::Boxes)
	}

	fn store_step(
		&self,
		label: &str,
		edits: Vec<Edit>,
		then: impl FnOnce(&Document) -> Vec<Edit>,
		origin: Option<PaneId>,
		cas_sync: bool,
		follow: Follow,
	) -> bool {
		if edits.is_empty() {
			return true;
		}
		// A spreadsheet's values go to a page by its number.
		let drawn = if edits.iter().any(moves_panes) {
			super::sheetstore::settle_pages(self)
		} else {
			Vec::new()
		};
		let set = |e: &Edit| match e {
			Edit::SetVariable { problem, variable } => Some((*problem, nspire_math::name_key(&variable.name))),
			Edit::LockVariable { problem, name, .. } | Edit::DeleteVariable { problem, name, .. } => {
				Some((*problem, nspire_math::name_key(name)))
			}
			_ => None,
		};
		// The variables that the engine has already.
		let known: HashSet<_> = edits.iter().filter(|_| cas_sync).filter_map(set).collect();
		let mut places = self.steps.borrow().places();
		let maker = origin.and_then(|p| self.app_number(p));
		let result = {
			let mut doc = self.doc.borrow_mut();
			doc.begin(label);
			let mut all = Vec::new();
			let mut apply = |doc: &mut Document, edits: Vec<Edit>| {
				for e in edits.iter().filter(|e| moves_panes(e)) {
					model::follow(&mut places, e).unwrap_or_else(|| places = model::Places::default());
				}
				doc.apply_all(edits).map(|c| all.extend(c))
			};
			let done = apply(&mut doc, edits).and_then(|()| {
				let more = then(&doc);
				apply(&mut doc, more)
			});
			match done {
				Err(e) => {
					doc.rollback();
					Err(match e {
						// TI's own words, and other whole sentences.
						nspire_doc::Error::InvalidEdit(m) if m.starts_with(char::is_uppercase) => m,
						e => e.to_string(),
					})
				}
				Ok(()) => Ok((all, doc.commit())),
			}
		};
		let stored = match result {
			Ok((changes, recorded)) => {
				// A step that the document does not have would make the next Undo take back the wrong one.
				let moved = places != self.steps.borrow().places();
				self.steps.borrow_mut().place(places, &self.doc.borrow(), recorded);
				if recorded {
					self.steps.borrow_mut().made_in(maker);
				}
				self.changed(&changes, origin, cas_sync, follow);
				if moved && changes.is_empty() {
					self.render();
				}
				// A figure that follows a variable can store others, which the engine does not have.
				for (problem, _) in &known {
					let other = |c: &Change| {
						matches!(c, Change::Variables { problem: p, names } if p == problem
							&& names.iter().any(|n| !known.contains(&(*p, nspire_math::name_key(n)))))
					};
					if changes.iter().any(other) {
						self.reset_cas(*problem);
					}
				}
				true
			}
			Err(msg) => {
				// The engine has values that the document refused.
				known.iter().for_each(|(problem, _)| self.reset_cas(*problem));
				if let Some(w) = self.window() {
					dialogs::show_error(w.win.upcast_ref(), msg);
				}
				false
			}
		};
		drawn.into_iter().for_each(|d| d.place(self));
		stored
	}

	/// One Undo takes back the newest step and step `with`, when that is the one before it.
	pub fn join(&self, with: Option<u64>) {
		if self.steps.borrow_mut().join(with) {
			let mut doc = self.doc.borrow_mut();
			// Undo does not take a lock back, and so not what follows from it.
			if !doc.join_steps() {
				doc.clear_history();
			}
			drop(doc);
			self.newest_was(with);
		}
	}

	/// The newest step had the id `with`.
	fn newest_was(&self, with: Option<u64>) {
		let newest = self.newest_step();
		super::sheetstore::newest_was(self, with, newest);
		// An entry that runs since that step is still the first that Undo takes back.
		let mut runs = self.runs.borrow_mut();
		runs.iter_mut()
			.filter(|r| r.after == with)
			.for_each(|r| r.after = newest);
		for f in self.follows.borrow_mut().iter_mut() {
			f.cause = newest.filter(|_| with == Some(f.cause)).unwrap_or(f.cause);
			f.done = if f.done == with { newest } else { f.done };
		}
	}

	/// Stores what the math boxes of a change gave in the newest step: one Undo takes both back. After an Undo, what
	/// Redo brings back stays, but not when a result adds a variable.
	pub(super) fn store_followers(&self, edits: Vec<Edit>, origin: PaneId) -> bool {
		let (step, sets, redo) = (self.newest_step(), self.sets.get(), self.can_undo_redo().1);
		let amended = if redo {
			self.doc.borrow_mut().amend(&edits)
		} else {
			None
		};
		let Some(changes) = amended else {
			let stored = self.store_step("Evaluate", edits, |_| Vec::new(), Some(origin), true, Follow::Ran);
			self.sets.set(sets);
			if stored {
				self.join(step);
			}
			return stored;
		};
		self.steps.borrow_mut().amended();
		self.newest_was(step);
		self.changed(&changes, Some(origin), true, Follow::Ran);
		self.sets.set(sets);
		true
	}

	/// One Undo takes back every step after step `since`.
	pub(super) fn join_since(&self, since: Option<u64>) {
		loop {
			let with = self.steps.borrow().before_newest().filter(|s| Some(*s) > since);
			if with.is_none() {
				return;
			}
			self.join(with);
		}
	}

	/// Stores what ran on the engine as one undo step. The runs behind it there have read its variables.
	pub(super) fn store_ran(&self, label: &str, edits: Vec<Edit>, origin: Option<PaneId>) -> bool {
		let sets = self.sets.get();
		let stored = self.transaction(label, edits, origin, true);
		self.sets.set(sets);
		stored
	}

	/// Which problem stands at `problem`.
	pub(super) fn mark(&self, problem: usize) -> Option<ProblemMark> {
		self.doc.borrow().problem(problem).ok().map(|p| p.mark())
	}

	/// Where the problem `mark` stands now; `None` when it was deleted.
	pub(super) fn problem_of(&self, mark: &ProblemMark) -> Option<usize> {
		self.doc.borrow().problems().position(|p| p.mark() == *mark)
	}

	/// The run of a math box ended, with a result or without one.
	pub(super) fn box_ran(&self, m: &MathBox, ok: bool) {
		let mut failed = self.failed.borrow_mut();
		failed.retain(|f| f != m);
		if !ok {
			failed.push(m.clone());
		}
	}

	/// The changes in `problem` whose math boxes have to run, oldest first.
	pub(super) fn waiting(&self, problem: &ProblemMark) -> Vec<notes::Follow> {
		let steps = self.steps.borrow();
		let mut all = self.follows.borrow_mut();
		// Undo takes the boxes back with these, or never brings them again.
		all.retain(|f| f.done != Some(f.cause) && steps.knows(f.cause));
		let waits = |f: &&notes::Follow| steps.stands(f.cause) && !f.done.is_some_and(|d| steps.stands(d));
		all.iter()
			.filter(|f| f.problem == *problem)
			.filter(waits)
			.cloned()
			.collect()
	}

	/// The math boxes that waited for the steps `causes` in `problem` have run.
	pub(super) fn followed(&self, problem: &ProblemMark, causes: &[u64]) {
		let newest = self.newest_step();
		let mut all = self.follows.borrow_mut();
		for f in all
			.iter_mut()
			.filter(|f| f.problem == *problem && causes.contains(&f.cause))
		{
			(f.done, f.on) = (newest, None);
		}
	}

	/// Stores what the document's own boxes gave as it opened: no step, and nothing to save. After an edit it is one.
	pub fn settle(&self, edits: Vec<Edit>) {
		if edits.is_empty() {
			return;
		}
		if self.doc.borrow().can_undo() {
			let step = self.newest_step();
			if self.store_step("Evaluate", edits, |_| Vec::new(), None, true, Follow::Sheets) {
				self.join(step);
			}
			return;
		}
		let mut changes = Vec::new();
		let mut doc = self.doc.borrow_mut();
		for e in edits {
			match doc.apply(e) {
				Ok(c) => changes.extend(c),
				// A locked variable keeps its value: the next engine starts from the document.
				Err(_) => self.cas.borrow_mut().clear(),
			}
		}
		doc.clear_history();
		drop(doc);
		self.changed(&changes, None, true, Follow::Nothing);
	}

	/// Applies what the script on `pane` stores. Several in a row are one undo step. An edit that does not fit gives
	/// `false` and no message.
	pub(super) fn script_step(&self, edits: Vec<Edit>, pane: PaneId) -> bool {
		const LABEL: &str = "Script";
		let before = self.newest_step();
		let (changes, join) = {
			let mut doc = self.doc.borrow_mut();
			let join = doc.undo_label() == Some(LABEL);
			doc.begin(LABEL);
			let mut all = Vec::new();
			for e in edits {
				match doc.apply(e) {
					Ok(c) => all.extend(c),
					Err(_) => {
						doc.rollback();
						return false;
					}
				}
			}
			doc.commit();
			if all.is_empty() {
				return true;
			}
			self.steps.borrow_mut().did();
			(all, join)
		};
		if join {
			self.join(before);
		}
		let view = self.scripts.borrow().get(&pane).cloned();
		if let Some(v) = view {
			v.variables_changed(true);
		}
		self.changed(&changes, Some(pane), true, Follow::All);
		true
	}

	/// Stores what a script saves in its page; no undo step of its own.
	pub(super) fn keep_state(&self, edit: Edit) {
		let before = self.newest_step();
		if !self.doc.borrow_mut().apply(edit).is_ok_and(|c| !c.is_empty()) {
			return;
		}
		if before.is_some() {
			self.steps.borrow_mut().did();
			self.join(before);
		} else {
			self.doc.borrow_mut().clear_history();
			self.steps.borrow_mut().cleared();
		}
	}

	/// The document is not saved any more, whatever Undo takes back.
	pub fn touch(&self) {
		if !self.dirty() {
			self.steps.borrow_mut().touch();
			self.refresh_window();
		}
	}

	/// Before the document is saved: each script that ran puts its state in it.
	pub async fn save_scripts(&self) {
		super::scripteditor::set_scripts(self);
		let views: Vec<_> = self.scripts.borrow().values().cloned().collect();
		for v in views {
			v.save().await;
		}
	}

	/// The Lua page for `script` on `pane`: the one that ran there before when nothing changed.
	fn script_view(&self, pane: PaneId, script: &nspire_doc::apps::LuaScript) -> super::luaview::LuaView {
		/// Scripts that stay in memory for their page to come back.
		const KEPT: usize = 8;
		let old = self.scripts.borrow_mut().remove(&pane).filter(|v| v.runs(self, script));
		let view = old.unwrap_or_else(|| super::luaview::LuaView::new(self, script, pane));
		if let Some(f) = view.root.parent().and_downcast::<gtk::Frame>() {
			f.set_child(None::<&gtk::Widget>);
		}
		let mut scripts = self.scripts.borrow_mut();
		if scripts.len() >= KEPT {
			scripts.retain(|p, _| p.page_id() == pane.page_id());
		}
		scripts.insert(pane, view.clone());
		view
	}

	/// Undo the last step; with a cell open in the editor or in a text field of a script, only what is typed there.
	pub fn undo(&self) {
		if self.lua_view().is_some_and(|v| v.step(false)) {
			return;
		}
		super::sheetstore::settle(self);
		let typing = (self.views.borrow().iter()).any(|v| matches!(v, View::Lists(l) if l.is_typing()));
		let steps = self.steps.borrow().clone();
		self.flush_views(false);
		super::sheetstore::settle(self);
		if (typing && *self.steps.borrow() == steps) || calc::undo_run(self) {
			return;
		}
		self.turn(true, Document::undo, Document::redo, Steps::undid);
	}

	/// Redo the last undone step.
	pub fn redo(&self) {
		if self.lua_view().is_some_and(|v| v.step(true)) {
			return;
		}
		self.flush_views(false);
		super::sheetstore::settle(self);
		self.turn(false, Document::redo, Document::undo, Steps::redid);
	}

	/// Undo or Redo of a step, and the application that it changed: `go` takes the document over the step
	/// and `back` to where it was.
	fn turn(
		&self,
		undo: bool,
		go: fn(&mut Document) -> Option<Vec<Change>>,
		back: fn(&mut Document) -> Option<Vec<Change>>,
		count: fn(&mut Steps) -> Option<u64>,
	) {
		let changes = go(&mut self.doc.borrow_mut());
		let Some(changes) = changes else { return };
		let before = self.steps.borrow().places();
		let step = count(&mut self.steps.borrow_mut());
		let after = self.steps.borrow().places();
		let maker = self.steps.borrow().maker(step);
		let place = model::place_of_step(undo, (&before, &after), &changes, maker, self.active_pane());
		let text = || match self.doc.borrow().pane(place?).and_then(|p| p.app()) {
			Ok(app @ (App::Notes(_) | App::Program(_) | App::PythonEditor(_))) if before == after => Some(app),
			_ => None,
		};
		// The step holds no text to compare with: the document shows it when it goes back for a moment.
		let texts = text().and_then(|new| {
			back(&mut self.doc.borrow_mut());
			let old = text();
			go(&mut self.doc.borrow_mut());
			Some((old?, new))
		});
		if let Some(p) = place.filter(|_| before != after) {
			// Pages moved: the page is drawn again anyway. A layout that waits for an application was for the page before.
			self.pending.set(None);
			self.page.set(p.page_id());
			self.active.set(p.pane);
		}
		self.changed(&changes, None, false, Follow::Nothing);
		super::sheetstore::fill_bare(self, &changes);
		if let Some(p) = place {
			self.show_pane(p);
		}
		match texts {
			Some((App::Notes(old), App::Notes(new))) => {
				if let Some(v) = self.notes_view() {
					v.show_change(&old, &new);
				}
			}
			Some((App::Program(old), App::Program(new))) => {
				if let Some(v) = self.program_view().0 {
					v.show_change(&old, &new);
				}
			}
			Some((App::PythonEditor(old), App::PythonEditor(new))) => {
				if let Some(v) = self.python_view() {
					v.show_change(&old, &new);
				}
			}
			_ => {}
		}
	}

	/// A number that stays with the application on `pane` when pages move.
	pub(super) fn app_number(&self, pane: PaneId) -> Option<u64> {
		self.steps.borrow().app(pane)
	}

	/// Where the application with the number `app` is now.
	pub(super) fn pane_of(&self, app: u64) -> Option<PaneId> {
		self.steps.borrow().pane_of(app)
	}

	/// Whether Ctrl+G left the entry line of `pane` shown or hidden.
	pub(super) fn line_shown(&self, pane: PaneId) -> Option<bool> {
		self.entry_lines.borrow().get(&self.app_number(pane)?).copied()
	}

	/// Keeps that, or with `None` leaves it to the document.
	pub(super) fn keep_shown(&self, pane: PaneId, shown: Option<bool>) {
		let Some(app) = self.app_number(pane) else { return };
		let mut lines = self.entry_lines.borrow_mut();
		lines.remove(&app);
		lines.extend(shown.map(|s| (app, s)));
	}

	/// The newest undo step, also for [`DocTab::join`].
	pub(super) fn newest_step(&self) -> Option<u64> {
		self.steps.borrow().newest()
	}

	/// Whether Undo / Redo have something to do. Undo also takes back an entry that runs, and typing that the document
	/// does not have yet.
	pub fn can_undo_redo(&self) -> (bool, bool) {
		let d = self.doc.borrow();
		let typed = |v: &View| match v {
			View::Notes(v) => v.is_typing(),
			View::Python(v) => v.is_typing(),
			View::Program(v) => v.is_typing(),
			_ => false,
		};
		let runs = || self.runs.borrow().iter().any(|r| r.pane.is_some());
		let undo = d.can_undo() || runs() || self.views.borrow().iter().any(typed);
		(undo, d.can_redo())
	}

	/// Typing or an entry that runs, which the document does not have, came or went.
	pub(super) fn undo_changed(&self) {
		if let Some(w) = self.window().filter(|w| w.current_tab().as_ref() == Some(self)) {
			w.enable_undo(self.can_undo_redo().0);
		}
	}

	/// The page shown calculates again, the others when they show. Spreadsheets do at once: the document holds their
	/// values, and new ones are a step.
	pub fn calculate_again(&self) {
		self.flush();
		self.vars_changed.set(true);
		self.changed(&[Change::Settings], None, true, Follow::Nothing);
		lists::calculate_again(self);
	}

	fn changed(&self, changes: &[Change], origin: Option<PaneId>, cas_sync: bool, follow: Follow) {
		if follow != Follow::Nothing {
			self.ages.borrow_mut().changed(changes, &self.own_boxes.borrow());
		}
		let page = self.page.get();
		let mut rerender = false;
		let mut variables = false;
		// Pane ids may now name other panes, also when two pages of the same kind changed places.
		self.runs.borrow_mut().iter_mut().for_each(|r| r.follow(self));
		self.stores.borrow().iter().for_each(|s| s.follow(self));
		// A page that is not shown changed: its Page Sorter thumbnail is out of date.
		let mut others = false;
		for c in changes {
			let changed = match c {
				Change::Page(p) => Some(*p),
				Change::Pane(id) => Some(id.page_id()),
				_ => None,
			};
			match c {
				// Every page looks different.
				Change::Settings => {
					self.stamps.borrow_mut().clear();
					self.thumbs.borrow_mut().clear();
					self.rows.borrow_mut().clear();
				}
				// Page numbers moved; a Python page's thumbnail shows its program file.
				Change::Problems | Change::Pages(_) | Change::File(_) => {
					self.stamps.borrow_mut().clear();
					others = true;
				}
				_ => {}
			}
			if let Some(p) = changed {
				self.stamps.borrow_mut().remove(&p);
				others |= p != page;
			}
			match c {
				Change::Problems => {
					self.cas.borrow_mut().clear();
					self.moving.borrow_mut().clear();
					rerender = true;
				}
				Change::Page(_) if self.resizing.get() => {}
				Change::Pages(_) | Change::Page(_) | Change::Settings | Change::Problem(_) => rerender = true,
				Change::Pane(id) => {
					rerender |= id.problem == page.problem && id.page == page.page && Some(*id) != origin;
				}
				// A program's text is a file: Undo of typing changes no widget.
				Change::File(name) => {
					rerender |= self
						.views
						.borrow()
						.iter()
						.any(|v| matches!(v, View::Python(p) if p.stale(name, origin)));
				}
				Change::Variables { problem, names } => {
					variables = true;
					let set = |n: &str| names.iter().any(|x| nspire_math::name_key(x) == n);
					(self.moving.borrow_mut()).retain(|(p, n), _| p != problem || !set(n));
					// Graphs and plots draw the variables.
					if let Ok(p) = self.doc.borrow().problem(*problem) {
						for g in p.pages().filter(|g| draws_itself(g)) {
							self.stamps.borrow_mut().remove(&g.id());
							others |= g.id() != page;
						}
					}
					self.vars_changed.set(true);
					if !cas_sync {
						self.cas.borrow_mut().remove(problem);
					}
				}
				_ => {}
			}
		}
		if (changes.iter()).any(|c| matches!(c, Change::Problems | Change::Pages(_) | Change::Page(_))) {
			// Each script goes on with its page.
			let scripts = std::mem::take(&mut *self.scripts.borrow_mut());
			for v in scripts.into_values() {
				if let Some(pane) = v.follow(&self.doc.borrow()) {
					self.scripts.borrow_mut().insert(pane, v);
				}
			}
		}
		if variables {
			let views: Vec<_> = self.scripts.borrow().values().cloned().collect();
			for v in views {
				v.variables_changed(false);
			}
		}
		// A list or variable stored elsewhere: the Lists formulas that read it follow (TI recalculates them too).
		let rounds = match follow {
			Follow::All | Follow::Nothing => 0,
			Follow::Boxes if origin.is_some() => 0,
			Follow::Boxes => self.rounds.get(),
			Follow::Ran | Follow::Sheets => self.rounds.get().saturating_add(1),
		};
		self.rounds.set(rounds);
		let sheets = matches!(follow, Follow::All | Follow::Ran | Follow::Sheets) && rounds <= MAX_ROUNDS;
		// Without an origin it is a program, or an edit of the pages, which stores nothing.
		let outside = origin.map_or(variables, |o| {
			(self.doc.borrow().pane(o)).is_ok_and(|p| p.kind() != AppKind::Lists)
		});
		if sheets && outside {
			let (tab, changes) = (self.downgrade(), changes.to_vec());
			let step = self.steps.borrow().newest();
			glib::idle_add_local_once(move || {
				// A step that Undo took back meanwhile has nothing to follow.
				if let Some(t) = tab
					.upgrade()
					.filter(|t| step.is_none_or(|s| t.steps.borrow().stands_or_joined(s)))
				{
					lists::follow(&t, &changes);
				}
			});
		}
		// So do the math boxes that define a variable from it. Undo and Redo bring theirs along.
		if variables {
			self.sets.set(self.sets.get() + 1);
			notes::follow(self, changes, matches!(follow, Follow::Sheets | Follow::Nothing));
		}
		// What ran was for the places the problems had.
		if changes.contains(&Change::Problems) {
			let problems = self.doc.borrow().problems().count();
			(0..problems).for_each(|p| notes::run_followers(self, p));
		}
		// DataQuest views read their page and data again in place: the selected region and the examined reading stay.
		let edits_only = changes
			.iter()
			.all(|c| matches!(c, Change::Problem(_) | Change::Pane(_) | Change::Variables { .. }));
		if edits_only && self.reload_dataquest() {
			rerender = false;
		}
		if rerender {
			let clamped = model::clamp(&self.doc.borrow(), page);
			self.page.set(clamped);
			self.render();
		} else {
			if variables {
				self.refresh_math();
			}
			self.tab_label.set_label(&self.display_name());
			if let Some(w) = self.window() {
				w.document_edited(self, others);
			}
		}
	}

	// ----- pages -----

	/// Show page `p`.
	pub fn go_to(&self, p: PageId) {
		self.flush();
		let p = model::clamp(&self.doc.borrow(), p);
		if p != self.page.get() {
			self.keep_picture();
			self.page.set(p);
			self.active.set(0);
			self.pending.set(None);
			self.render();
		}
	}

	/// Shows the application on `p` with the keyboard. Unlike [`DocTab::go_to`] it stores nothing, which would end
	/// Redo: a line without Enter waits for its page.
	pub(super) fn show_pane(&self, p: PaneId) {
		if p.page_id() != self.page.get() {
			self.keep_picture();
			self.page.set(p.page_id());
			self.active.set(p.pane);
			self.pending.set(None);
			self.render();
		} else if p.pane != self.active.get() {
			self.set_active(p.pane);
			self.focus_page();
		}
	}

	/// Whether the page shown has its results: the engine of its problem has nothing to do, its scripts and graphs
	/// have drawn.
	pub fn settled(&self) -> bool {
		let cas = self.cas.borrow();
		cas.get(&self.page.get().problem).is_none_or(|c| c.0.idle())
			&& self.views.borrow().iter().all(|v| match v {
				View::Lua(l) => l.drawn(),
				View::Graphs(g) => !g.is_sampling(),
				View::Geometry(g) => g.graphs().is_none_or(|g| !g.is_sampling()),
				View::Notes(n) => n.settled(),
				View::Question(q) => q.settled(),
				_ => true,
			})
	}

	/// Keep a picture of the page shown for the Page Sorter. After an edit the views have nothing to draw until the
	/// next frame, so an edit that goes on to a new page calls this first.
	fn keep_picture(&self) {
		// A page left before its results came has none of them in its picture.
		if !self.settled() {
			return;
		}
		if let Some(picture) = picture_of(&self.content) {
			let left = self.stamp(self.page.get());
			// Only the pictures of what the document holds now.
			let held: HashSet<Stamp> = model::pages(&self.doc.borrow())
				.into_iter()
				.map(|p| self.stamp(p))
				.collect();
			let mut thumbs = self.thumbs.borrow_mut();
			thumbs.retain(|s, _| held.contains(s));
			thumbs.insert(left, picture);
		}
	}

	/// Previous (`-1`) or next (`1`) page.
	pub fn step(&self, delta: isize) {
		let to = model::step(&self.doc.borrow(), self.page.get(), delta);
		if let Some(p) = to {
			self.go_to(p);
		}
	}

	/// Whether there is a page before / after the current one.
	pub fn can_step(&self) -> (bool, bool) {
		let d = self.doc.borrow();
		let p = self.page.get();
		(model::step(&d, p, -1).is_some(), model::step(&d, p, 1).is_some())
	}

	/// The applications of `page` with the table each one shows, and the page's layout.
	fn apps_of(&self, page: PageId) -> (Vec<PageApp>, Layout) {
		let doc = self.doc.borrow();
		match doc.problem(page.problem).and_then(|p| p.page(page.page)) {
			Ok(pg) => (
				pg.panes()
					.map(|p| {
						let table = nspire_doc::apps::function_table(p.element());
						(p.id(), p.app().map_err(|e| e.to_string()), table)
					})
					.collect::<Vec<_>>(),
				pg.layout(),
			),
			Err(_) => (Vec::new(), Layout::SINGLE),
		}
	}

	/// The view of application `id`.
	fn view_of(&self, id: PaneId, app: Result<App, String>, table: Option<nspire_doc::apps::FunctionTable>) -> View {
		match app {
			Ok(App::Calculator(c)) => View::Calc(calc::CalcView::new(self, id, &c)),
			Ok(App::Notes(n)) => View::Notes(notes::NotesView::new(self, id, &n)),
			Ok(App::PythonEditor(p)) => View::Python(python::EditorView::new(self, id, &p)),
			Ok(App::PythonShell(_)) => View::Shell(python::ShellView::new(self, id)),
			// Mode 0 is TI's Plane Geometry view with the analytic window shown (run 11).
			Ok(App::Graphs(g)) if matches!(g.mode.as_deref(), Some("2" | "0")) => {
				View::Geometry(geometry::GeometryView::new(self, id))
			}
			Ok(App::Graphs(g)) => {
				let space = (g.mode.as_deref() == Some("3")).then(|| threed::SpaceView::new(self, id));
				space
					.flatten()
					.map_or_else(|| View::Graphs(graphs::GraphsView::new(self, id)), View::Space)
			}
			Ok(App::Lists(mut s)) => {
				super::sheetstore::add_waiting(self, id, &mut s);
				View::Lists(lists::ListsView::new(self, id, &s, table))
			}
			Ok(App::Program(p)) => View::Program(program::ProgramView::new(self, id, &p)),
			Ok(App::DataStats(_)) => View::DataStats(datastats::DataStatsView::new(self, id)),
			Ok(App::Question(q)) => View::Question(super::question::QuestionView::new(self, id, &q)),
			Ok(App::Vernier(v)) => {
				let world = self
					.doc
					.borrow()
					.problem(id.problem)
					.map(|p| nspire_doc::apps::data_world(p.element()));
				View::DataQuest(super::dataquest::DataQuestView::new(
					self,
					id,
					&v,
					world.unwrap_or_default(),
				))
			}
			Ok(App::Lua(s)) => View::Lua(self.script_view(id, &s)),
			Ok(_) => View::Other(self.read_only_view(id)),
			Err(e) => View::Other(read_only_label(&format!("This application could not be read.\n{e}"))),
		}
	}

	/// Rebuild the current page's views. What they have not stored yet is lost, but for entry lines: page and layout
	/// edits flush first.
	pub fn render(&self) {
		let page = self.page.get();
		self.app_selected.set(false);
		let old = std::mem::take(&mut *self.views.borrow_mut());
		for v in &old {
			v.keep_line();
			v.detach();
		}
		if let Some(w) = self.window() {
			w.release_focus(self.content.upcast_ref());
		}
		while let Some(c) = self.content.first_child() {
			self.content.remove(&c);
		}
		drop(old);
		let (apps, layout) = self.apps_of(page);
		let n = apps.len();
		// A stored layout with free panes (reopened, undone, after a delete) shows them as a pending one does.
		let free = self.pending.get().or((n > 0).then_some(layout));
		let (layout, empty_slots) = match free.and_then(|l| l.slots().map(|s| (l, s))) {
			Some((l, s)) if s > n => (l, s - n),
			_ => (layout, 0),
		};
		if n + empty_slots == 0 {
			self.content.append(&self.empty_page());
		}
		let total = n + empty_slots;
		let places = if empty_slots > 0 {
			self.places(page, layout)
		} else {
			(0..n).collect()
		};
		self.free_pane.set(None);
		let cell = |i: usize| model::layout_cell(layout.code, total, i);
		let holder = super::panes::Panes::new(layout, true);
		let weak = self.downgrade();
		holder.connect_moved(move |l| {
			if let Some(t) = weak.upgrade() {
				t.panes_resized(l);
			}
		});
		let mut views = Vec::new();
		let mut frames = Vec::new();
		for (i, (id, app, table)) in apps.into_iter().enumerate() {
			let view = self.view_of(id, app, table);
			let w = view.widget();
			w.set_hexpand(true);
			w.set_vexpand(true);
			let frame = gtk::Frame::new(None);
			frame.set_child(Some(&w));
			let focus = gtk::EventControllerFocus::new();
			let weak = self.downgrade();
			let pane = id.pane;
			focus.connect_enter(move |_| {
				if let Some(t) = weak.upgrade() {
					t.free_pane.set(None);
					t.set_active(pane);
				}
			});
			frame.add_controller(focus);
			holder.attach(&frame, cell(places[i]));
			views.push(view);
			frames.push(frame);
		}
		for i in (0..total).filter(|i| !places.contains(i)) {
			let frame = gtk::Frame::new(None);
			frame.set_child(Some(&self.empty_page()));
			let focus = gtk::EventControllerFocus::new();
			let weak = self.downgrade();
			focus.connect_enter(move |_| {
				if let Some(t) = weak.upgrade() {
					t.free_pane.set(Some(i));
				}
			});
			frame.add_controller(focus);
			// Ctrl+V in a free pane pastes a copied application there.
			let keys = gtk::EventControllerKey::new();
			let weak = self.downgrade();
			keys.connect_key_pressed(move |_, key, _, state| {
				let paste = matches!(key, gtk::gdk::Key::v | gtk::gdk::Key::V)
					&& state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
				let pasted = paste
					&& weak
						.upgrade()
						.and_then(|t| Some((t.window()?.app_clip()?, t)))
						.is_some_and(|(app, t)| t.paste_app(app));
				if pasted {
					glib::Propagation::Stop
				} else {
					glib::Propagation::Proceed
				}
			});
			frame.add_controller(keys);
			holder.attach(&frame, cell(i));
		}
		if total > 0 {
			self.content.append(&holder);
		}
		*self.views.borrow_mut() = views;
		*self.frames.borrow_mut() = frames;
		self.mark_active();
		self.refresh_window();
		self.focus_page();
	}

	/// Give the keyboard to the active view's input.
	pub fn focus_page(&self) {
		let views = self.views.borrow();
		if views.is_empty() {
			// The "Press menu" list: its first item, as TI highlights it.
			fn first_item(w: gtk::Widget) -> Option<gtk::Widget> {
				if w.has_css_class("add-app") {
					return Some(w);
				}
				std::iter::successors(w.first_child(), gtk::Widget::next_sibling).find_map(first_item)
			}
			if let Some(b) = first_item(self.content.clone().upcast()) {
				b.grab_focus();
			}
			return;
		}
		match views.get(self.active.get()).or(views.first()) {
			Some(View::Calc(v)) => {
				v.entry.grab_focus();
			}
			Some(View::Notes(v)) => {
				v.view.grab_focus();
			}
			Some(View::Python(v)) => {
				v.view.grab_focus();
			}
			Some(View::Program(v)) => {
				v.view.grab_focus();
			}
			Some(View::Shell(v)) => v.focus(),
			Some(View::Graphs(v)) => v.focus(),
			Some(View::Geometry(v)) => v.focus(),
			Some(View::Space(v)) => v.focus(),
			Some(View::Lists(v)) => v.focus(),
			Some(View::DataStats(v)) => v.focus(),
			Some(View::Question(v)) => v.focus(),
			Some(View::DataQuest(v)) => v.focus(),
			Some(View::Lua(v)) => v.focus(),
			_ => {}
		}
	}

	/// The angle unit the page frame and the status bar show: the document's, on a Geometry page its Geometry
	/// Angle.
	pub fn angle_shown(&self) -> &'static str {
		match self.geometry_view() {
			Some(v) => v.angle_text(),
			None => angle_text(&self.doc.borrow()),
		}
	}

	pub(super) fn refresh_window(&self) {
		let page = self.page.get();
		let scratch = super::scratchpad::PAGES.get(page.page).filter(|_| self.is_scratchpad());
		self.page_label
			.set_label(&scratch.map_or_else(|| model::page_label(page), |s| (*s).to_owned()));
		self.tab_label.set_label(&self.display_name());
		self.title.set_label(&self.display_name());
		self.angle.set_label(self.angle_shown());
		if let Some(w) = self.window() {
			w.document_changed(self);
		}
	}

	/// TI's "Press menu" page: the applications that can be added, numbered as on TI's list.
	fn empty_page(&self) -> gtk::Widget {
		let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
		b.set_halign(gtk::Align::Center);
		b.set_valign(gtk::Align::Center);
		b.set_hexpand(true);
		for (key, label, action) in [
			("1", "Add Calculator", "win.insert-calculator"),
			("2", "Add Graphs", "win.insert-graphs"),
			("3", "Add Geometry", "win.insert-geometry"),
			("4", "Add Lists & Spreadsheet", "win.insert-lists"),
			("5", "Add Data & Statistics", "win.insert-datastats"),
			("6", "Add Notes", "win.insert-notes"),
			("7", "Add Vernier DataQuest\u{2122}", "win.insert-dataquest"),
			("8", "Add Widget", "win.insert-widget"),
			("9", "Add Program Editor", "win.insert-program"),
			("A", "Add Python \u{25B8}", ""),
		] {
			let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
			let k = gtk::Label::new(Some(key));
			k.set_width_chars(2);
			row.append(&k);
			row.append(&gtk::Label::new(Some(label)));
			let button = gtk::Button::builder()
				.child(&row)
				.css_classes(["flat", "add-app"])
				.build();
			if action.is_empty() {
				button.connect_clicked(|b| {
					let menu = gio::Menu::new();
					menu.append(Some("_1 New..."), Some("win.insert-python"));
					menu.append(Some("_2 Open..."), Some("win.python-open"));
					menu.append(Some("_3 Shell"), Some("win.insert-shell"));
					super::popup_menu(b.upcast_ref(), &menu, f64::from(b.width()) / 2.0, f64::from(b.height()));
				});
			} else {
				button.set_action_name(Some(action));
			}
			b.append(&button);
		}
		let python = b.last_child().and_downcast::<gtk::Button>().map(|b| b.downgrade());
		let keys = super::keypad::controller();
		let weak = self.window.clone();
		keys.connect_key_pressed(move |_, key, _, _| {
			let action = match key.to_unicode().map(|c| c.to_ascii_lowercase()) {
				Some('1') => "insert-calculator",
				Some('2') => "insert-graphs",
				Some('3') => "insert-geometry",
				Some('4') => "insert-lists",
				Some('5') => "insert-datastats",
				Some('6') => "insert-notes",
				Some('7') => "insert-dataquest",
				Some('8') => "insert-widget",
				Some('9') => "insert-program",
				Some('a') => {
					if let Some(b) = python.as_ref().and_then(glib::WeakRef::upgrade) {
						b.emit_clicked();
					}
					return glib::Propagation::Stop;
				}
				_ => return glib::Propagation::Proceed,
			};
			if let Some(w) = weak.upgrade() {
				w.activate(action);
			}
			glib::Propagation::Stop
		});
		b.add_controller(keys);
		b.set_focusable(true);
		// The list is higher than half a page: in a pane it scrolls, and the page keeps its shape.
		gtk::ScrolledWindow::builder()
			.child(&b)
			.hexpand(true)
			.vexpand(true)
			.focusable(false)
			.build()
			.upcast()
	}

	fn read_only_view(&self, id: PaneId) -> gtk::Widget {
		let page = self.doc.borrow().saved_page(id.page_id()).ok();
		let content = page.and_then(|p| Some(preview::pane_content(&p.panes.get(id.pane)?.content)));
		let inner = content.unwrap_or_else(|| read_only_label("No preview is available for this application yet."));
		let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
		b.set_margin_top(8);
		b.set_margin_start(8);
		b.set_margin_end(8);
		b.append(&inner);
		gtk::ScrolledWindow::builder().child(&b).build().upcast()
	}

	// ----- inserting -----

	/// Insert ▸ Problem: a new problem after the current one, with an empty page.
	pub fn insert_problem(&self) {
		self.flush();
		self.keep_picture();
		let at = self.page.get().problem + 1;
		if self.apply(Edit::AddProblem { at, app: None }) {
			self.go_to(PageId { problem: at, page: 0 });
		}
	}

	/// Insert ▸ Page: an empty page after the current one.
	pub fn insert_page(&self) {
		self.flush();
		self.keep_picture();
		let p = self.page.get();
		let at = PageId {
			problem: p.problem,
			page: p.page + 1,
		};
		self.add_page(at, None);
	}

	/// Adds page `at` and shows it.
	fn add_page(&self, at: PageId, app: Option<NewApp>) {
		if self.apply(Edit::AddPage { at, app }) {
			self.go_to(at);
		}
	}

	/// Put an application on the current page when it is empty, else on a new page after it.
	pub fn insert_app(&self, app: NewApp) {
		self.flush();
		self.keep_picture();
		let p = self.page.get();
		let n = self.pane_count();
		if let Some((layout, slots)) = self.free_slots(n) {
			let pane = PaneId {
				problem: p.problem,
				page: p.page,
				pane: self.next_place(layout).1,
			};
			let edits = vec![Edit::InsertApp { pane, app }, Edit::SetLayout { page: p, layout }];
			self.fill_slot(edits, layout, slots, "Add Application");
			self.focus_page();
		} else if n == 0 {
			self.apply(Edit::InsertApp {
				pane: PaneId {
					problem: p.problem,
					page: p.page,
					pane: 0,
				},
				app,
			});
			self.focus_page();
		} else {
			let at = PageId {
				problem: p.problem,
				page: p.page + 1,
			};
			self.add_page(at, Some(app));
		}
	}

	/// Puts `app` on the page beside its applications, as TI's Program Editor commands do; a full page gets a new
	/// page after it. The edits that `more` makes for the new pane belong to the same undo step.
	pub fn add_beside(&self, app: NewApp, label: &str, more: impl FnOnce(PaneId) -> Vec<Edit>) -> bool {
		self.flush();
		let (page, n) = (self.page.get(), self.pane_count());
		let grown = [
			(Layout::SINGLE, 1),
			(Layout::LEFT_RIGHT, 2),
			(Layout::TALL_LEFT, 3),
			(Layout::FOUR, 4),
		];
		let Some((layout, slots)) = self.free_slots(n).or_else(|| grown.get(n).copied()) else {
			let at = PageId {
				page: page.page + 1,
				..page
			};
			let mut edits = vec![Edit::AddPage { at, app: Some(app) }];
			edits.extend(more(PaneId {
				problem: at.problem,
				page: at.page,
				pane: 0,
			}));
			let ok = self.transaction(label, edits, None, false);
			if ok {
				self.go_to(at);
			}
			return ok;
		};
		let pane = PaneId {
			problem: page.problem,
			page: page.page,
			pane: self.next_place(layout).1,
		};
		let mut edits = vec![Edit::InsertApp { pane, app }, Edit::SetLayout { page, layout }];
		edits.extend(more(pane));
		self.fill_slot(edits, layout, slots, label)
	}

	/// Edit ▸ Page Layout ▸ Delete Page. Whether the page went; [`DocTab::delete_last_page`] asks about the last one of
	/// a problem.
	pub fn delete_page(&self) -> bool {
		self.flush();
		let page = self.page.get();
		let others = self
			.doc
			.borrow()
			.problem(page.problem)
			.is_ok_and(|p| p.page_count() > 1);
		if others {
			self.apply(Edit::DeletePage { page });
		}
		others
	}

	/// The last page of a problem deletes the problem; the document's last page loses its applications (TI asks first
	/// in both cases).
	pub async fn delete_last_page(&self) {
		let p = self.page.get();
		let (problems, panes) = {
			let d = self.doc.borrow();
			let panes = d
				.problem(p.problem)
				.and_then(|pr| pr.page(p.page))
				.map_or(0, |pg| pg.pane_count());
			(d.problem_count(), panes)
		};
		let Some(w) = self.window() else { return };
		let asked = dialogs::ask(
			&w.win,
			"Delete Page",
			"Would you like to delete last page?",
			&["Yes", "No"],
			0,
		)
		.await;
		if asked != Some(0) {
			return;
		}
		if problems > 1 {
			self.apply(Edit::DeleteProblem { problem: p.problem });
		} else {
			let edits = (0..panes)
				.rev()
				.map(|pane| Edit::RemoveApp {
					pane: PaneId {
						problem: p.problem,
						page: p.page,
						pane,
					},
				})
				.collect();
			self.transaction("Delete Page", edits, None, false);
		}
	}

	/// Move a page (Page Sorter drag): it ends up at `to`.
	pub fn move_page(&self, page: PageId, to: PageId) {
		self.flush();
		if page != to && self.apply(Edit::MovePage { page, to }) {
			self.go_to(to);
		}
	}

	// ----- page clipboard and layouts -----

	/// Number of applications on the current page.
	pub fn pane_count(&self) -> usize {
		self.layout_info().1
	}

	/// The current page's layout and number of applications, and the number on the next page of its problem.
	pub fn layout_info(&self) -> (Layout, usize, Option<usize>) {
		let p = self.page.get();
		let d = self.doc.borrow();
		let Ok(problem) = d.problem(p.problem) else {
			return (Layout::SINGLE, 0, None);
		};
		let next = problem.page(p.page + 1).ok().map(|g| g.pane_count());
		problem
			.page(p.page)
			.map_or((Layout::SINGLE, 0, next), |g| (g.layout(), g.pane_count(), next))
	}

	/// Edit ▸ Copy in the Page Sorter: the current page with what it needs.
	pub fn copy_page(&self) -> Option<PageClip> {
		self.flush();
		self.doc.borrow().copy_page(self.page.get()).ok()
	}

	/// Edit ▸ Paste in the Page Sorter: a copied page (from any open document) after the current one.
	pub fn paste_page(&self, clip: PageClip) {
		self.flush();
		self.keep_picture();
		let p = self.page.get();
		let at = PageId {
			problem: p.problem,
			page: p.page + 1,
		};
		if self.apply(Edit::PastePage { at, page: clip }) {
			self.go_to(at);
		}
	}

	/// Copy on a Page Sorter problem: the current problem with its pages, variables and attachments.
	pub fn copy_problem(&self) -> Option<ProblemClip> {
		self.flush();
		self.doc.borrow().copy_problem(self.page.get().problem).ok()
	}

	/// Paste in the Page Sorter with a problem copied: the problem goes after the current one.
	pub fn paste_problem(&self, clip: ProblemClip) {
		self.flush();
		self.keep_picture();
		let at = self.page.get().problem + 1;
		if self.apply(Edit::PasteProblem { at, problem: clip }) {
			self.go_to(PageId { problem: at, page: 0 });
		}
	}

	/// Delete on a Page Sorter problem: the current problem; a document keeps its last one.
	pub fn delete_problem(&self) {
		if self.doc.borrow().problem_count() < 2 {
			return;
		}
		self.flush();
		let problem = self.page.get().problem;
		self.apply(Edit::DeleteProblem { problem });
	}

	/// Edit ▸ Rename in the Page Sorter: the current problem's name is edited in its row; Enter stores, Esc
	/// cancels.
	pub fn rename_problem(&self, list: &gtk::ListBox) {
		let row = find_row(list, &format!("problem:{}", self.page.get().problem));
		let Some(stack) = row.and_then(|r| r.child()).and_downcast::<gtk::Stack>() else {
			return;
		};
		if let Some(entry) = stack.child_by_name("edit") {
			stack.set_visible_child_name("edit");
			entry.grab_focus();
		}
	}

	/// A divider was dragged: the page stores the new sizes as one undo step and keeps its views (typing in them
	/// stays). A layout still waiting for applications keeps them until it is stored.
	fn panes_resized(&self, layout: Layout) {
		if self.pending.get().is_some() {
			self.pending.set(Some(layout));
		}
		let (stored, n, _) = self.layout_info();
		if n > 0 && stored.code == layout.code && stored != layout {
			self.resizing.set(true);
			self.apply(Edit::SetLayout {
				page: self.page.get(),
				layout,
			});
			self.resizing.set(false);
		}
	}

	/// Edit ▸ Page Layout ▸ Select Layout. Empty slots of a layout with more slots than applications are shown
	/// until applications fill them; a layout with fewer slots is refused (delete applications first).
	pub fn select_layout(&self, layout: Layout) {
		let (current, n, _) = self.layout_info();
		let Some(slots) = layout.slots() else {
			return;
		};
		if slots < n {
			return;
		}
		self.flush();
		self.pending.set((slots > n).then_some(layout));
		if slots == n && layout != current {
			self.apply(Edit::SetLayout {
				page: self.page.get(),
				layout,
			});
		} else {
			self.render();
		}
	}

	/// Edit ▸ Page Layout ▸ Swap Application: the active application changes places with the next one.
	pub fn swap_app(&self) {
		let n = self.pane_count();
		if n < 2 {
			return;
		}
		self.flush();
		let a = self.active.get().min(n - 1);
		let b = (a + 1) % n;
		self.active.set(b);
		self.apply(Edit::SwapApps {
			page: self.page.get(),
			a,
			b,
		});
	}

	/// Edit ▸ Page Layout ▸ Delete Application: the active application goes; the layout follows the rest.
	pub fn delete_app(&self) {
		self.remove_app("Delete Application", None);
	}

	/// Remove the active application; `keep` puts back a file that went with it.
	pub fn remove_app(&self, label: &str, keep: Option<Edit>) {
		let (layout, n, _) = self.layout_info();
		if n == 0 {
			return;
		}
		self.flush();
		let page = self.page.get();
		let pages = self.doc.borrow().problem(page.problem).map_or(1, |p| p.page_count());
		let gone = self.active.get().min(n - 1);
		let (mut edits, mut active) = (Vec::new(), 0);
		// A program that closes takes a page of its own along, as in TI.
		if keep.is_some() && n == 1 && pages > 1 {
			edits.push(Edit::DeletePage { page });
		} else {
			edits.push(Edit::RemoveApp {
				pane: PaneId {
					problem: page.problem,
					page: page.page,
					pane: gone,
				},
			});
			let (after, next) = model::layout_after_delete(layout, n, gone);
			active = next;
			if after != layout {
				edits.push(Edit::SetLayout { page, layout: after });
			}
		}
		edits.extend(keep);
		self.active.set(active);
		self.pending.set(None);
		self.transaction(label, edits, None, false);
	}

	/// Edit ▸ Page Layout ▸ Group: the next page's applications join the current page.
	pub fn group(&self) {
		self.flush();
		self.apply(Edit::GroupPages { page: self.page.get() });
	}

	/// Edit ▸ Page Layout ▸ Ungroup: every application of the page on a page of its own.
	pub fn ungroup(&self) {
		self.flush();
		self.active.set(0);
		self.apply(Edit::UngroupPage { page: self.page.get() });
	}

	/// File ▸ Convert to: the page size the document is laid out for; the preview follows.
	pub fn convert(&self, size: PageSize) {
		self.flush();
		let current = self.doc.borrow().page_size_kind();
		if current != size && self.apply(Edit::SetPageSize { size }) {
			self.set_preview(size);
		}
	}

	// ----- the engine -----

	/// The CAS engine of `problem`, started with its variables (again after a fault ended it).
	pub fn cas(&self, problem: usize) -> CasWorker {
		if let Some(c) = self.cas.borrow().get(&problem).filter(|c| c.0.alive()) {
			return c.0.clone();
		}
		let defs: Vec<_> = self
			.doc
			.borrow()
			.problem(problem)
			.map(|p| p.variables())
			.unwrap_or_default()
			.iter()
			.filter(|v| !v.is_hidden())
			.filter_map(|v| {
				let name = nspire_math::name_key(&v.name);
				model::definition_of(v).map(|d| (name, d, v.access(), v.is_locked()))
			})
			.chain(
				(self.moving.borrow().iter())
					.filter(|((p, _), _)| *p == problem)
					.map(|((_, name), d)| (name.clone(), d.clone(), None, false)),
			)
			.collect();
		let c = CasWorker::spawn(defs);
		self.cas.borrow_mut().insert(problem, InUse(c.clone()));
		c
	}

	/// The Data & Statistics views of the page.
	pub(super) fn datastats_views(&self) -> Vec<datastats::DataStatsView> {
		let views = self.views.borrow();
		let views = views.iter().filter_map(|v| match v {
			View::DataStats(v) => Some(v.clone()),
			_ => None,
		});
		views.collect()
	}

	/// Stop every calculation of this document, which closes.
	pub(super) fn end_engines(&self) {
		let engines = self.cas.take();
		// An entry can run on an engine that a change replaced.
		let runs = self.runs.take();
		runs.iter().for_each(calc::Run::stop);
		engines
			.values()
			.map(|e| &e.0)
			.chain(runs.iter().map(calc::Run::engine))
			.for_each(CasWorker::end);
	}

	/// The next evaluation in `problem` starts from the document's variables.
	pub fn reset_cas(&self, problem: usize) {
		self.cas.borrow_mut().remove(&problem);
	}

	/// Whether `cas` is still the engine of `problem`. Undo and most changes of variables replace it.
	pub(super) fn is_engine(&self, problem: usize, cas: &CasWorker) -> bool {
		self.cas.borrow().get(&problem).is_some_and(|c| c.0.is(cas))
	}

	/// The math boxes of `pane` that read a variable which has changed since their result was stored.
	pub(super) fn outdated(&self, pane: PaneId) -> Vec<MathBox> {
		let ages = self.ages.borrow();
		if ages.names.is_empty() {
			return Vec::new();
		}
		let doc = self.doc.borrow();
		let Ok(p) = doc.problem(pane.problem) else {
			return Vec::new();
		};
		let app = p
			.page(pane.page)
			.ok()
			.and_then(|g| g.panes().nth(pane.pane)?.app().ok());
		let Some(App::Notes(notes)) = app else {
			return Vec::new();
		};
		let graph = p.dependencies();
		let mut old = notes
			.boxes()
			.enumerate()
			.map(|(index, m)| (index, m.clone()))
			.collect::<Vec<_>>();
		old.retain(|(index, m)| {
			let me = Dependent::MathBox { pane, index: *index };
			graph.affected(&ages.since(m)).contains(&me)
		});
		old.into_iter().map(|(_, m)| m).collect()
	}

	/// Whether what ran on `cas` since variables had changed `sets` times has the document's values.
	pub(super) fn is_current(&self, problem: usize, cas: &CasWorker, sets: u64) -> bool {
		self.sets.get() == sets && self.is_engine(problem, cas)
	}

	/// After what ran on `cas` was stored: an engine that took its place meanwhile starts again from the document.
	pub fn follow_cas(&self, problem: usize, cas: &CasWorker) {
		if self.cas.borrow().get(&problem).is_some_and(|c| !c.0.is(cas)) {
			self.reset_cas(problem);
		}
	}

	/// TI's Break for what runs on the engine of `problem`, if there is one.
	pub fn break_cas(&self, problem: usize) {
		if let Some(c) = self.cas.borrow().get(&problem) {
			c.0.interrupt();
		}
	}

	/// The engine of `problem` when it has started.
	pub(super) fn running_cas(&self, problem: usize) -> Option<CasWorker> {
		self.cas
			.borrow()
			.get(&problem)
			.filter(|c| c.0.alive())
			.map(|c| c.0.clone())
	}

	/// The views of the current page that show Notes math boxes re-evaluate them, Graphs redraw (variables
	/// changed).
	pub fn refresh_math(&self) {
		let views = self.views.borrow().clone();
		for v in views {
			match v {
				View::Notes(n) => {
					n.evaluate_all();
					n.sliders().iter().for_each(slider::Control::read_value);
				}
				View::Graphs(g) => g.reload(),
				View::Geometry(g) => g.reload(),
				View::Space(g) => g.reload(),
				View::DataStats(d) => d.reload(),
				_ => {}
			}
		}
		self.refresh_tables();
	}

	/// The function tables the current page shows.
	pub fn tables(&self) -> Vec<super::functable::TableView> {
		let views = self.views.borrow();
		let tables = views.iter().filter_map(|v| match v {
			View::Lists(l) => l.table(),
			_ => None,
		});
		tables.collect()
	}

	/// The function tables of the current page compute again.
	pub fn refresh_tables(&self) {
		for t in self.tables() {
			t.refresh();
		}
	}

	/// A slider moves: the engine has a new value and the document not yet. The current page computes with it.
	pub(super) fn follow_engine(&self) {
		let views = self.views.borrow().clone();
		for v in views {
			match v {
				View::Notes(n) => n.evaluate_all(),
				View::Graphs(g) => {
					if let Some(f) = g.figure() {
						f.follow_slider();
					}
					g.recompile(self);
				}
				View::Geometry(g) => {
					g.follow_slider();
					if let Some(g) = g.graphs() {
						g.recompile(self);
					}
				}
				View::Space(g) => g.compute(self),
				View::DataStats(d) => d.reload(),
				_ => {}
			}
		}
	}

	/// The variables of the current page's sliders that move: the document does not have their values yet.
	pub(super) fn moving_values(&self) -> Vec<nspire_doc::sym::Variable> {
		// A page that is being built has no slider that moves.
		let Ok(views) = self.views.try_borrow() else {
			return Vec::new();
		};
		let controls = views.iter().flat_map(|v| match v {
			View::Notes(n) => n.sliders(),
			View::Graphs(g) => g.sliders.controls(),
			View::Geometry(g) => g.sliders.controls(),
			View::DataStats(d) => d.sliders.controls(),
			_ => Vec::new(),
		});
		controls.filter_map(|c| c.moving()).collect()
	}

	/// The active Graphs view, if it is one.
	pub fn graphs_view(&self) -> Option<graphs::GraphsView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Graphs(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The active Geometry view, if it is one.
	pub fn geometry_view(&self) -> Option<geometry::GeometryView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Geometry(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The graphs on the active page: a Graphs page, or a Geometry page's analytic window.
	pub fn page_graphs(&self) -> Option<graphs::GraphsView> {
		self.graphs_view().or_else(|| self.geometry_view()?.graphs())
	}

	/// The figure on the active page, a graph page's too, while something in it is selected.
	pub fn picked_figure(&self) -> Option<geometry::GeometryView> {
		self.geometry_view()
			.or_else(|| self.graphs_view()?.figure())
			.filter(|v| v.selected().is_some())
	}

	/// The active 3D Graphing view, if it is one.
	pub fn space_view(&self) -> Option<threed::SpaceView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Space(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The active Data & Statistics view, if it is one.
	pub fn datastats_view(&self) -> Option<datastats::DataStatsView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::DataStats(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// Reads the page's DataQuest views again; whether it has no other views.
	fn reload_dataquest(&self) -> bool {
		let views = self.views.borrow();
		let found: Vec<_> = views
			.iter()
			.filter_map(|v| match v {
				View::DataQuest(v) => Some(v.clone()),
				_ => None,
			})
			.collect();
		let only = !found.is_empty() && found.len() == views.len();
		drop(views);
		found.iter().for_each(|v| v.reload());
		only
	}

	/// The Lua page on `pane`, if it was shown.
	pub(super) fn script_on(&self, pane: PaneId) -> Option<super::luaview::LuaView> {
		self.scripts.borrow().get(&pane).cloned()
	}

	/// The script on `pane` starts anew.
	pub(super) fn restart_script(&self, pane: PaneId) {
		self.scripts.borrow_mut().remove(&pane);
		if self.page() == pane.page_id() {
			self.render();
		}
	}

	/// The active Lua page, if it is one.
	pub fn lua_view(&self) -> Option<super::luaview::LuaView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Lua(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The active DataQuest view, if it is one.
	pub fn dataquest_view(&self) -> Option<super::dataquest::DataQuestView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::DataQuest(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The active Question view, if it is one.
	pub fn question_view(&self) -> Option<super::question::QuestionView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Question(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The Notes views on the current page.
	pub fn notes_views(&self) -> Vec<notes::NotesView> {
		let views = self.views.borrow();
		let notes = views.iter().filter_map(|v| match v {
			View::Notes(n) => Some(n.clone()),
			_ => None,
		});
		notes.collect()
	}

	/// The Shell views on the current page.
	pub fn shell_views(&self) -> Vec<python::ShellView> {
		self.views
			.borrow()
			.iter()
			.filter_map(|v| match v {
				View::Shell(s) => Some(s.clone()),
				_ => None,
			})
			.collect()
	}

	/// Drops the problems' engines; the next evaluation starts fresh ones (Refresh Libraries).
	pub fn restart_cas(&self) {
		self.cas.borrow_mut().clear();
	}

	/// The Program Editor of the active pane, and the page's first Calculator (Run pastes there).
	pub fn program_view(&self) -> (Option<program::ProgramView>, Option<calc::CalcView>) {
		let views = self.views.borrow();
		let p = match views.get(self.active.get()) {
			Some(View::Program(v)) => Some(v.clone()),
			_ => None,
		};
		let c = views.iter().find_map(|v| match v {
			View::Calc(c) => Some(c.clone()),
			_ => None,
		});
		(p, c)
	}

	/// The Calculator view of the active pane.
	pub fn calc_view(&self) -> Option<calc::CalcView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Calc(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The Calculator view that shows `pane` now.
	pub(super) fn calc_at(&self, pane: PaneId) -> Option<calc::CalcView> {
		self.views.borrow().iter().find_map(|v| match v {
			View::Calc(v) if v.pane() == pane => Some(v.clone()),
			_ => None,
		})
	}

	/// The Notes view of the active pane.
	pub fn notes_view(&self) -> Option<notes::NotesView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Notes(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The Lists & Spreadsheet view of the active pane.
	pub fn lists_view(&self) -> Option<lists::ListsView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Lists(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The Python Shell view of the active pane.
	pub fn shell_view(&self) -> Option<python::ShellView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Shell(v)) => Some(v.clone()),
			_ => None,
		}
	}

	/// The Python editor view of the active pane.
	pub fn python_view(&self) -> Option<python::EditorView> {
		match self.views.borrow().get(self.active.get()) {
			Some(View::Python(v)) => Some(v.clone()),
			_ => None,
		}
	}

	// ----- toolbox -----

	/// The Document Tools menu of the active application.
	pub fn tools_menu(&self) -> Option<gio::Menu> {
		let kind = self.active_kind()?;
		match kind {
			AppKind::Calculator => {
				let menu = crate::model::calcmenu::MENU;
				// The Scratchpad has no Functions & Programs, the last item.
				let shown = menu.len() - usize::from(self.is_scratchpad());
				Some(calc_menu(&menu[..shown], "calc-menu"))
			}
			AppKind::Notes => {
				let hidden = self.notes_view().is_some_and(|v| v.answer_hidden());
				Some(calc_menu(&crate::model::mathbox::menu(hidden), "calc-menu"))
			}
			AppKind::PythonEditor => {
				use crate::model::pymenu::{EDITOR, modules};
				let m = calc_menu(&EDITOR[..EDITOR.len() - 2], "python-menu");
				let end = m
					.item_link(m.n_items() - 1, gio::MENU_LINK_SECTION)
					.and_downcast::<gio::Menu>()?;
				// An action of their own: some of these snippets stand in Math and TI Hub too.
				for (key, item) in ["A", "B"].iter().zip(modules(self.python.module())) {
					if let crate::model::calcmenu::Item::Sub(label, items) = item {
						let i = gio::MenuItem::new_submenu(Some(label), &calc_menu(items, "python-module"));
						i.set_attribute_value("key", Some(&key.to_variant()));
						end.append_item(&i);
					}
				}
				Some(m)
			}
			AppKind::Graphs if self.space_view().is_some() => self.space_view().map(|v| v.tools()),
			AppKind::Graphs if self.geometry_view().is_some() => {
				let tools = self.geometry_view().map(|v| v.tools());
				tools.map(|t| action_menu(&t, &crate::model::geometrymenu::action))
			}
			AppKind::Graphs => {
				let mut menu = crate::model::graphsmenu::MENU.to_vec();
				if self.is_scratchpad() {
					menu.retain(|i| i.label() != "Geometry");
				}
				Some(action_menu(&menu, &crate::model::graphsmenu::action))
			}
			// Each item's action greys with the selection as TI's (facts "Enable rules").
			AppKind::Lists => {
				let items = self.lists_view().map_or(crate::model::lists::MENU, |v| v.items());
				Some(action_menu(items, &|c| crate::model::lists::action(c).into()))
			}
			AppKind::ProgramEditor => Some(calc_menu(crate::model::progmenu::MENU, "program-menu")),
			AppKind::DataStats => Some(datastats::tools_menu(self.datastats_view().as_ref())),
			AppKind::Question => Some(super::question::tools_menu(self.question_view().as_ref())),
			AppKind::Vernier => Some(super::dataquest::tools_menu(self.dataquest_view().as_ref())),
			AppKind::Lua => self.lua_view()?.tools_menu(),
			AppKind::PythonShell => {
				let m = calc_menu(crate::model::pymenu::SHELL, "python-menu");
				let names = |list: Vec<String>| {
					let menu = gio::Menu::new();
					for n in &list {
						let i = gio::MenuItem::new(Some(n), None);
						i.set_action_and_target_value(Some("win.python-var"), Some(&n.to_variant()));
						menu.append_item(&i);
					}
					if list.is_empty() {
						menu.append(Some("<none>"), Some("win.unavailable"));
					}
					menu
				};
				let vars = gio::Menu::new();
				for (k, label, list) in [
					("1", "Vars: Last Run Program", self.python.run_globals()),
					("2", "Vars: All", self.python.globals()),
				] {
					let i = gio::MenuItem::new_submenu(Some(label), &names(list));
					i.set_attribute_value("key", Some(&k.to_variant()));
					vars.append_item(&i);
				}
				let i = gio::MenuItem::new_submenu(Some("Variables"), &vars);
				i.set_attribute_value("key", Some(&"A".to_variant()));
				let section = gio::Menu::new();
				section.append_item(&i);
				m.append_section(None, &section);
				Some(m)
			}
			_ => None,
		}
	}

	/// What page `id` shows, as a number: what it stores, with the text of its programs.
	fn stamp(&self, id: PageId) -> Stamp {
		if let Some(s) = self.stamps.borrow().get(&id) {
			return *s;
		}
		let mut h = std::hash::DefaultHasher::new();
		let doc = self.doc.borrow();
		if let Ok(p) = doc.problem(id.problem).and_then(|p| p.page(id.page)) {
			p.element().hash(&mut h);
			if draws_itself(&p) {
				let symbols = doc.problem(id.problem).ok().and_then(|p| p.element().child("sym"));
				symbols.hash(&mut h);
			}
			for pane in p.panes().filter(|p| p.kind() == AppKind::PythonEditor) {
				if let Ok(App::PythonEditor(e)) = pane.app() {
					e.source.hash(&mut h);
				}
			}
		}
		let stamp = Stamp(h.finish());
		self.stamps.borrow_mut().insert(id, stamp);
		stamp
	}

	/// The Page Sorter's key of page `id`, the `nth` page that shows the same.
	fn page_key(&self, id: PageId, nth: usize) -> RowKey {
		if id == self.page.get() {
			return RowKey::Shown;
		}
		let stamp = self.stamp(id);
		RowKey::Page {
			stamp,
			nth,
			picture: self.thumbs.borrow().contains_key(&stamp),
		}
	}

	/// Bring the Page Sorter up to date: problems with their pages, the current page selected. A row whose page did
	/// not change stays, also where pages before it came or went.
	pub fn fill_sorter(&self, list: &gtk::ListBox) {
		let mut old: HashMap<RowKey, SorterRow> = self.rows.take().into_iter().map(|r| (r.key.clone(), r)).collect();
		let doc = self.doc.borrow();
		let mut seen: HashMap<Stamp, usize> = HashMap::new();
		let mut rows = Vec::new();
		let mut current = None;
		for problem in doc.problems() {
			let key = RowKey::Problem {
				index: problem.index(),
				name: problem.name(),
			};
			let row = old
				.remove(&key)
				.unwrap_or_else(|| self.problem_row(problem.index(), problem.name()));
			row.row.set_widget_name(&format!("problem:{}", problem.index()));
			rows.push(row);
			for page in problem.pages() {
				let id = page.id();
				let mut key = self.page_key(id, 1);
				if let RowKey::Page { stamp, nth, .. } = &mut key {
					let n = seen.entry(*stamp).or_default();
					*n += 1;
					*nth = *n;
				}
				let row = old.remove(&key).unwrap_or_else(|| self.page_row(key));
				let kinds: Vec<&str> = page.panes().map(|p| pane_name(&p)).collect();
				let text = format!("{}  {}", model::page_label(id), kinds.join(", "));
				if row.label.label() != text {
					row.label.set_label(&text);
				}
				row.row.set_widget_name(&format!("page:{}:{}", id.problem, id.page));
				if row.key == RowKey::Shown {
					current = Some(row.row.clone());
				}
				rows.push(row);
			}
		}
		drop(doc);
		// A row keeps its selected state outside the list, and then cannot be selected again.
		list.unselect_all();
		if rows.iter().all(|r| r.row.parent().is_none()) {
			// Another document was in the list, which begins at its top now.
			self.sorter_at.set(None);
		}
		let keep: HashSet<&gtk::ListBoxRow> = rows.iter().map(|r| &r.row).collect();
		let mut c = list.first_child();
		while let Some(w) = c {
			c = w.next_sibling();
			if w.downcast_ref::<gtk::ListBoxRow>().is_none_or(|r| !keep.contains(r)) {
				list.remove(&w);
			}
		}
		for (at, r) in (0..).zip(&rows) {
			if list.row_at_index(at).as_ref() != Some(&r.row) {
				if r.row.parent().is_some() {
					list.remove(&r.row);
				}
				list.insert(&r.row, at);
			}
		}
		list.select_row(current.as_ref());
		*self.rows.borrow_mut() = rows;
		self.laid_out.set(false);
		self.draw_sorter(list);
	}

	/// Once the rows have their places: bring the current page into sight after a page change, and draw the pages in
	/// sight, as many each frame as it has time for.
	pub fn draw_sorter(&self, list: &gtk::ListBox) {
		if self.drawing.replace(true) {
			return;
		}
		let weak = self.downgrade();
		list.add_tick_callback(move |list, _| {
			let Some(t) = weak.upgrade() else {
				return glib::ControlFlow::Break;
			};
			// New and moved rows get their places and heights with the next layout, which can come some frames later
			// while the window takes a new size. The rows of a document behind another one are not in the list.
			let no_place = |r: &SorterRow| r.row.parent().is_some() && r.row.height() == 0;
			let waits = || list.is_mapped() && t.rows.borrow().iter().any(no_place);
			if !t.laid_out.replace(true) || waits() {
				return glib::ControlFlow::Continue;
			}
			if list.is_mapped()
				&& t.sorter_at.replace(Some(t.page.get())) != Some(t.page.get())
				&& let (Some(r), Some(a)) = (list.selected_row(), list.adjustment())
				&& let Some(b) = r.compute_bounds(list)
			{
				a.clamp_page(b.y().into(), (b.y() + b.height()).into());
				// Ends a glide to the row that has the keyboard, which would go on from here. No glide to this one
				// either: each row on the way would come into sight and get its picture.
				a.set_value(a.value());
			}
			let start = std::time::Instant::now();
			while t.draw_row(list) {
				if start.elapsed() > SORTER_WORK {
					return glib::ControlFlow::Continue;
				}
			}
			t.drawing.set(false);
			glib::ControlFlow::Break
		});
	}

	/// Put its picture into the first row in sight that waits for one: the page's own views when it draws itself, else
	/// a read-only rendering of what it stores.
	fn draw_row(&self, list: &gtk::ListBox) -> bool {
		let Some(a) = list.adjustment() else { return false };
		let next = {
			let rows = self.rows.borrow();
			let next = rows.iter().find(|r| r.waits && in_sight(&r.row, list, &a));
			next.map(|r| r.row.clone())
		};
		let Some((row, page)) = next.and_then(|r| Some((r.clone(), row_page(r.upcast_ref())?))) else {
			return false;
		};
		let (picture, views) = self.page_picture(page);
		if let Some(r) = self.rows.borrow_mut().iter_mut().find(|r| r.row == row) {
			r.waits = false;
			r.zoom.set_child(Some(&picture));
			r.views = views;
		}
		true
	}

	/// The picture of a page that is not shown, and the views that draw it.
	fn page_picture(&self, page: PageId) -> (super::panes::Panes, Vec<View>) {
		let own = {
			let doc = self.doc.borrow();
			let problem = doc.problem(page.problem);
			problem.and_then(|p| p.page(page.page)).is_ok_and(|p| draws_itself(&p))
		};
		if !own {
			return (self.build_preview(page), Vec::new());
		}
		let mut views: Vec<View> = Vec::new();
		let (apps, layout) = self.apps_of(page);
		let places = self.places(page, layout);
		let holder = super::panes::Panes::new(layout, false);
		let total = apps.len();
		for (i, (id, app, table)) in apps.into_iter().enumerate() {
			let view = self.view_of(id, app, table);
			if let View::DataQuest(v) = &view {
				// A picture takes no part in a collection.
				v.detach();
			}
			let frame = gtk::Frame::builder()
				.child(&view.widget())
				.hexpand(true)
				.vexpand(true)
				.build();
			holder.attach(&frame, model::layout_cell(layout.code, total, places[i]));
			views.push(view);
		}
		(holder, views)
	}

	/// The Page Sorter row of a problem: its name, which Rename turns into an entry.
	fn problem_row(&self, index: usize, stored: String) -> SorterRow {
		let key = RowKey::Problem {
			index,
			name: stored.clone(),
		};
		let label = if stored.is_empty() {
			format!("Problem {}", index + 1)
		} else {
			stored.clone()
		};
		let head = cut_label();
		head.set_label(&label);
		head.add_css_class("heading");
		let entry = gtk::Entry::builder().text(&label).build();
		entry.set_widget_name("problem-name");
		super::notes::keep_xml_chars_in(&entry);
		let stack = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(false).build();
		stack.add_named(&head, Some("label"));
		stack.add_named(&entry, Some("edit"));
		let row = gtk::ListBoxRow::builder()
			.child(&stack)
			.selectable(false)
			.activatable(false)
			.build();
		self.add_drop(&row);
		let weak = self.downgrade();
		let shown = label.clone();
		let store = Rc::new(move |e: &gtk::Entry| {
			let Some(t) = weak.upgrade() else { return };
			let name = e.text().trim().to_owned();
			if name != shown && name != stored {
				t.apply(Edit::RenameProblem { problem: index, name });
			}
		});
		let enter = store.clone();
		entry.connect_activate(move |e| {
			if end_rename(e) {
				enter(e);
			}
		});
		let keys = gtk::EventControllerKey::new();
		keys.connect_key_pressed(move |c, key, _, _| {
			if key != gtk::gdk::Key::Escape {
				return glib::Propagation::Proceed;
			}
			if let Some(e) = c.widget().and_downcast::<gtk::Entry>() {
				e.set_text(&label);
				end_rename(&e);
			}
			glib::Propagation::Stop
		});
		entry.add_controller(keys);
		let focus = gtk::EventControllerFocus::new();
		focus.connect_leave(move |c| {
			let Some(e) = c.widget().and_downcast::<gtk::Entry>() else {
				return;
			};
			let store = store.clone();
			// The new focus is known after this signal. Not when only the window lost the keys, or for its own menu.
			glib::idle_add_local_once(move || {
				let kept = e.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(&e));
				if !kept && show_name(&e) {
					store(&e);
				}
			});
		});
		entry.add_controller(focus);
		// TI's problem menu (ProblemTreeMenu); one clipboard holds a page or a problem, so Paste is shared.
		self.add_menu(
			&row,
			&[
				&[
					("Cut", "win.cut-problem"),
					("Copy", "win.copy-problem"),
					("Paste", "win.paste-page"),
				],
				INSERT_ITEMS,
				&[("Rename", "win.rename-problem"), ("Delete", "win.delete-problem")],
			],
		);
		SorterRow {
			key,
			row,
			label: head,
			zoom: super::zoom::Zoom::default(),
			waits: false,
			views: Vec::new(),
		}
	}

	/// The Page Sorter row of `page`: its number and applications over its picture.
	fn page_row(&self, key: RowKey) -> SorterRow {
		let label = cut_label();
		label.set_margin_start(16);
		let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
		b.append(&label);
		let (picture, zoom) = self.thumbnail(&key);
		b.append(&picture);
		let row = gtk::ListBoxRow::builder().child(&b).build();
		let drag = gtk::DragSource::new();
		drag.set_actions(gtk::gdk::DragAction::MOVE);
		let weak = self.downgrade();
		drag.connect_prepare(move |d, _, _| {
			// The Scratchpad keeps its two pages.
			weak.upgrade().filter(|t| !t.is_scratchpad())?;
			let id = row_page(&d.widget()?)?;
			let value = format!("{}:{}", id.problem, id.page);
			Some(gtk::gdk::ContentProvider::for_value(&value.to_value()))
		});
		row.add_controller(drag);
		self.add_drop(&row);
		self.add_menu(
			&row,
			&[
				&[
					("Cut", "win.cut-page"),
					("Copy", "win.copy-page"),
					("Paste", "win.paste-page"),
				],
				INSERT_ITEMS,
				&[("Delete", "win.delete-page")],
			],
		);
		SorterRow {
			waits: matches!(key, RowKey::Page { picture: false, .. }),
			key,
			row,
			label,
			zoom,
			views: Vec::new(),
		}
	}

	/// The Page Sorter picture of every page, for the keypad's page sorter; [`DocTab::draw_pictures`] makes the rest.
	pub fn page_pictures(&self) -> Vec<PagePicture> {
		let doc = self.doc.borrow();
		doc.problems()
			.flat_map(|p| p.pages().map(|p| p.id()).collect::<Vec<_>>())
			.map(|page| {
				let key = self.page_key(page, 1);
				let (frame, zoom) = self.thumbnail(&key);
				PagePicture {
					frame,
					page,
					zoom,
					waits: Cell::new(matches!(key, RowKey::Page { picture: false, .. })),
					views: RefCell::default(),
				}
			})
			.collect()
	}

	/// Make the pictures in sight, as many as one frame has time for; `true` while there is more to do. `a` scrolls
	/// `grid`, which holds them.
	pub fn draw_pictures(&self, pictures: &[PagePicture], grid: &gtk::Grid, a: &gtk::Adjustment) -> bool {
		let start = std::time::Instant::now();
		for p in pictures.iter().filter(|p| p.waits.get()) {
			// The first frame lays them out.
			if p.frame.height() == 0 || start.elapsed() > SORTER_WORK {
				return true;
			}
			if in_sight(&p.frame, grid, a) {
				let (picture, views) = self.page_picture(p.page);
				p.zoom.set_child(Some(&picture));
				p.views.replace(views);
				p.waits.set(false);
			}
		}
		false
	}

	/// The Page Sorter's picture of a page: the page itself when it is the one shown, else the page as it was when it
	/// was left, else nothing until [`DocTab::draw_row`].
	fn thumbnail(&self, key: &RowKey) -> (gtk::Frame, super::zoom::Zoom) {
		let picture: Option<gtk::gdk::Paintable> = match key {
			RowKey::Shown => Some(gtk::WidgetPaintable::new(Some(&self.content)).upcast()),
			RowKey::Page { stamp, .. } => self.thumbs.borrow().get(stamp).cloned(),
			RowKey::Problem { .. } => None,
		};
		// 50 %: 160 × 109 pixels for a handheld page.
		let zoom = super::zoom::Zoom::default();
		zoom.set_zoom(Some(50));
		zoom.set_child(picture.map(|p| gtk::Picture::for_paintable(&p)).as_ref());
		zoom.set_overflow(gtk::Overflow::Hidden);
		zoom.set_can_target(false);
		// A picture: its rendered page must not take the keyboard focus (Tab would walk into it).
		zoom.set_can_focus(false);
		let frame = gtk::Frame::builder()
			.child(&zoom)
			.halign(gtk::Align::Start)
			.margin_start(16)
			.margin_bottom(4)
			.build();
		frame.set_widget_name("thumb");
		frame.add_css_class("page-thumb");
		(frame, zoom)
	}

	/// A read-only rendering of what page `id` stores.
	fn build_preview(&self, id: PageId) -> super::panes::Panes {
		let doc = self.doc.borrow();
		let layout = doc
			.problem(id.problem)
			.and_then(|p| p.page(id.page))
			.map_or(Layout::SINGLE, |p| p.layout());
		let places = self.places(id, layout);
		let panes = doc.saved_page(id).map(|p| p.panes).unwrap_or_default();
		let page = super::panes::Panes::new(layout, false);
		for (i, pane) in panes.iter().enumerate() {
			let content = preview::pane_content(&pane.content);
			content.set_margin_top(8);
			content.set_margin_start(8);
			content.set_margin_end(8);
			content.set_valign(gtk::Align::Start);
			// A long history is cut at the pane's edge, as on the page.
			let cut = gtk::ScrolledWindow::builder()
				.child(&content)
				.hscrollbar_policy(gtk::PolicyType::External)
				.vscrollbar_policy(gtk::PolicyType::External)
				.build();
			let frame = gtk::Frame::new(None);
			frame.set_child(Some(&cut));
			let place = places.get(i).copied().unwrap_or(i);
			page.attach(&frame, model::layout_cell(layout.code, panes.len(), place));
		}
		page
	}

	/// A right-click menu on a Page Sorter row, in `sections`: goes to its page first, as TI selects the row.
	fn add_menu(&self, row: &gtk::ListBoxRow, sections: &'static [&'static [(&'static str, &'static str)]]) {
		let menu = gtk::GestureClick::builder().button(gtk::gdk::BUTTON_SECONDARY).build();
		let weak = self.downgrade();
		menu.connect_pressed(move |g, _, x, y| {
			let (Some(t), Some(row)) = (weak.upgrade(), g.widget()) else {
				return;
			};
			let (name, Some(page)) = (row.widget_name(), row_page(&row)) else {
				return;
			};
			t.go_to(page);
			let Some(w) = t.window() else { return };
			w.focus_sorter();
			// Going to the page made it a new row: the menu belongs there.
			let Some(row) = find_row(&w.sorter, &name) else { return };
			let m = gio::Menu::new();
			for items in sections {
				let s = gio::Menu::new();
				for (label, action) in *items {
					s.append(Some(label), Some(action));
				}
				m.append_section(None, &s);
			}
			super::popup_menu(row.upcast_ref(), &m, x, y);
		});
		row.add_controller(menu);
	}

	fn add_drop(&self, row: &gtk::ListBoxRow) {
		let drop = gtk::DropTarget::new(glib::Type::STRING, gtk::gdk::DragAction::MOVE);
		let weak = self.downgrade();
		drop.connect_drop(move |d, value, _, _| {
			let (Some(t), Some(to)) = (weak.upgrade(), d.widget().and_then(|r| row_page(&r))) else {
				return false;
			};
			let Some(from) = value.get::<String>().ok().and_then(|s| {
				let (a, b) = s.split_once(':')?;
				Some(PageId {
					problem: a.parse().ok()?,
					page: b.parse().ok()?,
				})
			}) else {
				return false;
			};
			t.move_page(from, to);
			true
		});
		row.add_controller(drop);
	}
}

/// Leave the problem-name editor in a Page Sorter row without storing; the keyboard goes back to the sorter.
/// An application menu (`model::calcmenu::Item`) as sections split at TI's separators; insert items run
/// `win.<insert>`. Each item carries its TI key in a `key` attribute; items the app does not have use
/// `win.unavailable`, which is never enabled.
pub(super) fn calc_menu(items: &[crate::model::calcmenu::Item], insert: &str) -> gio::Menu {
	action_menu(items, &|_| insert.into())
}

/// [`calc_menu`] with each insert item's action named by `action` from its text, so items can grey one by one.
pub(super) fn action_menu(items: &[crate::model::calcmenu::Item], action: &dyn Fn(&str) -> String) -> gio::Menu {
	use crate::model::calcmenu::{Item, key};
	let m = gio::Menu::new();
	let mut section = gio::Menu::new();
	let mut n = 0;
	for i in items {
		let item = match i {
			Item::Separator => {
				m.append_section(None, &section);
				section = gio::Menu::new();
				continue;
			}
			Item::Sub(label, sub) => gio::MenuItem::new_submenu(Some(label), &action_menu(sub, action)),
			Item::Insert(label, text) => {
				let item = gio::MenuItem::new(Some(label), None);
				item.set_action_and_target_value(Some(&format!("win.{}", action(text))), Some(&text.to_variant()));
				item
			}
			Item::Action(label, action) => gio::MenuItem::new(Some(label), Some(&format!("win.{action}"))),
			Item::Off(label) => gio::MenuItem::new(Some(label), Some("win.unavailable")),
		};
		let label = match i {
			Item::Insert(_, "selection-guides") if super::geometry::guides::hidden() => "Show Object Selection Guides",
			_ => i.label(),
		};
		item.set_label(Some(&nspire_math::chars::to_unicode(label)));
		item.set_attribute_value("key", Some(&key(n).to_string().to_variant()));
		n += 1;
		section.append_item(&item);
	}
	m.append_section(None, &section);
	m
}

/// The name of a problem in place of its field; `false` when it shows already.
fn show_name(entry: &gtk::Entry) -> bool {
	let stack = entry.parent().and_downcast::<gtk::Stack>();
	let edited = stack.filter(|s| s.visible_child_name().as_deref() == Some("edit"));
	edited.inspect(|s| s.set_visible_child_name("label")).is_some()
}

fn end_rename(entry: &gtk::Entry) -> bool {
	let edited = show_name(entry);
	if let Some(list) = entry
		.ancestor(gtk::ListBox::static_type())
		.and_downcast::<gtk::ListBox>()
		&& let Some(r) = list.selected_row()
	{
		r.grab_focus();
	}
	edited
}

/// What a page shows, as a number: pages with the same one draw alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Stamp(u64);

/// What a Page Sorter row draws: a row with the same key can stay.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum RowKey {
	/// A problem's name.
	Problem { index: usize, name: String },
	/// The page shown, drawn live.
	Shown,
	/// The `nth` page that shows this, drawn from its picture or from what it stores.
	Page { stamp: Stamp, nth: usize, picture: bool },
}

/// What `w` shows now; `None` while it has nothing to draw. A paintable's own `current_image` is empty from a change
/// to the next frame.
fn picture_of(w: &impl IsA<gtk::Widget>) -> Option<gtk::gdk::Paintable> {
	let (width, height) = (w.width() as f32, w.height() as f32);
	let now = gtk::Snapshot::new();
	gtk::WidgetPaintable::new(Some(w)).snapshot(&now, width.into(), height.into());
	let picture = gtk::Snapshot::new();
	picture.append_node(now.to_node()?);
	picture.to_paintable(Some(&gtk::graphene::Size::new(width, height)))
}

/// A row of the Page Sorter.
struct SorterRow {
	key: RowKey,
	row: gtk::ListBoxRow,
	label: gtk::Label,
	/// Holds the picture.
	zoom: super::zoom::Zoom,
	/// The page's own views are still to be put into `zoom`.
	waits: bool,
	views: Vec<View>,
}

/// A page's picture in the keypad's page sorter.
pub struct PagePicture {
	/// The frame around the picture, empty until the page comes into sight.
	pub frame: gtk::Frame,
	page: PageId,
	zoom: super::zoom::Zoom,
	/// The picture is still to be put into `zoom`.
	waits: Cell<bool>,
	views: RefCell<Vec<View>>,
}

/// A label of the Page Sorter: cut off where the Toolbox is narrower, its tooltip then has the whole text.
fn cut_label() -> gtk::Label {
	let label = gtk::Label::builder()
		.xalign(0.0)
		.ellipsize(gtk::pango::EllipsizeMode::End)
		.has_tooltip(true)
		.build();
	label.connect_query_tooltip(|l, _, _, _, tip| {
		tip.set_text(Some(&l.label()));
		l.layout().is_ellipsized()
	});
	label
}

/// Whether `w` has its place in `content`, and one in sight. `a` scrolls `content`: right after a scroll the places in
/// the scrolled window are still the old ones.
fn in_sight(w: &impl IsA<gtk::Widget>, content: &impl IsA<gtk::Widget>, a: &gtk::Adjustment) -> bool {
	w.compute_bounds(content).is_some_and(|b| {
		let (top, end) = (f64::from(b.y()), f64::from(b.y() + b.height()));
		end > top && top < a.value() + a.page_size() && end > a.value()
	})
}

/// Whether the Page Sorter draws `page` with its own views: what it stores of a graph or a plot has no picture, that
/// of a spreadsheet no grid, and a DataQuest or Shell page nothing at all.
/// Pages that also run a program or a script keep the plain rendering.
fn draws_itself(page: &PageRef) -> bool {
	use AppKind::{Calculator, DataStats, Graphs, Lists, Notes, PythonShell, Vernier};
	let mut kinds = page.panes().map(|p| p.kind());
	page.panes()
		.any(|p| matches!(p.kind(), Graphs | DataStats | Lists | Vernier | PythonShell))
		&& kinds.all(|k| {
			matches!(
				k,
				Graphs | DataStats | Lists | Vernier | PythonShell | Calculator | Notes
			)
		})
}

/// The page a Page Sorter row stands for; a problem's row, for its first page.
pub(super) fn row_page(row: &gtk::Widget) -> Option<PageId> {
	let name = row.widget_name();
	let mut numbers = name.split(':').skip(1).map(str::parse);
	Some(PageId {
		problem: numbers.next()?.ok()?,
		page: numbers.next().unwrap_or(Ok(0)).ok()?,
	})
}

/// Whether pages or panes can have other numbers after `edit`.
fn moves_panes(edit: &Edit) -> bool {
	matches!(
		edit,
		Edit::AddProblem { .. }
			| Edit::DeleteProblem { .. }
			| Edit::MoveProblem { .. }
			| Edit::PasteProblem { .. }
			| Edit::AddPage { .. }
			| Edit::DeletePage { .. }
			| Edit::MovePage { .. }
			| Edit::PastePage { .. }
			| Edit::SetLayout { .. }
			| Edit::SetPlaces { .. }
			| Edit::SwapApps { .. }
			| Edit::GroupPages { .. }
			| Edit::UngroupPage { .. }
			| Edit::InsertApp { .. }
			| Edit::PasteApp { .. }
			| Edit::RemoveApp { .. }
	)
}

/// The row of `list` with this widget name.
fn find_row(list: &gtk::ListBox, name: &str) -> Option<gtk::ListBoxRow> {
	let mut c = list.first_child();
	while let Some(w) = c {
		if w.widget_name() == name {
			return w.downcast().ok();
		}
		c = w.next_sibling();
	}
	None
}

/// The marker of the active application and of a selected Calculator history item, added to the display once.
fn add_css() {
	thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
	if DONE.replace(true) {
		return;
	}
	if let Some(display) = gtk::gdk::Display::default() {
		let css = gtk::CssProvider::new();
		css.load_from_string(
			// Beside the frame's own border an outline: a wider border would move the page under a pressed pointer.
			"frame.active-pane, frame.selected-app { outline: 1px solid @theme_selected_bg_color; outline-offset: -2px;\n\
			 border-color: @theme_selected_bg_color; }\n\
			 frame.selected-app { outline-color: @theme_fg_color; border-color: @theme_fg_color; }",
		);
		gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
	}
}

fn read_only_label(text: &str) -> gtk::Widget {
	let l = gtk::Label::builder().label(text).xalign(0.0).wrap(true).build();
	l.add_css_class("dim-label");
	l.upcast()
}
