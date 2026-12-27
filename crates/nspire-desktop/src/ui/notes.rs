//! The Notes page: rich text (bold, italic, underline, strikethrough, subscript, superscript, TI's fonts, sizes,
//! text and fill colours) with live math boxes (structural 2D fields stored as
//! linear text) evaluated by the problem's CAS, and images. A Q&A page shows its question with its answer below.
//! Typing is stored paragraph by paragraph through `nspire-doc`'s Notes view, so paragraphs the user did not touch
//! keep their XML.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};
use nspire_cas::{Cas, Outcome};
use nspire_doc::apps::{
	App, BLACK, Font, ImageRef, Inline, MathBox, NO_FILL, Notes, NotesEdit, PALETTE, Paragraph, SHAPES, SIZES,
	Template, TextFormat, chem_box, chem_text, slider_of,
};
use nspire_doc::deps::symbols;
use nspire_doc::image::Image;
use nspire_doc::{Change, Edit, PaneId, ProblemMark};
use nspire_math::MathNode;
use nspire_math::format::{CalculationMode, DisplaySettings};

use super::dialogs;
use super::editor::{DocTab, WeakTab};
use super::graphs::is_dark;
use super::mathview::{self, MathEdit, MathView};
use super::window::WeakWindow;
use crate::cas::{CasWorker, Cause};
use crate::model::doc::{self as model, Piece, ShapeRun};
use crate::model::mathbox;

mod page;
mod shape;
mod slider;

use page::PageText;
use shape::ShapeText;

/// Typing is stored after this pause, and by each command before it runs. Not when the focus leaves: the store draws the
/// Document Tools anew, and GTK hangs when the widget that gets the keyboard goes meanwhile.
const FLUSH_DELAY: Duration = Duration::from_millis(600);

/// What a child anchor in the text holds.
#[derive(Clone)]
enum Anchor {
	Math {
		entry: MathEdit,
		result: gtk::Box,
		original: Option<MathBox>,
		active: bool,
	},
	/// A chem box: its text field and the element it came from.
	Chem {
		entry: gtk::Entry,
		original: Option<nspire_doc::xml::Element>,
	},
	/// A shape: its kind (index in `SHAPES`), its text field and the leaf it came from.
	Shape {
		kind: usize,
		text: ShapeText,
		original: Option<nspire_doc::xml::Element>,
	},
	/// A slider and the leaf it is stored in.
	Slider {
		control: super::slider::Control,
		original: nspire_doc::xml::Element,
	},
	Keep(Inline),
	/// The end of the page that is not built yet, as read: its paragraphs, the first one continuing the paragraph
	/// the anchor stands in.
	Rest(Vec<Vec<Piece>>),
}

/// The boxes and images a Notes page builds at once: the first when it opens, more when the reader or the caret
/// comes near the end of what is built. GTK's text view slows with every anchor faster than linearly: a page naming
/// one image 20 000 times took over a minute to open.
const BATCH: usize = 500;

/// A paragraph with more images than this draws them in strips in the text, without the drag that resizes one.
const CROWD: usize = 200;

/// The width of a strip. GTK and Pango lay a paragraph out in quadratic time, so small images must share one.
const STRIP: i32 = 96;

/// What a Notes page puts on the clipboard for Notes pages. Every other field and program gets its text.
struct Copied {
	paras: Vec<Vec<Piece>>,
	/// The attachments its images name.
	images: HashMap<String, Vec<u8>>,
	from: Weak<Inner>,
}

/// A math box as text for other programs: its input and, once evaluated, its result after the box's symbol, as TI
/// copies them.
fn box_text(text: &str, stored: Option<&MathBox>) -> String {
	let shown = stored.filter(|m| m.text() == text && !matches!(m.setting("iomode"), Some("2" | "3" | "4")));
	match shown.and_then(|m| Some((m, m.result()?.ok()?))) {
		Some((m, r)) => format!(
			"{text} {} {}",
			mathbox::symbol(m.setting("symbol")),
			nspire_math::to_linear(&r)
		),
		None => text.to_owned(),
	}
}

/// Paragraphs as text, a box as its linear text, with its result for a copy.
fn plain(paras: &[Vec<Piece>], results: bool) -> String {
	let text = |p: &Piece| match p {
		Piece::Math { text, original, .. } => box_text(text, original.as_ref().filter(|_| results)),
		Piece::Text { text, .. } => text.clone(),
		Piece::Shape { runs, .. } => runs.iter().map(|r| r.text.as_str()).collect(),
		Piece::Keep(Inline::Other(e)) => chem_text(e).unwrap_or_default(),
		Piece::Keep(_) => String::new(),
	};
	let lines: Vec<String> = paras.iter().map(|p| p.iter().map(text).collect()).collect();
	lines.join("\n")
}

/// What stands at each anchor.
fn by_anchor(anchors: &[(gtk::TextChildAnchor, Anchor)]) -> HashMap<&gtk::TextChildAnchor, &Anchor> {
	anchors.iter().map(|(a, k)| (a, k)).collect()
}

/// The edits that store what an evaluation defined.
fn variables_stored(
	tab: &DocTab,
	problem: usize,
	before: &[nspire_cas::Variable],
	after: &[nspire_cas::Variable],
) -> Vec<Edit> {
	let doc = tab.doc.borrow();
	let vars = doc.problem(problem).map(|p| p.variables()).unwrap_or_default();
	model::variable_edits(problem, &vars, before, after)
}

/// A math box's own settings on top of the document's; one last approximated stays so.
fn settings_of(document: DisplaySettings, m: &MathBox) -> DisplaySettings {
	let mut s = mathbox::box_settings(document, m.setting("digits"), m.setting("angle"));
	if m.setting("comp") == Some("3") {
		s.calculation = CalculationMode::Approximate;
	}
	s
}

/// Runs the boxes `runs` names per problem ([`mathbox::at_open`]) in a document just opened; what they define are
/// the problem's variables then. That is no step, and nothing to save.
pub fn opened(tab: &DocTab, runs: Vec<(usize, Vec<MathBox>)>) {
	runs.into_iter()
		.for_each(|(problem, boxes)| run_opened(tab, problem, &boxes));
}

fn run_opened(tab: &DocTab, problem: usize, boxes: &[MathBox]) {
	let document = tab.doc.borrow().display_settings();
	let jobs: Vec<_> = boxes
		.iter()
		.filter(|m| mathbox::notice(m.text()).is_none())
		.filter_map(|m| Some((m.expr()?.clone(), settings_of(document, m))))
		.collect();
	let (cas, weak, sets) = (tab.cas(problem), tab.downgrade(), tab.sets.get());
	let Some(mark) = tab.mark(problem) else { return };
	let mut io = cas.box_io(Arc::default(), Cause::Change);
	glib::spawn_future_local(async move {
		let ran = cas
			.call(move |c| {
				let before = c.variables();
				for (node, settings) in &jobs {
					let _ = io.run(c, node, settings);
				}
				(before, c.variables())
			})
			.await;
		let (Some((before, after)), Some(tab)) = (ran, weak.upgrade()) else {
			return;
		};
		// Another problem may stand before it now.
		let Some(problem) = tab.problem_of(&mark) else { return };
		if tab.is_current(problem, &cas, sets) {
			let edits = variables_stored(&tab, problem, &before, &after);
			return tab.settle(edits);
		}
		// The user changed a variable meanwhile.
		let boxes = tab.doc.borrow().problem(problem).map(|p| mathbox::at_open(&p));
		if tab.is_engine(problem, &cas) {
			tab.reset_cas(problem);
		}
		if let Some(boxes) = boxes.ok().filter(|b| !b.is_empty()) {
			run_opened(&tab, problem, &boxes);
		}
	});
}

/// A change of variables, for the math boxes that follow it.
#[derive(Clone)]
pub struct Follow {
	/// Its problem.
	pub problem: ProblemMark,
	names: Vec<String>,
	/// The boxes whose run made the change.
	own: Vec<MathBox>,
	/// Its undo step.
	pub cause: u64,
	/// The step since which the boxes have run: once that is undone, they run again.
	pub done: Option<u64>,
	/// The engine they run on.
	pub on: Option<CasWorker>,
}

/// After variables changed: the math boxes that define others from them run again ([`mathbox::followers`]), and a
/// box that had given one of them its value keeps only the name ([`mathbox::overtaken`]). One Undo takes that back
/// with the change. `again`: Undo and Redo bring their boxes along, so only changes whose boxes still wait count.
pub fn follow(tab: &DocTab, changes: &[Change], again: bool) {
	let mut changed: BTreeMap<usize, Vec<String>> = BTreeMap::new();
	for c in changes {
		if let Change::Variables { problem, names } = c {
			changed.entry(*problem).or_default().extend(names.iter().cloned());
		}
	}
	let own = if again { Vec::new() } else { tab.own_boxes.take() };
	for (problem, names) in changed {
		if let Some((cause, mark)) = tab.newest_step().filter(|_| !again).zip(tab.mark(problem)) {
			tab.follows.borrow_mut().push(Follow {
				problem: mark,
				names,
				own: own.clone(),
				cause,
				done: None,
				on: None,
			});
		}
		run_followers(tab, problem);
	}
}

/// Runs the boxes that wait in `problem`, on an engine that no older run of them has changed.
pub(super) fn run_followers(tab: &DocTab, problem: usize) {
	let Some(mark) = tab.mark(problem) else { return };
	let mut waiting = tab.waiting(&mark);
	let running = |f: &Follow| f.on.as_ref().is_some_and(|c| tab.is_engine(problem, c));
	if waiting.iter().all(running) {
		return;
	}
	if waiting.iter().any(running) {
		tab.reset_cas(problem);
	}
	let causes: Vec<u64> = waiting.iter().map(|f| f.cause).collect();
	let (mut own, mut old, mut groups) = (Vec::new(), Vec::new(), Vec::new());
	let document = {
		let doc = tab.doc.borrow();
		let Ok(p) = doc.problem(problem) else { return };
		// What ran for a later change has the values of the earlier ones too.
		let mut later: Vec<Vec<String>> = Vec::new();
		while let Some(f) = waiting.pop() {
			if later.iter().any(|l| f.names.iter().all(|n| l.contains(n))) {
				continue;
			}
			let mut boxes = mathbox::followers(&p, &f.names, &f.own);
			let mut taken = mathbox::overtaken(&p, &f.names, &f.own);
			boxes.retain(|b| !own.contains(&b.1));
			taken.retain(|t| !own.contains(&t.1));
			own.extend(f.own);
			own.extend(boxes.iter().map(|b| b.1.clone()));
			own.extend(taken.iter().map(|t| t.1.clone()));
			groups.push(boxes);
			old.extend(taken);
			later.push(f.names);
		}
		doc.display_settings()
	};
	let boxes: Vec<(PaneId, MathBox)> = groups.into_iter().rev().flatten().collect();
	// The page in sight keeps its caret when the change starts from it.
	let shown = tab.page();
	let mut panes = old.iter().map(|o| o.0).chain(boxes.iter().map(|b| b.0));
	let first = panes.clone().next();
	let Some(pane) = panes
		.find(|p| (p.problem, p.page) == (shown.problem, shown.page))
		.or(first)
	else {
		return tab.followed(&mark, &causes);
	};
	let runs: Vec<MathBox> = boxes.into_iter().map(|(_, m)| m).collect();
	let jobs: Vec<_> = runs
		.iter()
		.filter_map(|m| Some((m.expr()?.clone(), settings_of(document, m))))
		.collect();
	let names: Vec<_> = old
		.iter()
		.map(|(_, m, name)| (MathNode::Symbol(name.clone()), settings_of(document, m)))
		.collect();
	let (cas, weak) = (tab.cas(problem), tab.downgrade());
	for f in tab.follows.borrow_mut().iter_mut() {
		if f.problem == mark && causes.contains(&f.cause) {
			f.on = Some(cas.clone());
		}
	}
	let mut io = cas.box_io(Arc::default(), Cause::Change);
	glib::spawn_future_local(async move {
		let ran = cas
			.call(move |c| {
				let before = c.variables();
				// A box that fails now keeps its variable and its result as they are.
				let mut run_all = |jobs: &[(MathNode, DisplaySettings)]| -> Vec<_> {
					jobs.iter().map(|(n, s)| io.run(c, n, s).ok()).collect()
				};
				let (results, values) = (run_all(&jobs), run_all(&names));
				(before, c.variables(), results, values)
			})
			.await;
		let Some(tab) = weak.upgrade() else { return };
		let Some(problem) = tab.problem_of(&mark) else { return };
		let Some((before, after, results, values)) = ran else {
			// The engine ended in a panic: the same run would end the next one too.
			if tab.is_engine(problem, &cas) {
				runs.iter().for_each(|m| tab.box_ran(m, false));
				tab.followed(&mark, &causes);
			}
			return;
		};
		// Undo or another change came meanwhile: these results are of values that are gone.
		if !tab.is_engine(problem, &cas) {
			return run_followers(&tab, problem);
		}
		for (m, o) in runs.iter().zip(&results) {
			tab.box_ran(m, o.is_some());
		}
		let with = |m: &MathBox, o: Outcome| m.with_result(&o.display, &o.full, m.setting("comp") == Some("3"));
		let mut swaps: Vec<_> = runs
			.into_iter()
			.zip(results)
			.filter_map(|(m, o)| Some((m.clone(), with(&m, o?))))
			.collect();
		own.extend(swaps.iter().map(|s| s.1.clone()));
		let names = old.into_iter().zip(values);
		swaps.extend(names.filter_map(|((_, m, name), o)| Some((m.clone(), with(&m.with_text(&name), o?)))));
		swaps.retain(|(old, new)| old != new);
		let mut edits = variables_stored(&tab, problem, &before, &after);
		if let Ok(p) = tab.doc.borrow().problem(problem) {
			edits.extend(mathbox::swap(&p, &swaps));
		}
		tab.followed(&mark, &causes);
		if edits.is_empty() {
			return;
		}
		tab.own_boxes.replace(own);
		let stored = tab.store_followers(edits, pane);
		tab.own_boxes.take();
		if stored {
			for v in tab.notes_views() {
				v.adopt(&swaps);
			}
		}
	});
}

/// `doc` as a file gets it: a box whose stored result is of older values, and whose run with the new ones failed, has
/// no result there. `None` when there is no such box.
pub fn without_stale(tab: &DocTab, doc: &nspire_doc::Document) -> Option<nspire_doc::Document> {
	let failed = tab.failed.borrow();
	if failed.is_empty() {
		return None;
	}
	let mut copy = None;
	for p in doc.problems() {
		let panes = p.pages().flat_map(|p| p.panes().map(|p| p.id()).collect::<Vec<_>>());
		let old = panes.flat_map(|p| tab.outdated(p)).filter(|m| failed.contains(m));
		let swaps: Vec<_> = old
			.map(|m| {
				// It stays an evaluated box, so it runs when the document opens and after the next change.
				let comp = m.setting("comp").unwrap_or("2").to_owned();
				let new = m.without_result().with_setting("comp", &comp);
				(m, new)
			})
			.collect();
		for e in mathbox::swap(&p, &swaps) {
			let _ = copy.get_or_insert_with(|| doc.clone()).apply(e);
		}
	}
	copy
}

/// The tag that sets a shape on the text's baseline; formats leave it alone.
const SHAPE_RISE: &str = "shape-rise";

/// The marks TI draws before the text of Angle, Triangle and Circle (ui-reference 12.13.1).
const SHAPE_GLYPHS: [&str; 3] = ["\u{2220}", "\u{394}", "\u{2299}"];

/// The mark over the text of a Line, Segment, Ray or Vector (`kind` 3–6): a bar, with arrowheads at both ends
/// (Line) or at the right (Ray, Vector).
fn draw_over_mark(a: &gtk::DrawingArea, cr: &gtk::cairo::Context, width: i32, height: i32, kind: usize) {
	let c = a.color();
	cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), c.alpha().into());
	cr.set_line_width(1.0);
	let (w, y) = (f64::from(width) - 1.0, f64::from(height) / 2.0 + 0.5);
	cr.move_to(1.0, y);
	cr.line_to(w, y);
	let head = |cr: &gtk::cairo::Context, x: f64, dx: f64| {
		cr.move_to(x + dx, y - 3.0);
		cr.line_to(x, y);
		cr.line_to(x + dx, y + 3.0);
	};
	if kind == 3 {
		head(cr, 1.0, 3.0);
	}
	if kind != 4 {
		head(cr, w, -3.0);
	}
	let _ = cr.stroke();
}

/// A Notes pane. Clones share it.
#[derive(Clone)]
pub struct NotesView(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	/// The pane's widget.
	pub root: gtk::Box,
	/// The format bar, which the tab shows above the page while this pane is active; `None` for an answer.
	pub format_bar: Option<gtk::FlowBox>,
	/// The text.
	pub view: gtk::TextView,
	buffer: gtk::TextBuffer,
	tab: WeakTab,
	pane: PaneId,
	/// This view edits the answer of a Q&A page.
	answer_part: bool,
	/// The answer's view, on a Q&A page.
	answer: Option<NotesView>,
	/// The answer had the keyboard last.
	answer_focus: Cell<bool>,
	/// A Q&A page's answer is hidden (Templates ▸ Hide Answer (Q&A)): it is not drawn.
	answer_hidden: bool,
	anchors: RefCell<Vec<(gtk::TextChildAnchor, Anchor)>>,
	/// One decoded texture per attachment: a page may name one image thousands of times.
	textures: RefCell<HashMap<String, Option<gdk::Texture>>>,
	/// The images each strip of a crowded paragraph draws.
	images: RefCell<HashMap<gdk::Paintable, Vec<ImageRef>>>,
	/// The rest of the page is built without waiting for the reader.
	whole: Cell<bool>,
	building: Cell<bool>,
	default_format: Cell<TextFormat>,
	typing: Cell<(TextFormat, Option<u32>)>,
	inserted: Cell<Option<(i32, i32)>>,
	loading: Cell<bool>,
	/// The page follows the box with the keyboard: a reader has not scrolled away from it.
	follows: Cell<bool>,
	/// The box that had the keyboard last.
	entered: RefCell<glib::WeakRef<gtk::Widget>>,
	/// A mouse button or a finger is down on the page.
	pressed: Cell<bool>,
	timer: RefCell<Option<glib::SourceId>>,
	detached: Cell<bool>,
	/// Ends the runs of Enter.
	asked: Arc<AtomicBool>,
	/// Ends the runs that only show the page; another one follows after a run took too long.
	drawn: RefCell<Arc<AtomicBool>>,
	/// How often all boxes ran again for the page.
	refreshed: Cell<usize>,
	/// The boxes whose stored result is of older values, for the `refreshed` they were looked up at.
	outdated: RefCell<Option<(usize, Vec<MathBox>)>>,
	/// The names of the problem's variables, which math boxes show in bold.
	known: RefCell<Rc<BTreeSet<String>>>,
	/// Runs of Enter that go on: Esc stops them.
	running: Cell<usize>,
	/// Edits stored before the next paragraph changes (an inserted image's attachment).
	pending: RefCell<Vec<Edit>>,
	/// A math box, not the text, had the keyboard last (Math Box Options are enabled).
	in_box: Cell<bool>,
	/// The shape whose text had the keyboard last, until the page's text or a box has it.
	in_shape: RefCell<Option<ShapeText>>,
	/// The page width that the math boxes and images are fitted to.
	fitted: Cell<f64>,
	/// The colours of the text are those for a dark page.
	dark: Cell<bool>,
	/// The format bar; the answer of a Q&A page shares the question's.
	bar: RefCell<Option<Rc<Bar>>>,
	/// The page's template (the main view's; a template change draws the page again).
	template: Template,
}

/// The format bar's controls that show the format at the caret.
struct Bar {
	/// The text colour button's face and the colour it shows (`tc`).
	text_face: gtk::DrawingArea,
	color: Rc<Cell<u32>>,
	/// The fill colour button's face and the fill it shows (`fc`).
	fill_face: gtk::DrawingArea,
	fill: Rc<Cell<u32>>,
	/// The font list with the row it was last set to from the text, which is not the user's choice.
	font: gtk::DropDown,
	font_shown: Rc<Cell<u32>>,
	/// The size box's text.
	size: gtk::Label,
}

/// The format bar's size box: TI's sizes in a list, and blank for a selection of several sizes, which a
/// GtkDropDown cannot show.
fn size_box() -> (gtk::MenuButton, gtk::Label) {
	let list = gtk::ListBox::new();
	for s in SIZES {
		list.append(&gtk::Label::new(Some(&s.to_string())));
	}
	let text = gtk::Label::builder().label("11").width_chars(2).xalign(0.0).build();
	let shown = text.downgrade();
	list.connect_row_activated(move |l, row| {
		let size = usize::try_from(row.index()).ok().and_then(|i| SIZES.get(i));
		let pop = l.ancestor(gtk::Popover::static_type()).and_downcast::<gtk::Popover>();
		if let (Some(size), Some(pop)) = (size, pop) {
			if pop.is_visible() {
				pop.popdown();
			}
			if let Some(t) = shown.upgrade() {
				t.set_label(&size.to_string());
			}
			let _ = pop.activate_action("win.notes-size", Some(&size.to_string().to_variant()));
		}
	});
	let pop = gtk::Popover::builder().child(&list).has_arrow(false).build();
	let button = gtk::MenuButton::builder()
		.child(&text)
		.popover(&pop)
		.always_show_arrow(true)
		.tooltip_text("Font Size")
		.focus_on_click(false)
		.build();
	(button, text)
}

/// The style buttons in TI's order: face, tooltip and action. The faces are text, not theme icons, which some
/// desktops lack.
const STYLE_BUTTONS: [(&str, &str, &str); 6] = [
	("<b>B</b>", "Bold", "win.notes-bold"),
	("<i>I</i>", "Italic", "win.notes-italic"),
	("<u>U</u>", "Underline", "win.notes-underline"),
	("A<sup>a</sup>", "Superscript", "win.notes-superscript"),
	("A<sub>a</sub>", "Subscript", "win.notes-subscript"),
	("<s>ABC</s>", "Strikethrough", "win.notes-strike"),
];

fn style_button((face, tip, action): (&str, &str, &str)) -> gtk::Button {
	let button = gtk::Button::builder()
		.child(&gtk::Label::builder().label(face).use_markup(true).build())
		.tooltip_text(tip)
		.action_name(action)
		.css_classes(["flat"])
		.focus_on_click(false)
		.build();
	// The letter is a drawing: a screen reader says what the button does.
	button.update_property(&[gtk::accessible::Property::Label(tip)]);
	button
}

/// Format ▸ Format text...: TI's Format Text palette (corpus run o6), which applies each choice at once: font and
/// size, then bold, italic, underline, superscript, subscript and strikethrough.
fn format_text(w: &super::window::Window) {
	let Some(v) = current_view(&w.downgrade()).map(|v| v.target()) else {
		return;
	};
	let dlg = gtk::Window::builder()
		.title("Format Text")
		.transient_for(&w.win)
		.resizable(false)
		.build();
	dlg.insert_action_group("win", Some(&w.win));
	let font = gtk::DropDown::from_strings(&[Font::Sans.name(), Font::Math.name()]);
	font.set_selected(u32::from(v.shown_format().font == Font::Math));
	font.set_tooltip_text(Some("Font"));
	font.connect_selected_notify(|d| {
		if let Some(item) = d.selected_item().and_downcast::<gtk::StringObject>() {
			let _ = d.activate_action("win.notes-font", Some(&item.string().to_variant()));
		}
	});
	let (size, text) = size_box();
	size.set_halign(gtk::Align::Start);
	text.set_label(&v.uniform(|f| f.size).map(|s| s.to_string()).unwrap_or_default());
	let grid = gtk::Grid::builder()
		.row_spacing(4)
		.column_spacing(4)
		.column_homogeneous(true)
		.build();
	for (i, style) in (0..).zip(STYLE_BUTTONS) {
		grid.attach(&style_button(style), i % 3, i / 3, 1, 1);
	}
	let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
	body.set_margin_top(12);
	body.set_margin_bottom(12);
	body.set_margin_start(12);
	body.set_margin_end(12);
	body.append(&font);
	body.append(&size);
	body.append(&grid);
	dlg.set_child(Some(&body));
	super::dialogs::add_escape(&dlg);
	dlg.present();
}

impl std::ops::Deref for NotesView {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

const FORMAT_TAGS: [&str; 6] = ["bold", "italic", "underline", "strike", "subscript", "superscript"];

fn tag_table() -> gtk::TextTagTable {
	let t = gtk::TextTagTable::new();
	for tag in [
		gtk::TextTag::builder().name("bold").weight(700).build(),
		gtk::TextTag::builder()
			.name("italic")
			.style(pango::Style::Italic)
			.build(),
		gtk::TextTag::builder()
			.name("underline")
			.underline(pango::Underline::Single)
			.build(),
		gtk::TextTag::builder().name("strike").strikethrough(true).build(),
		gtk::TextTag::builder()
			.name("subscript")
			.rise(-3 * pango::SCALE)
			.scale(0.75)
			.build(),
		gtk::TextTag::builder()
			.name("superscript")
			.rise(4 * pango::SCALE)
			.scale(0.75)
			.build(),
	] {
		t.add(&tag);
	}
	t
}

/// The family drawn for TI's `TI-Nspire` font: TI's fonts are not ours to ship.
const MATH_FAMILY: &str = "Serif";

/// The name of the tag that draws the font, size and colours of `f`; `None` for TI's default look (TI-Nspire Sans
/// 11, black, no fill), which has no tag. The name spells the values out, so the tag gives them back exactly.
fn look_name(f: &TextFormat) -> Option<String> {
	let d = TextFormat::default();
	((f.font, f.size, f.color, f.fill) != (d.font, d.size, d.color, d.fill))
		.then(|| format!("look:{}:{}:{}:{}", f.font == Font::Math, f.size, f.color, f.fill))
}

/// An RGB colour of a `tc` or `fc` value (0xRRGGBB, within one step of TI's colours, tns-format 7.1).
fn rgba(v: u32) -> gdk::RGBA {
	let c = |shift: u32| f32::from(((v >> shift) & 255) as u8) / 255.0;
	gdk::RGBA::new(c(16), c(8), c(0), 1.0)
}

/// The colour that text of format `f` shows in, `None` for the theme's: black text keeps that, except on a fill,
/// where it is black as in TI. On a dark page a colour that would not read there is lighter, but not on a fill.
fn text_colour(f: &TextFormat, dark: bool) -> Option<gdk::RGBA> {
	let filled = f.fill != NO_FILL;
	match f.color {
		BLACK => filled.then(|| rgba(0)),
		c => Some(rgba(nspire_plot::page_colour(c, dark && !filled))),
	}
}

/// The tag drawing a look.
fn look_tag(name: &str, f: &TextFormat, dark: bool) -> gtk::TextTag {
	let t = gtk::TextTag::new(Some(name));
	if f.font == Font::Math {
		t.set_family(Some(MATH_FAMILY));
	}
	if f.size != TextFormat::default().size {
		t.set_scale(f64::from(f.size) / f64::from(TextFormat::default().size));
	}
	if f.fill != NO_FILL {
		t.set_background_rgba(Some(&rgba(f.fill)));
	}
	if let Some(c) = text_colour(f, dark) {
		t.set_foreground_rgba(Some(&c));
	}
	t
}

/// The font, size and colours that a tag's name spells out ([`look_name`]).
fn look_of(name: &str) -> Option<TextFormat> {
	let p: Vec<&str> = name.strip_prefix("look:")?.split(':').collect();
	let [math, size, color, fill] = p[..] else { return None };
	Some(TextFormat {
		font: if math == "true" { Font::Math } else { Font::Sans },
		size: size.parse().ok()?,
		color: color.parse().ok()?,
		fill: fill.parse().ok()?,
		..TextFormat::default()
	})
}

/// The palette name of a text colour (`fill`: a fill colour, `None` for none); empty for a colour not in it.
pub(super) fn color_name(v: u32, fill: bool) -> &'static str {
	if fill && v == NO_FILL {
		return "None";
	}
	PALETTE
		.iter()
		.find(|p| if fill { p.1 == v } else { p.2 == v })
		.map_or("", |p| p.0)
}

/// The value of a palette name (`None` is a fill's only).
fn color_value(name: &str, fill: bool) -> Option<u32> {
	if fill && name == "None" {
		return Some(NO_FILL);
	}
	PALETTE
		.iter()
		.find(|p| p.0 == name)
		.map(|p| if fill { p.1 } else { p.2 })
}

/// Format and format entry of the text at `it` (its tags always spell out the whole format).
fn attrs(it: &gtk::TextIter) -> (TextFormat, Option<u32>) {
	let mut f = TextFormat::default();
	let mut id = None;
	for tag in it.tags() {
		let Some(name) = tag.name() else { continue };
		match name.as_str() {
			"bold" => f.bold = true,
			"italic" => f.italic = true,
			"underline" => f.underline = true,
			"strike" => f.strike = true,
			"subscript" => f.subscript = true,
			"superscript" => f.superscript = true,
			n => {
				if let Some(i) = n.strip_prefix("fmt:").and_then(|i| i.parse().ok()) {
					id = Some(i);
				} else if let Some(look) = look_of(n) {
					(f.font, f.size, f.color, f.fill) = (look.font, look.size, look.color, look.fill);
				}
			}
		}
	}
	(f, id)
}

/// `format` with one attribute toggled; subscript and superscript exclude each other.
fn toggled(mut f: TextFormat, which: &str) -> TextFormat {
	match which {
		"bold" => f.bold = !f.bold,
		"italic" => f.italic = !f.italic,
		"underline" => f.underline = !f.underline,
		"strike" => f.strike = !f.strike,
		"subscript" => {
			f.subscript = !f.subscript;
			f.superscript &= !f.subscript;
		}
		"superscript" => {
			f.superscript = !f.superscript;
			f.subscript &= !f.superscript;
		}
		_ => {}
	}
	f
}

/// Draws a math box on a grey background while it is deactivated.
fn mark_active(entry: &MathEdit, active: bool) {
	if let Some(frame) = entry.parent() {
		if active {
			frame.remove_css_class("deactivated");
		} else {
			frame.add_css_class("deactivated");
		}
	}
}

/// The room for a math box's frame, in pixels.
const BOX_FRAME: i32 = 12;

/// A math box's result area showing `symbol` and `w`, or nothing. With a result the box gets TI's colours: the input
/// blue and the result green.
fn show_result(r: &gtk::Box, symbol: &str, w: Option<gtk::Widget>) {
	while let Some(c) = r.first_child() {
		r.remove(&c);
	}
	if let Some(b) = r.parent() {
		if w.as_ref().is_some_and(|w| w.widget_name() != ERROR) {
			b.add_css_class("evaluated");
		} else {
			b.remove_css_class("evaluated");
		}
	}
	if let Some(w) = w {
		let symbol = gtk::Label::new(Some(symbol));
		// Beside the first line of a result that wraps.
		symbol.set_valign(gtk::Align::Baseline);
		w.set_valign(gtk::Align::Baseline);
		r.append(&symbol);
		r.append(&w);
	}
	if let Some(b) = r.parent().and_downcast::<gtk::Box>() {
		fit(&b);
	}
}

/// Keeps the math box `b` inside the page (Wrap expressions): a long expression goes on in the next line, and the
/// result stands under the input when the two do not fit beside each other.
fn fit(b: &gtk::Box) {
	let view = b.ancestor(gtk::TextView::static_type()).and_downcast::<gtk::TextView>();
	let parts = b
		.first_child()
		.and_downcast::<MathEdit>()
		.and_then(|e| Some((e.clone(), e.next_sibling().and_downcast::<gtk::Box>()?)));
	let (Some(view), Some((entry, result))) = (view, parts) else {
		return;
	};
	let page = view.hadjustment().map_or(0.0, |a| a.page_size()) as i32;
	if page <= 0 {
		return;
	}
	let width = |w: &gtk::Widget| {
		if w.is_visible() {
			w.measure(gtk::Orientation::Horizontal, -1).1
		} else {
			0
		}
	};
	let wraps = !b.has_css_class("one-line");
	let room = (page - view.left_margin() - view.right_margin() - BOX_FRAME).max(BOX_FRAME);
	entry.set_wrap(wraps.then_some(room));
	if let Some(shown) = result.last_child().and_downcast::<MathView>() {
		let symbol = result.first_child().map_or(0, |s| width(&s)) + result.spacing();
		shown.set_wrap(wraps.then_some(room - symbol));
	}
	let below = wraps && width(entry.upcast_ref()) + b.spacing() + width(result.upcast_ref()) > room;
	b.set_orientation(if below {
		gtk::Orientation::Vertical
	} else {
		gtk::Orientation::Horizontal
	});
	result.set_halign(if below { gtk::Align::Start } else { gtk::Align::Fill });
}

/// A math box's warning mark, which stands after the result area `r`: shown while the result came with a warning.
fn show_mark(r: &gtk::Box, m: &MathBox) {
	if let Some(mark) = r.next_sibling() {
		mark.set_visible(r.is_visible() && m.setting("warn") != Some("false") && !m.warnings().is_empty());
	}
}

/// The widget name of an error in a result area.
const ERROR: &str = "box-error";

fn error_label(text: &str) -> gtk::Widget {
	gtk::Label::builder().label(text).name(ERROR).build().upcast()
}

/// The `Answer` heading of a Q&A page with TI's chevron at its right, which hides or shows the answer; a hidden
/// answer's heading is grey.
fn answer_heading(label: gtk::Label, hidden: bool) -> gtk::Box {
	label.set_hexpand(true);
	// The row draws the heading's band, under the chevron too.
	label.remove_css_class("format-bar");
	if hidden {
		label.add_css_class("dim-label");
	}
	let chevron = gtk::Button::builder()
		.label(if hidden { "\u{25BE}" } else { "\u{25B4}" })
		.has_frame(false)
		.focus_on_click(false)
		.action_name("win.notes-hide-answer")
		.tooltip_text(if hidden { "Show Answer" } else { "Hide Answer" })
		.build();
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
	row.add_css_class("format-bar");
	row.append(&label);
	row.append(&chevron);
	row
}

/// Handheld pixels in the page's units: the page is laid out at 150 % of the handheld's (`zoom::BASE`).
fn to_page(px: u32) -> i32 {
	i32::try_from(px.saturating_mul(3) / 2).unwrap_or(i32::MAX)
}

/// The page size of an image shown at `w` × `h` handheld pixels: at most four text areas (305 × 212) each way, its
/// shape kept. A foreign document can ask for 2^32; what is stored stays as it is.
pub(super) fn image_size(w: u32, h: u32) -> (i32, i32) {
	let k = (1220.0 / f64::from(w.max(1))).min(848.0 / f64::from(h.max(1))).min(1.0);
	let fit = |v: u32| to_page((f64::from(v) * k).round().max(1.0) as u32);
	(fit(w), fit(h))
}

/// Page units in handheld pixels.
fn from_page(units: i32) -> u32 {
	(u32::try_from(units.max(1)).unwrap_or(1) * 2 + 1) / 3
}

/// Text as a field takes it in, or `None` when it needs no change: the characters XML cannot carry dropped (a form
/// feed pasted from a PDF), CR LF and a lone CR made LF (lines pasted from a Windows file). A page could not be
/// stored with them, and what was typed after them was lost.
fn storable(text: &str) -> Option<String> {
	if text.chars().all(|c| c != '\r' && nspire_doc::xml::is_xml_char(c)) {
		return None;
	}
	let lf = text.replace("\r\n", "\n").replace('\r', "\n");
	Some(lf.chars().filter(|&c| nspire_doc::xml::is_xml_char(c)).collect())
}

/// Cleans text as it comes into a text view (`storable`). Connect it before other handlers.
pub(super) fn keep_xml_chars(buffer: &gtk::TextBuffer) {
	buffer.connect_insert_text(|b, it, text| {
		if let Some(clean) = storable(text) {
			b.stop_signal_emission_by_name("insert-text");
			b.insert(it, &clean);
		}
	});
}

/// The same for a one-line field: a line break becomes a space.
pub(super) fn keep_xml_chars_in(field: &impl IsA<gtk::Editable>) {
	// Typing and pasting insert into the entry's inner text widget, so its signal sees every insert.
	let inner = field.delegate().unwrap_or_else(|| field.clone().upcast());
	inner.connect_insert_text(|e, text, at| {
		let clean = storable(text).as_deref().unwrap_or(text).replace(['\n', '\t'], " ");
		if clean != text {
			e.stop_signal_emission_by_name("insert-text");
			e.insert_text(&clean, at);
		}
	});
}

/// Shows what is typed into a chem field as TI does (subscript digits, spaces around `+`).
pub(super) fn subscript_typing(e: &gtk::Entry) {
	if mathbox::chem_text(&e.text()) == e.text() {
		return;
	}
	// After the key's insertion has moved the caret.
	let e = e.clone();
	glib::idle_add_local_once(move || {
		let at = usize::try_from(e.position()).unwrap_or(0);
		let before: String = e.text().chars().take(at).collect();
		e.set_text(&mathbox::chem_text(&e.text()));
		e.set_position(i32::try_from(mathbox::chem_text(&before).chars().count()).unwrap_or(-1));
	});
}

pub(super) fn texture(image: &Image) -> gdk::Texture {
	let w = i32::try_from(image.width).unwrap_or(i32::MAX);
	let h = i32::try_from(image.height).unwrap_or(i32::MAX);
	gdk::MemoryTexture::new(
		w,
		h,
		gdk::MemoryFormat::R8g8b8a8,
		&glib::Bytes::from(&image.rgba),
		image.width as usize * 4,
	)
	.upcast()
}

/// Fills the drawing area with the colour `v` (`fill`: [`NO_FILL`] draws an empty square crossed out) inside a frame
/// in the theme's colour, a thick one for the current colour.
fn draw_swatch(a: &gtk::DrawingArea, cr: &gtk::cairo::Context, v: u32, fill: bool, current: bool) {
	let (w, h) = (f64::from(a.width()), f64::from(a.height()));
	let fg = a.color();
	cr.rectangle(1.5, 1.5, w - 3.0, h - 3.0);
	if !(fill && v == NO_FILL) {
		let c = rgba(v);
		cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
		let _ = cr.fill_preserve();
	}
	let alpha = if current { 1.0 } else { 0.45 };
	cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), alpha);
	cr.set_line_width(if current { 2.0 } else { 1.0 });
	let _ = cr.stroke();
	if fill && v == NO_FILL {
		cr.move_to(1.5, h - 1.5);
		cr.line_to(w - 1.5, 1.5);
		let _ = cr.stroke();
	}
}

/// A colour button's face: a square of the colour in `current` (`fill`: a fill colour), a bar for a text colour.
fn color_face(current: &Rc<Cell<u32>>, fill: bool) -> gtk::DrawingArea {
	let (w, h) = if fill { (16, 16) } else { (16, 5) };
	let a = gtk::DrawingArea::builder()
		.content_width(w)
		.content_height(h)
		.valign(gtk::Align::Center)
		.build();
	let current = current.clone();
	a.set_draw_func(move |a, cr, _, _| draw_swatch(a, cr, current.get(), fill, false));
	a
}

/// A colour button of the format bar: `face` opens TI's palette, the 5 × 3 swatches (`fill`: with `None` above),
/// each running `win.<action>` with its colour's name; the colour in `current` is framed.
fn palette_button(
	tip: &str,
	action: &str,
	fill: bool,
	face: &impl IsA<gtk::Widget>,
	current: &Rc<Cell<u32>>,
) -> gtk::MenuButton {
	let pop = gtk::Popover::new();
	let action = format!("win.{action}");
	let close = |b: &gtk::Button| {
		let p = pop.downgrade();
		b.connect_clicked(move |_| {
			if let Some(p) = p.upgrade() {
				p.popdown();
			}
		});
	};
	let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
	if fill {
		let none = gtk::Button::builder()
			.label("None")
			.action_name(action.as_str())
			.build();
		none.set_action_target_value(Some(&"None".to_variant()));
		close(&none);
		b.append(&none);
	}
	let grid = gtk::Grid::builder().row_spacing(2).column_spacing(2).build();
	for (i, (name, fc, tc)) in PALETTE.iter().enumerate() {
		let value = if fill { *fc } else { *tc };
		let area = gtk::DrawingArea::builder()
			.content_width(18)
			.content_height(18)
			.halign(gtk::Align::Center)
			.valign(gtk::Align::Center)
			.build();
		let cur = current.clone();
		area.set_draw_func(move |a, cr, _, _| draw_swatch(a, cr, value, false, cur.get() == value));
		let s = gtk::Button::builder()
			.child(&area)
			.css_classes(["flat"])
			.tooltip_text(*name)
			.action_name(action.as_str())
			.build();
		s.set_action_target_value(Some(&name.to_variant()));
		s.update_property(&[gtk::accessible::Property::Label(name)]);
		close(&s);
		let i = i32::try_from(i).unwrap_or(0);
		grid.attach(&s, i % 5, i / 5, 1, 1);
	}
	b.append(&grid);
	pop.set_child(Some(&b));
	gtk::MenuButton::builder()
		.child(face)
		.popover(&pop)
		.tooltip_text(tip)
		.has_frame(false)
		.focus_on_click(false)
		.build()
}

/// The next size of TI's list above (`up`) or below `size`; the ends stay.
fn step_size(size: u16, up: bool) -> u16 {
	if up {
		SIZES.iter().copied().find(|s| *s > size)
	} else {
		SIZES.iter().rev().copied().find(|s| *s < size)
	}
	.unwrap_or(size)
}

/// With one of these a key is another command.
const MODIFIERS: gdk::ModifierType = gdk::ModifierType::SHIFT_MASK
	.union(gdk::ModifierType::CONTROL_MASK)
	.union(gdk::ModifierType::ALT_MASK);

/// The way an arrow key goes.
#[derive(Clone, Copy)]
enum Arrow {
	Left,
	Right,
	Up,
	Down,
}

/// The arrow of `key` pressed on its own.
fn arrow(key: gdk::Key, state: gdk::ModifierType) -> Option<Arrow> {
	use gdk::Key;
	if state.intersects(MODIFIERS) {
		return None;
	}
	match key {
		Key::Left | Key::KP_Left => Some(Arrow::Left),
		Key::Right | Key::KP_Right => Some(Arrow::Right),
		Key::Up | Key::KP_Up => Some(Arrow::Up),
		Key::Down | Key::KP_Down => Some(Arrow::Down),
		_ => None,
	}
}

/// On a Proof page Tab moves the caret from `from` to the end of the other column `to`, as TI's does.
fn tab_between(from: &gtk::TextView, to: &gtk::TextView) {
	let keys = gtk::EventControllerKey::new();
	// Capture, before the text view inserts a tab; a math box inside the column keeps its own Tab.
	keys.set_propagation_phase(gtk::PropagationPhase::Capture);
	let (weak_from, to) = (from.downgrade(), to.downgrade());
	let composing = super::im::composing(from);
	keys.connect_key_pressed(move |_, key, _, mods| {
		let own = weak_from.upgrade().is_some_and(|f| f.has_focus()) && !composing.get();
		match to.upgrade() {
			Some(to) if own && key == gdk::Key::Tab && mods.is_empty() => {
				let b = to.buffer();
				b.place_cursor(&b.end_iter());
				to.grab_focus();
				glib::Propagation::Stop
			}
			_ => glib::Propagation::Proceed,
		}
	});
	from.add_controller(keys);
}

/// Restyles the current Notes page with `change`.
fn restyle_current(w: &WeakWindow, change: impl Fn(TextFormat) -> TextFormat) {
	if let Some(v) = current_view(w) {
		v.restyle(change);
	}
}

fn current_view(w: &WeakWindow) -> Option<NotesView> {
	w.upgrade().and_then(|w| w.current_tab()).and_then(|t| t.notes_view())
}

/// The Notes actions the window registers through this module: `notes-text-color` and `notes-fill-color` (a
/// palette name; their state is the colour at the caret, which checks it in Edit ▸ Color), `notes-font` (a font
/// name), `notes-size` (a size of TI's list), `notes-grow` and `notes-shrink` (A+ and A−).
pub fn actions(w: &WeakWindow) -> Vec<(&'static str, gio::SimpleAction)> {
	let mut out = Vec::new();
	for (name, fill, start) in [("notes-text-color", false, "Black"), ("notes-fill-color", true, "None")] {
		let a = gio::SimpleAction::new_stateful(name, Some(glib::VariantTy::STRING), &start.to_variant());
		let w = w.clone();
		a.connect_activate(move |_, p| {
			let name = p.and_then(glib::Variant::get::<String>);
			let tab = w.upgrade().filter(|_| fill).and_then(|w| w.current_tab());
			let figure = tab.as_ref().and_then(|t| t.picked_figure());
			let plot = tab.and_then(|t| t.datastats_view());
			if let (Some(v), Some(name)) = (figure, &name) {
				v.set_colour(name, true);
			} else if let (Some(v), Some(name)) = (plot, &name) {
				v.set_colour(name, true);
			} else if let Some(value) = name.and_then(|c| color_value(&c, fill)) {
				restyle_current(&w, move |f| {
					if fill {
						TextFormat { fill: value, ..f }
					} else {
						TextFormat { color: value, ..f }
					}
				});
			}
		});
		out.push((name, a));
	}
	let a = gio::SimpleAction::new("notes-font", Some(glib::VariantTy::STRING));
	let weak = w.clone();
	a.connect_activate(move |_, p| {
		if let Some(font) = p.and_then(glib::Variant::get::<String>).and_then(|n| Font::of(&n)) {
			restyle_current(&weak, move |f| TextFormat { font, ..f });
		}
	});
	out.push(("notes-font", a));
	let a = gio::SimpleAction::new("notes-size", Some(glib::VariantTy::STRING));
	let weak = w.clone();
	a.connect_activate(move |_, p| {
		let size = p.and_then(glib::Variant::get::<String>).and_then(|s| s.parse().ok());
		if let Some(size) = size.filter(|s| SIZES.contains(s)) {
			restyle_current(&weak, move |f| TextFormat { size, ..f });
		}
	});
	out.push(("notes-size", a));
	let a = gio::SimpleAction::new("notes-comment", Some(glib::VariantTy::STRING));
	let weak = w.clone();
	a.connect_activate(move |_, p| {
		let role = p.and_then(glib::Variant::get::<String>);
		if let (Some(v), Some(role)) = (current_view(&weak), role.filter(|r| r == "Teacher" || r == "Reviewer")) {
			v.insert_comment(&role);
		}
	});
	out.push(("notes-comment", a));
	let a = gio::SimpleAction::new("notes-shape", Some(glib::VariantTy::STRING));
	let weak = w.clone();
	a.connect_activate(move |_, p| {
		let name = p.and_then(glib::Variant::get::<String>);
		let kind = name.and_then(|n| SHAPES.iter().position(|(_, m)| *m == n));
		if let (Some(v), Some(kind)) = (current_view(&weak), kind) {
			v.insert_shape(kind);
		}
	});
	out.push(("notes-shape", a));
	let a = gio::SimpleAction::new("notes-format-text", None);
	let weak = w.clone();
	a.connect_activate(move |_, _| {
		if let Some(w) = weak.upgrade() {
			format_text(&w);
		}
	});
	out.push(("notes-format-text", a));
	for (name, template) in TEMPLATES {
		let a = gio::SimpleAction::new(name, None);
		let w = w.clone();
		a.connect_activate(move |_, _| {
			if let Some(v) = current_view(&w) {
				v.set_template(template);
			}
		});
		out.push((name, a));
	}
	let a = gio::SimpleAction::new("notes-hide-answer", None);
	let weak = w.clone();
	a.connect_activate(move |_, _| {
		if let Some(v) = current_view(&weak) {
			v.hide_answer(!v.answer_hidden());
		}
	});
	out.push(("notes-hide-answer", a));
	for (name, up) in [("notes-grow", true), ("notes-shrink", false)] {
		let a = gio::SimpleAction::new(name, None);
		let w = w.clone();
		a.connect_activate(move |_, _| {
			// TI changes nothing on a selection of several sizes (ui-reference 12.13.1).
			let Some(v) = current_view(&w).map(|v| v.target()) else {
				return;
			};
			if let Some(size) = v.uniform(|f| f.size) {
				v.restyle(move |f| TextFormat {
					size: step_size(size, up),
					..f
				});
			}
		});
		out.push((name, a));
	}
	out
}

/// The Templates menu's actions.
const TEMPLATES: [(&str, Template); 3] = [
	("notes-template-qa", Template::Qa),
	("notes-template-proof", Template::Proof),
	("notes-template-default", Template::Default),
];

/// Whether each action of [`actions`] is enabled, `notes` being an editable Notes page of `template`; TI disables
/// the page's own template.
pub fn enabled(notes: bool, template: Option<Template>) -> impl Iterator<Item = (&'static str, bool)> {
	[
		"notes-text-color",
		"notes-fill-color",
		"notes-font",
		"notes-size",
		"notes-grow",
		"notes-shrink",
		"notes-comment",
		"notes-shape",
		"notes-format-text",
	]
	.map(|n| (n, notes))
	.into_iter()
	.chain(TEMPLATES.map(|(n, t)| (n, notes && template != Some(t))))
	.chain([("notes-hide-answer", notes && template == Some(Template::Qa))])
}

impl NotesView {
	/// The view of `notes` on `pane`; a Q&A page gets its answer below the question.
	pub fn new(tab: &DocTab, pane: PaneId, notes: &Notes) -> NotesView {
		let hidden = notes.answer_hidden;
		let answer = notes
			.answer
			.as_deref()
			.filter(|_| !hidden)
			.map(|a| NotesView::build(tab, pane, a, true, None));
		NotesView::build(tab, pane, notes, false, answer)
	}

	fn build(tab: &DocTab, pane: PaneId, notes: &Notes, answer_part: bool, answer: Option<NotesView>) -> NotesView {
		let buffer = gtk::TextBuffer::new(Some(&tag_table()));
		buffer.set_enable_undo(false);
		let view: gtk::TextView = glib::Object::new::<PageText>().upcast();
		view.set_buffer(Some(&buffer));
		view.set_wrap_mode(gtk::WrapMode::WordChar);
		view.set_top_margin(8);
		view.set_left_margin(8);
		view.set_right_margin(8);
		view.set_editable(!notes.legacy);
		view.add_css_class("notes-text");
		view.update_property(&[gtk::accessible::Property::Label("Notes")]);
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		let mut controls = None;
		let format_bar = (!answer_part).then(|| {
			let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
			// TI's order: fill, line and text colour, font, size, A+, A−, then bold … strikethrough.
			let (fill, color) = (Rc::new(Cell::new(NO_FILL)), Rc::new(Cell::new(BLACK)));
			let fill_face = color_face(&fill, true);
			bar.append(&palette_button(
				"Fill Color",
				"notes-fill-color",
				true,
				&fill_face,
				&fill,
			));
			let line = gtk::DrawingArea::builder().content_width(16).content_height(16).build();
			line.set_draw_func(|a, cr, w, h| {
				let fg = a.color();
				cr.set_source_rgba(fg.red().into(), fg.green().into(), fg.blue().into(), fg.alpha().into());
				cr.move_to(3.0, f64::from(h) - 3.0);
				cr.line_to(f64::from(w) - 3.0, 3.0);
				let _ = cr.stroke();
			});
			// Line colour is for shapes; TI disables it on text.
			let line = gtk::MenuButton::builder()
				.child(&line)
				.tooltip_text("Line Color")
				.has_frame(false)
				.sensitive(false)
				.build();
			bar.append(&line);
			let text_face = color_face(&color, false);
			let face = gtk::Box::new(gtk::Orientation::Vertical, 0);
			face.append(&gtk::Label::new(Some("A")));
			face.append(&text_face);
			bar.append(&palette_button("Text Color", "notes-text-color", false, &face, &color));
			let font = gtk::DropDown::from_strings(&[Font::Sans.name(), Font::Math.name()]);
			let font_shown = Rc::new(Cell::new(0));
			font.set_tooltip_text(Some("Font"));
			font.set_focus_on_click(false);
			let shown = font_shown.clone();
			// GTK can notify a row that sync set after sync returns, so a guard flag would miss it.
			font.connect_selected_notify(move |list| {
				let item = list.selected_item().and_downcast::<gtk::StringObject>();
				if let (true, Some(item)) = (list.selected() != shown.get(), item) {
					shown.set(list.selected());
					let _ = list.activate_action("win.notes-font", Some(&item.string().to_variant()));
				}
			});
			bar.append(&font);
			let (size_button, size) = size_box();
			bar.append(&size_button);
			controls = Some(Rc::new(Bar {
				text_face,
				color,
				fill_face,
				fill,
				font,
				font_shown,
				size,
			}));
			let styles = gtk::Box::new(gtk::Orientation::Horizontal, 2);
			for button in [
				("A+", "Increase Font Size", "win.notes-grow"),
				("A\u{2212}", "Decrease Font Size", "win.notes-shrink"),
			]
			.iter()
			.chain(&STYLE_BUTTONS)
			{
				styles.append(&style_button(*button));
			}
			// Beside the toolbox in a narrow window the bar takes two lines rather than widening the window.
			let lines = gtk::FlowBox::builder()
				.selection_mode(gtk::SelectionMode::None)
				.max_children_per_line(2)
				.halign(gtk::Align::Start)
				.css_classes(["format-bar"])
				.build();
			for group in [&bar, &styles] {
				lines.append(&gtk::FlowBoxChild::builder().child(group).focusable(false).build());
			}
			lines
		});
		let text = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
		let heading = |title: &str| {
			let label = gtk::Label::new(Some(title));
			label.set_xalign(0.0);
			label.add_css_class("format-bar");
			label.add_css_class("heading");
			label
		};
		match (&answer, notes.template) {
			// TI's Proof: Statements beside Reasons (ui-reference 12.13.1).
			(Some(a), Template::Proof) => {
				let columns = gtk::Box::new(gtk::Orientation::Horizontal, 0);
				columns.set_homogeneous(true);
				for (title, part) in [
					("Statements", text.upcast_ref::<gtk::Widget>()),
					("Reasons", a.root.upcast_ref()),
				] {
					let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
					column.append(&heading(title));
					column.append(part);
					// Framed, as TI draws the Proof as a table.
					columns.append(&gtk::Frame::builder().child(&column).build());
				}
				root.append(&columns);
			}
			(Some(a), _) => {
				root.append(&heading("Question"));
				root.append(&text);
				root.append(&answer_heading(heading("Answer"), false));
				root.append(&a.root);
			}
			// TI greys the heading of a hidden answer and leaves its area out.
			(None, Template::Qa) => {
				root.append(&heading("Question"));
				root.append(&text);
				root.append(&answer_heading(heading("Answer"), true));
			}
			(None, _) => root.append(&text),
		}
		let v = NotesView(Rc::new(Inner {
			root,
			format_bar,
			view,
			buffer,
			tab: tab.downgrade(),
			pane,
			answer_part,
			answer,
			answer_focus: Cell::new(false),
			answer_hidden: notes.answer_hidden,
			anchors: RefCell::new(Vec::new()),
			textures: RefCell::new(HashMap::new()),
			images: RefCell::new(HashMap::new()),
			whole: Cell::new(false),
			building: Cell::new(false),
			default_format: Cell::new(notes.format_of(None)),
			typing: Cell::new((notes.format_of(None), None)),
			inserted: Cell::new(None),
			loading: Cell::new(false),
			follows: Cell::default(),
			entered: RefCell::default(),
			pressed: Cell::default(),
			timer: RefCell::new(None),
			detached: Cell::new(false),
			asked: Arc::default(),
			drawn: RefCell::default(),
			refreshed: Cell::default(),
			outdated: RefCell::default(),
			known: RefCell::default(),
			running: Cell::new(0),
			pending: RefCell::new(Vec::new()),
			in_box: Cell::new(false),
			in_shape: RefCell::new(None),
			fitted: Cell::new(0.0),
			dark: Cell::new(false),
			bar: RefCell::new(controls),
			template: notes.template,
		}));
		if let Some(a) = &v.answer {
			a.bar.replace(v.bar.borrow().clone());
			if notes.template == Template::Proof {
				tab_between(&v.view, &a.view);
				tab_between(&a.view, &v.view);
			}
		}
		v.load(notes);
		v.connect_signals();
		v.show_results(0);
		v
	}

	/// The format the bar shows: that of the selection's first character, as TI's bar does, else of what is typed
	/// next.
	fn shown_format(&self) -> TextFormat {
		if let Some(t) = self.current_shape() {
			return t.formats()[0];
		}
		match self.buffer.selection_bounds() {
			Some((start, _)) => attrs(&start).0,
			None => self.typing.get().0,
		}
	}

	/// Shows the format at the caret on the format bar and in the checked colours of Edit ▸ Color.
	fn sync(&self) {
		let f = self.shown_format();
		if let Some(bar) = self.bar.borrow().as_ref() {
			bar.color.set(f.color);
			bar.fill.set(f.fill);
			bar.text_face.queue_draw();
			bar.fill_face.queue_draw();
			let font = u32::from(f.font == Font::Math);
			bar.font_shown.set(font);
			bar.font.set_selected(font);
			// TI empties the size box for a selection of several sizes.
			bar.size
				.set_label(&self.uniform(|f| f.size).map(|s| s.to_string()).unwrap_or_default());
		}
		let Some(w) = self.tab.upgrade().and_then(|t| t.window()) else {
			return;
		};
		for (name, value) in [
			("notes-text-color", color_name(f.color, false).to_variant()),
			("notes-fill-color", color_name(f.fill, true).to_variant()),
		] {
			if let Some(a) = w.win.lookup_action(name).and_downcast::<gio::SimpleAction>() {
				a.set_state(&value);
			}
		}
	}

	/// Each box shows its stored result. An active box evaluated before is evaluated again (shown, not stored) when
	/// it has no stored result, reads a variable of the problem or a variable changed: TI evaluates such a box when
	/// it opens the document (the handheld's round trip notes-variables). A box never evaluated shows no result.
	fn show_results(&self, from: usize) {
		let Some(tab) = self.tab.upgrade() else { return };
		let stale = tab.vars_changed.get();
		let names = self.know_names(&tab);
		for (entry, result, active) in self.boxes(from) {
			let stored = self.show_stored(&entry, &result);
			let Some(m) = self.box_of(&entry).filter(|m| active && m.evaluated()) else {
				continue;
			};
			if !stored || stale || m.expr().is_some_and(|e| !symbols(e).is_disjoint(&names)) {
				self.evaluate_box(&entry, &result, None);
			}
		}
	}

	/// Shows the names that the problem gives a value in bold in every math box.
	fn know_names(&self, tab: &DocTab) -> Rc<BTreeSet<String>> {
		let doc = tab.doc.borrow();
		let variables = doc
			.problem(self.pane.problem)
			.map(|p| p.variables())
			.unwrap_or_default();
		let names: Rc<BTreeSet<_>> = Rc::new(variables.iter().map(|v| nspire_math::name_key(&v.name)).collect());
		if self.known.replace(names.clone()) != names {
			for (entry, ..) in self.boxes(0) {
				entry.set_known(&names);
			}
		}
		names
	}

	/// The math boxes built since the page had `from` anchors, with their result areas and whether they are active.
	fn boxes(&self, from: usize) -> Vec<(MathEdit, gtk::Box, bool)> {
		self.anchors
			.borrow()
			.iter()
			.skip(from)
			.filter_map(|(_, a)| match a {
				Anchor::Math {
					entry, result, active, ..
				} => Some((entry.clone(), result.clone(), *active)),
				Anchor::Chem { .. }
				| Anchor::Shape { .. }
				| Anchor::Slider { .. }
				| Anchor::Keep(_)
				| Anchor::Rest(_) => None,
			})
			.collect()
	}

	/// Shows the result stored in the box of `entry`; `false` when it has none.
	fn show_stored(&self, entry: &MathEdit, result: &gtk::Box) -> bool {
		let Some(m) = self.box_of(entry) else { return false };
		let w: gtk::Widget = match m.result() {
			Some(Ok(n)) => MathView::new(Some(&n)).upcast(),
			Some(Err(text)) => error_label(&text),
			None => return false,
		};
		show_result(result, mathbox::symbol(m.setting("symbol")), Some(w));
		show_mark(result, &m);
		true
	}

	/// The colours of the text are those for the page as it is: light, dark or paper.
	fn is_coloured(&self) -> bool {
		self.dark.get() == is_dark(&self.view.color())
	}

	/// All that shows of the page has its colours.
	pub(super) fn settled(&self) -> bool {
		let shown = |a: &NotesView| a.view.is_mapped();
		self.is_coloured() && self.answer.as_ref().is_none_or(|a| !shown(a) || a.is_coloured())
	}

	/// Gives the text and the shapes the colours for the page as it is. Stored colours stay.
	fn recolour(&self) {
		if self.is_coloured() {
			return;
		}
		let dark = !self.dark.get();
		self.dark.set(dark);
		self.buffer.tag_table().foreach(|t| {
			if let Some(f) = t.name().and_then(|n| look_of(&n)) {
				t.set_foreground_rgba(text_colour(&f, dark).as_ref());
			}
		});
		for (_, a) in self.anchors.borrow().iter() {
			if let Anchor::Shape { text, .. } = a {
				text.set_dark(dark);
			}
		}
	}

	/// The theme's colour is known on the page, and a new theme once the page is drawn with it.
	fn connect_colours(&self) {
		let weak = Rc::downgrade(&self.0);
		self.view.connect_map(move |_| {
			if let Some(v) = weak.upgrade().map(NotesView) {
				v.recolour();
			}
		});
		let weak = Rc::downgrade(&self.0);
		PageText::connect_drawn(&self.view, move || {
			if weak.upgrade().is_some_and(|v| !NotesView(v).is_coloured()) {
				// The text's layout cannot change while it is drawn.
				let weak = weak.clone();
				glib::idle_add_local_once(move || {
					if let Some(v) = weak.upgrade().map(NotesView) {
						v.recolour();
					}
				});
			}
		});
	}

	/// Notes a press before the box below it gets the keyboard. The pointer itself still has the state from before it.
	fn connect_press(&self) {
		let press = gtk::EventControllerLegacy::new();
		press.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		press.connect_event(move |_, e| {
			use gdk::EventType::{
				ButtonPress, ButtonRelease, KeyPress, KeyRelease, MotionNotify, TouchBegin, TouchCancel, TouchEnd,
			};
			use gdk::ModifierType as M;
			if let Some(v) = weak.upgrade() {
				let down = match e.event_type() {
					ButtonPress | TouchBegin => true,
					ButtonRelease | TouchEnd | TouchCancel => false,
					// A drag or a menu keeps the release for itself: what comes next tells.
					MotionNotify | KeyPress | KeyRelease => {
						v.pressed.get()
							&& (e.modifier_state()).intersects(M::BUTTON1_MASK | M::BUTTON2_MASK | M::BUTTON3_MASK)
					}
					_ => return glib::Propagation::Proceed,
				};
				v.pressed.set(down);
			}
			glib::Propagation::Proceed
		});
		self.view.add_controller(press);
		// A menu elsewhere takes the keyboard too.
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(&self.0);
		focus.connect_leave(move |_| {
			if let Some(v) = weak.upgrade() {
				v.pressed.set(false);
			}
		});
		self.view.add_controller(focus);
	}

	fn connect_signals(&self) {
		self.connect_colours();
		self.connect_press();
		self.connect_break();
		self.connect_arrows();
		self.connect_fit();
		keep_xml_chars(&self.buffer);
		let weak = Rc::downgrade(&self.0);
		self.buffer.connect_insert_text(move |_, it, text| {
			if let Some(v) = weak.upgrade() {
				let n = i32::try_from(text.chars().count()).unwrap_or(i32::MAX);
				v.inserted.set(Some((it.offset(), n)));
			}
		});
		let weak = Rc::downgrade(&self.0);
		self.buffer.connect_changed(move |_| {
			let Some(v) = weak.upgrade().map(NotesView) else { return };
			if v.loading.get() {
				return;
			}
			if let Some((at, n)) = v.inserted.take() {
				v.tag_typed(at, n);
				// Inserting moves the caret without `mark-set`: a new line starts in the format TI gives it.
				if n > 0 && v.buffer.iter_at_offset(at + n - 1).char() == '\n' {
					v.typing.set(v.attrs_before(&v.buffer.iter_at_offset(at + n)));
					v.sync();
				}
			}
			v.schedule_flush();
		});
		let weak = Rc::downgrade(&self.0);
		self.buffer.connect_mark_set(move |buf, it, mark| {
			let Some(v) = weak.upgrade().map(NotesView) else { return };
			if v.loading.get() {
				return;
			}
			if *mark == buf.get_insert() {
				v.typing.set(v.attrs_before(it));
				v.sync();
			}
			v.build_soon();
		});
		if let Some(a) = self.view.vadjustment() {
			let weak = Rc::downgrade(&self.0);
			a.connect_value_changed(move |_| {
				if let Some(v) = weak.upgrade().map(NotesView) {
					v.follows.set(v.box_off().is_some_and(|by| by.abs() < 1.0));
					v.build_soon();
				}
			});
			let weak = Rc::downgrade(&self.0);
			a.connect_changed(move |_| {
				if let Some(v) = weak.upgrade().map(NotesView) {
					v.build_soon();
					// A result above it moves the box that is typed in.
					v.show_box(true);
				}
			});
		}
		// GTK's own copy of a text leaves out what is anchored in it.
		let weak = Rc::downgrade(&self.0);
		self.view.connect_copy_clipboard(move |t| {
			t.stop_signal_emission_by_name("copy-clipboard");
			if let Some(v) = weak.upgrade() {
				NotesView(v).copy();
			}
		});
		let weak = Rc::downgrade(&self.0);
		self.view.connect_cut_clipboard(move |t| {
			t.stop_signal_emission_by_name("cut-clipboard");
			if let Some(v) = weak.upgrade().map(NotesView) {
				v.copy();
				v.buffer.delete_selection(true, v.view.is_editable());
			}
		});
		let weak = Rc::downgrade(&self.0);
		self.view.connect_paste_clipboard(move |t| {
			let Some(v) = weak.upgrade().map(NotesView) else { return };
			if v.paste_copied() || v.paste_picture() {
				t.stop_signal_emission_by_name("paste-clipboard");
			}
		});
		// GTK moves only the text of a dragged selection: one with boxes or images would lose them.
		let drag = gtk::GestureDrag::new();
		drag.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		drag.connect_drag_update(move |g, dx, dy| {
			let (Some(v), Some((x, y))) = (weak.upgrade().map(NotesView), g.start_point()) else {
				return;
			};
			if v.view
				.drag_check_threshold(x as i32, y as i32, (x + dx) as i32, (y + dy) as i32)
				&& v.holds_anchors_at(x, y)
			{
				g.set_state(gtk::EventSequenceState::Claimed);
			}
		});
		self.view.add_controller(drag);
		// `has-focus`, not a focus controller's `enter`: the boxes are children of the text view.
		let weak = Rc::downgrade(&self.0);
		self.view.connect_has_focus_notify(move |t| {
			// GTK draws the caret of the text also while a box in it has the keyboard, which shows its own.
			if t.has_focus() {
				t.remove_css_class("in-box");
			} else {
				t.add_css_class("in-box");
			}
			if let Some(v) = weak.upgrade()
				&& t.has_focus()
			{
				let v = NotesView(v);
				v.set_in_box(false);
				v.in_shape.take();
				v.sync();
			}
		});
		if let Some(a) = &self.answer {
			for (w, on) in [(&a.view, true), (&self.view, false)] {
				let f = gtk::EventControllerFocus::new();
				let weak = Rc::downgrade(&self.0);
				f.connect_enter(move |_| {
					if let Some(v) = weak.upgrade() {
						v.answer_focus.set(on);
					}
				});
				w.add_controller(f);
			}
		}
	}

	/// The view format and insert commands go to: the answer's when it had the keyboard last.
	fn target(&self) -> NotesView {
		match &self.answer {
			Some(a) if self.answer_focus.get() => a.clone(),
			_ => self.clone(),
		}
	}

	/// This view and the answer's.
	fn parts(&self) -> Vec<NotesView> {
		std::iter::once(self.clone()).chain(self.answer.clone()).collect()
	}

	/// The answer's view, on a Q&A page (tests read it).
	pub fn answer(&self) -> Option<NotesView> {
		self.answer.clone()
	}

	/// The format typed text gets: that of the character before `it` in its paragraph, else after it.
	fn attrs_before(&self, it: &gtk::TextIter) -> (TextFormat, Option<u32>) {
		let default = self.default_format.get();
		let mut before = *it;
		if before.backward_char() && before.char() != '\n' && before.child_anchor().is_none() {
			return attrs(&before);
		}
		if !it.is_end() && it.char() != '\n' && it.child_anchor().is_none() {
			return attrs(it);
		}
		// TI starts an empty paragraph in the font of the text before it, at the default size (ui-reference 12.13.1).
		if before.char() == '\n' && before.backward_char() && before.char() != '\n' && before.child_anchor().is_none() {
			let font = attrs(&before).0.font;
			return (TextFormat { font, ..default }, None);
		}
		(default, None)
	}

	fn tags_for(&self, format: TextFormat, id: Option<u32>) -> Vec<gtk::TextTag> {
		let table = self.buffer.tag_table();
		let mut names: Vec<String> = Vec::new();
		for (on, n) in [
			(format.bold, "bold"),
			(format.italic, "italic"),
			(format.underline, "underline"),
			(format.strike, "strike"),
			(format.subscript, "subscript"),
			(format.superscript, "superscript"),
		] {
			if on {
				names.push(n.to_owned());
			}
		}
		if let Some(i) = id {
			let n = format!("fmt:{i}");
			if table.lookup(&n).is_none() {
				table.add(&gtk::TextTag::new(Some(&n)));
			}
			names.push(n);
		}
		if let Some(n) = look_name(&format) {
			if table.lookup(&n).is_none() {
				table.add(&look_tag(&n, &format, self.dark.get()));
			}
			names.push(n);
		}
		names.iter().filter_map(|n| table.lookup(n)).collect()
	}

	/// Give text just typed (or pasted) the typing format.
	fn tag_typed(&self, at: i32, n: i32) {
		let start = self.buffer.iter_at_offset(at);
		let end = self.buffer.iter_at_offset(at + n);
		let (format, id) = self.typing.get();
		self.retag(&start, &end, format, id);
	}

	/// Gives the text from `start` to `end` exactly the tags of `format` and `id`.
	fn retag(&self, start: &gtk::TextIter, end: &gtk::TextIter, format: TextFormat, id: Option<u32>) {
		let table = self.buffer.tag_table();
		let mut stale = Vec::new();
		table.foreach(|t| {
			if t.name().as_deref() != Some(SHAPE_RISE) {
				stale.push(t.clone());
			}
		});
		for t in stale {
			self.buffer.remove_tag(&t, start, end);
		}
		for t in self.tags_for(format, id) {
			self.buffer.apply_tag(&t, start, end);
		}
	}

	/// What `pick` gives for every selected character, or for what is typed next with no selection; `None` when
	/// the selected characters differ.
	fn uniform<T: PartialEq>(&self, pick: impl Fn(TextFormat) -> T) -> Option<T> {
		if let Some(t) = self.current_shape() {
			let mut all = t.formats().into_iter().map(pick);
			let first = all.next()?;
			return all.all(|v| v == first).then_some(first);
		}
		let Some((start, end)) = self.buffer.selection_bounds() else {
			return Some(pick(self.typing.get().0));
		};
		let mut it = start;
		let mut seen = None;
		while it.offset() < end.offset() {
			if it.char() != '\n' && it.child_anchor().is_none() {
				let v = pick(attrs(&it).0);
				if seen.as_ref().is_some_and(|s| *s != v) {
					return None;
				}
				seen = Some(v);
			}
			it.forward_char();
		}
		seen.or_else(|| Some(pick(self.typing.get().0)))
	}

	/// Insert ▸ Comment ▸ Teacher or Reviewer: a bold `[Teacher: ` and `] ` around the caret, which types in the
	/// format around them (ui-reference 12.13, tns-format 7.1).
	pub fn insert_comment(&self, role: &str) {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_comment(role);
		}
		if !self.view.is_editable() || self.in_box.get() {
			return;
		}
		let typing = self.typing.get();
		let bold = TextFormat { bold: true, ..typing.0 };
		self.buffer.begin_user_action();
		self.buffer.delete_selection(true, true);
		for (text, format) in [
			(format!("[{role}: "), bold),
			(" ".to_owned(), typing.0),
			("] ".to_owned(), bold),
		] {
			self.typing.set((format, None));
			self.buffer.insert_at_cursor(&text);
		}
		self.buffer.end_user_action();
		let mut at = self.buffer.iter_at_mark(&self.buffer.get_insert());
		at.backward_chars(3);
		self.buffer.place_cursor(&at);
		self.typing.set((typing.0, None));
		self.sync();
		self.view.grab_focus();
	}

	/// The page's template.
	pub fn template(&self) -> Template {
		self.template
	}

	/// Templates ▸ Hide Answer (Q&A): hides or shows the answer of a Q&A page as one undo step; its text stays.
	pub fn hide_answer(&self, hide: bool) {
		let Some(tab) = self.tab.upgrade() else { return };
		if self.template != Template::Qa || hide == self.answer_hidden {
			return;
		}
		self.flush();
		tab.apply(Edit::Notes {
			pane: self.pane,
			edit: NotesEdit::HideAnswer(hide),
		});
	}

	/// Whether the answer of this Q&A page is hidden.
	pub fn answer_hidden(&self) -> bool {
		self.answer_hidden
	}

	/// Turns the page into `template` (Templates menu). Q&A and Proof start empty: TI warns first when the page
	/// has text.
	pub fn set_template(&self, template: Template) {
		let Some(tab) = self.tab.upgrade() else { return };
		if template == self.template {
			return;
		}
		self.flush();
		let text = self.parts().iter().any(|p| {
			!p.buffer
				.text(&p.buffer.start_iter(), &p.buffer.end_iter(), false)
				.is_empty()
		});
		let edit = Edit::Notes {
			pane: self.pane,
			edit: NotesEdit::Template(template),
		};
		if template == Template::Default || !text {
			tab.apply(edit);
			return;
		}
		let Some(w) = tab.window() else { return };
		glib::spawn_future_local(async move {
			let message = "Changing templates will erase the text you have entered";
			if dialogs::ask(&w.win, dialogs::WARNING, message, &["OK", "Cancel"], 0).await == Some(0) {
				tab.apply(edit);
			}
		});
	}

	/// The shape that a format goes to: its text had the keyboard last.
	fn current_shape(&self) -> Option<ShapeText> {
		self.in_shape.borrow().clone().filter(|t| t.entry().root().is_some())
	}

	/// The shapes in the text from `start` to `end`.
	fn shapes_between(&self, start: i32, end: i32) -> Vec<ShapeText> {
		let anchors = self.anchors.borrow();
		let shapes = anchors.iter().filter_map(|(at, a)| match a {
			Anchor::Shape { text, .. } if !at.is_deleted() => (start..end)
				.contains(&self.buffer.iter_at_child_anchor(at).offset())
				.then(|| text.clone()),
			_ => None,
		});
		shapes.collect()
	}

	/// Gives the text of the shape `t` another format and the keyboard back.
	fn restyle_shape(&self, t: &ShapeText, change: &dyn Fn(TextFormat) -> TextFormat) {
		t.change(false, change);
		self.schedule_flush();
		self.sync();
		t.entry().grab_focus_without_selecting();
	}

	/// Applies `change` to the format of the selected text, or to that of what is typed next.
	pub fn restyle(&self, change: impl Fn(TextFormat) -> TextFormat) {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.restyle(change);
		}
		if !self.view.is_editable() {
			return;
		}
		if let Some(t) = self.current_shape() {
			return self.restyle_shape(&t, &change);
		}
		if let Some((start, end)) = self.buffer.selection_bounds() {
			// Run by run of one format, so each keeps its other attributes.
			let (mut at, end) = (start.offset(), end.offset());
			for t in self.shapes_between(at, end) {
				t.change(true, &change);
			}
			while at < end {
				let it = self.buffer.iter_at_offset(at);
				let mut next = at + 1;
				if it.char() != '\n' && it.child_anchor().is_none() {
					let (f, id) = attrs(&it);
					let mut n = self.buffer.iter_at_offset(next);
					while next < end && n.char() != '\n' && n.child_anchor().is_none() && attrs(&n) == (f, id) {
						next += 1;
						n.forward_char();
					}
					let new = change(f);
					if new != f {
						self.retag(&it, &self.buffer.iter_at_offset(next), new, id);
					}
				}
				at = next;
			}
			self.typing
				.set(self.attrs_before(&self.buffer.iter_at_mark(&self.buffer.get_insert())));
			self.schedule_flush();
		} else {
			let (f, id) = self.typing.get();
			self.typing.set((change(f), id));
		}
		self.sync();
		self.view.grab_focus();
	}

	fn load(&self, notes: &Notes) {
		self.loading.set(true);
		let paras = notes.paragraphs.iter().map(|p| model::pieces_of(notes, p)).collect();
		self.append(&self.buffer.start_iter(), paras);
		self.buffer.place_cursor(&self.buffer.start_iter());
		self.loading.set(false);
	}

	/// Builds `paras` at `it`, the first one continuing the paragraph there, up to [`BATCH`] boxes and images; the
	/// rest stands behind one anchor.
	fn append(&self, it: &gtk::TextIter, paras: Vec<Vec<Piece>>) {
		let at = self.buffer.create_mark(None, it, false);
		let here = || self.buffer.iter_at_mark(&at);
		let mut built = 0;
		let mut paras = paras.into_iter();
		let mut first = true;
		while let Some(para) = paras.next() {
			if !std::mem::take(&mut first) {
				self.buffer.insert(&mut here(), "\n");
			}
			let images = para.iter().filter(|p| matches!(p, Piece::Keep(Inline::Image(_))));
			let crowded = images.count() > CROWD;
			let mut pieces = para.into_iter().peekable();
			while let Some(piece) = pieces.next() {
				if !matches!(piece, Piece::Text { .. }) {
					if built == BATCH {
						let rest: Vec<Vec<Piece>> = std::iter::once(std::iter::once(piece).chain(pieces).collect())
							.chain(paras)
							.collect();
						let left = rest.iter().flatten().filter(|p| !matches!(p, Piece::Text { .. }));
						let l = gtk::Label::new(Some(&format!("[{} more]", left.count())));
						l.add_css_class("dim-label");
						let anchor = self.buffer.create_child_anchor(&mut here());
						self.view.add_child_at_anchor(&l, &anchor);
						self.anchors.borrow_mut().push((anchor, Anchor::Rest(rest)));
						self.buffer.delete_mark(&at);
						return;
					}
					built += 1;
				}
				if crowded && let Some((first, mut width)) = self.drawable(&piece) {
					let mut strip = vec![first];
					while let Some((next, w)) = pieces.peek().and_then(|p| self.drawable(p)) {
						if width + w > STRIP {
							break;
						}
						width += w;
						strip.push(next);
						pieces.next();
					}
					self.insert_strip(&mut here(), strip);
					continue;
				}
				self.insert_piece(&mut here(), piece);
			}
		}
		self.buffer.delete_mark(&at);
	}

	/// Where the part of the page starts that is not built yet.
	fn rest(&self) -> Option<gtk::TextIter> {
		let anchors = self.anchors.borrow();
		let (a, _) = anchors.iter().find(|(_, k)| matches!(k, Anchor::Rest(_)))?;
		(!a.is_deleted()).then(|| self.buffer.iter_at_child_anchor(a))
	}

	/// Builds the next boxes, once GTK has laid out the text, when the end of what is built is near the visible
	/// part, or the caret or a selection is past it.
	fn build_soon(&self) {
		if self.building.get() || self.rest().is_none() {
			return;
		}
		self.building.set(true);
		let weak = Rc::downgrade(&self.0);
		glib::idle_add_local_once(move || {
			let Some(v) = weak.upgrade().map(NotesView) else { return };
			v.building.set(false);
			let Some(rest) = v.rest().filter(|_| !v.detached.get()) else {
				return;
			};
			let b = &v.buffer;
			let caret = b.iter_at_mark(&b.get_insert()) > rest;
			let selected = b.iter_at_mark(&b.selection_bound()) > rest;
			let near = v
				.view
				.vadjustment()
				.is_some_and(|a| a.page_size() > 0.0 && a.value() + 1.5 * a.page_size() >= a.upper());
			if near || caret || selected || v.whole.get() {
				v.build_more();
				if caret {
					v.view.scroll_mark_onscreen(&b.get_insert());
				}
				v.build_soon();
			}
		});
	}

	/// How far the page must scroll to show the box in the text that has the keyboard, with its result. The box itself
	/// does not know: GTK gives a widget out of sight no place.
	fn box_off(&self) -> Option<f64> {
		let focus = self.view.root().and_then(|r| r.focus())?;
		if !focus.is_ancestor(&self.view) {
			return None;
		}
		let anchors = self.anchors.try_borrow().ok()?;
		let (anchor, _) = (anchors.iter()).find(|(a, _)| a.widgets().iter().any(|w| focus.is_ancestor(w)))?;
		let at = self.view.iter_location(&self.buffer.iter_at_child_anchor(anchor));
		let (_, top) = (self.view).buffer_to_window_coords(gtk::TextWindowType::Widget, at.x(), at.y());
		let top = f64::from(top);
		let below = top + f64::from(at.height()) - self.view.vadjustment()?.page_size();
		// One higher than the page stays where it covers the page: its caret can be in each row.
		Some(if top < 0.0 {
			top.max(below).min(0.0)
		} else {
			below.clamp(0.0, top)
		})
	}

	/// The box `w` has the keyboard. GTK says so too when a menu closes and when the window is in front again; the page
	/// stays where the reader is then.
	fn enter_box(&self, w: Option<gtk::Widget>) {
		let Some(w) = w else { return };
		let again = self.entered.replace(w.downgrade()).upgrade() == Some(w);
		self.show_box(again);
	}

	/// Brings the box in the text that has the keyboard into sight, once the page is laid out: GTK does it for the
	/// caret of the text only. With `follow`, not for a reader who has scrolled away from it. Nothing moves for a click,
	/// which would select what passes: the first key does it.
	fn show_box(&self, follow: bool) {
		if self.pressed.get() {
			return self.follows.set(false);
		}
		if !follow {
			self.follows.set(true);
		}
		let weak = Rc::downgrade(&self.0);
		super::program::laid_out(&self.view, move |view| {
			let (view, weak) = (view.clone(), weak.clone());
			// Behind the clicks and keys that wait: the button can be up before the app has seen it.
			glib::idle_add_local_once(move || {
				let Some(v) = weak.upgrade().map(NotesView) else { return };
				if let (true, Some(by), Some(a)) = (!follow || v.follows.get(), v.box_off(), view.vadjustment())
					&& by != 0.0
					&& !v.pressed.get()
				{
					a.set_value(a.value() + by);
				}
			});
		});
	}

	/// The next boxes of a page that is not whole yet; its text, the caret and the document stay as they are.
	fn build_more(&self) {
		let Some(mut start) = self.rest() else { return };
		let paras = {
			let mut anchors = self.anchors.borrow_mut();
			let Some(i) = anchors.iter().position(|(_, k)| matches!(k, Anchor::Rest(_))) else {
				return;
			};
			match anchors.remove(i).1 {
				Anchor::Rest(p) => p,
				_ => return,
			}
		};
		let from = self.anchors.borrow().len();
		self.loading.set(true);
		let at = start.offset();
		let marks = [self.buffer.get_insert(), self.buffer.selection_bound()];
		let places = marks.clone().map(|m| self.buffer.iter_at_mark(&m).offset());
		let mut end = start;
		end.forward_char();
		self.buffer.delete(&mut start, &mut end);
		self.append(&start, paras);
		for (mark, place) in marks.iter().zip(places) {
			if place <= at {
				self.buffer.move_mark(mark, &self.buffer.iter_at_offset(place));
			}
		}
		self.loading.set(false);
		self.show_results(from);
	}

	fn insert_piece(&self, it: &mut gtk::TextIter, piece: Piece) {
		match piece {
			Piece::Text { text, format, id } => {
				let tags = self.tags_for(format, id);
				let refs: Vec<&gtk::TextTag> = tags.iter().collect();
				self.buffer.insert_with_tags(it, &text, &refs);
			}
			Piece::Math { text, original, active } => {
				self.insert_math(it, &text, original, active);
			}
			Piece::Shape { kind, runs, original } => {
				self.insert_shape_box(it, kind, &runs, original);
			}
			Piece::Keep(Inline::Other(e)) if chem_text(&e).is_some() => {
				self.insert_chem(it, Some(e));
			}
			Piece::Keep(inline) => {
				if let Inline::Other(e) = &inline
					&& let Some(s) = slider_of(e)
				{
					return self.insert_slider_box(it, e.clone(), s);
				}
				let image = match &inline {
					Inline::Image(i) => self.texture_of(&i.name),
					_ => None,
				};
				self.insert_keep(it, inline, image.as_ref());
			}
		}
	}

	/// The attachment `name` decoded, once for each page.
	fn texture_of(&self, name: &str) -> Option<gdk::Texture> {
		if let Some(t) = self.textures.borrow().get(name) {
			return t.clone();
		}
		let tab = self.tab.upgrade()?;
		let image = tab
			.doc
			.borrow()
			.file(name)
			.and_then(|f| Image::from_bmp(&f.data).ok())
			.as_ref()
			.map(texture);
		self.textures.borrow_mut().insert(name.to_owned(), image.clone());
		image
	}

	/// An image that decodes, and the width it shows at; `None` for every other piece.
	fn drawable(&self, piece: &Piece) -> Option<(ImageRef, i32)> {
		let Piece::Keep(Inline::Image(i)) = piece else {
			return None;
		};
		self.texture_of(&i.name)?;
		Some((i.clone(), self.size_of(i).0))
	}

	/// The width of the text in handheld pixels, as TI counts it: 305 on a whole page, 145 on half of one.
	fn text_width(&self) -> f64 {
		const FRAME: f64 = 2.0;
		let page = match self.fitted.get() {
			w if w > 0.0 => w + FRAME,
			_ => f64::from(super::zoom::BASE.0),
		};
		(page / 1.5 - 15.0).max(1.0)
	}

	/// The page size of an image in this pane.
	fn size_of(&self, image: &ImageRef) -> (i32, i32) {
		let (w, h) = image.size_in(self.text_width());
		image_size(w, h)
	}

	/// Images side by side as one drawing in the text, standing on the line.
	// shortcut: a strip keeps its size when the pane gets another width, draw it again if such pages exist.
	fn insert_strip(&self, it: &mut gtk::TextIter, strip: Vec<ImageRef>) {
		let sizes = strip.iter().map(|i| self.size_of(i));
		let sizes: Vec<(f32, f32)> = sizes.map(|(w, h)| (w as f32, h as f32)).collect();
		let height = sizes.iter().fold(0.0, |most: f32, s| most.max(s.1));
		let s = gtk::Snapshot::new();
		let mut x = 0.0;
		for (i, (w, h)) in strip.iter().zip(sizes) {
			if let Some(t) = self.texture_of(&i.name) {
				s.append_texture(&t, &gtk::graphene::Rect::new(x, height - h, w, h));
			}
			x += w;
		}
		if let Some(p) = s.to_paintable(Some(&gtk::graphene::Size::new(x, height))) {
			self.buffer.insert_paintable(it, &p);
			self.images.borrow_mut().insert(p, strip);
		} else {
			// Every image must stand in the text, or the next store deletes it.
			for i in strip {
				self.insert_keep(it, Inline::Image(i), None);
			}
		}
	}

	/// Content shown but not edited: an image (drawn when its attachment decodes), chemistry boxes, shapes.
	fn insert_keep(
		&self,
		it: &mut gtk::TextIter,
		inline: Inline,
		image: Option<&gdk::Texture>,
	) -> gtk::TextChildAnchor {
		let anchor = self.buffer.create_child_anchor(it);
		let w: gtk::Widget = match (&inline, image) {
			(Inline::Image(i), Some(img)) => {
				let p = gtk::Picture::for_paintable(img);
				let (w, h) = self.size_of(i);
				p.set_can_shrink(true);
				p.set_content_fit(gtk::ContentFit::Fill);
				p.set_size_request(w, h);
				if self.view.is_editable() {
					self.resizable(&p, &anchor);
				}
				p.upcast()
			}
			_ => {
				let text = match &inline {
					Inline::Image(i) => format!("[{}]", i.name),
					_ => "[\u{2026}]".to_owned(),
				};
				let l = gtk::Label::new(Some(&text));
				l.add_css_class("dim-label");
				l.upcast()
			}
		};
		self.view.add_child_at_anchor(&w, &anchor);
		self.anchors.borrow_mut().push((anchor.clone(), Anchor::Keep(inline)));
		anchor
	}

	/// TI's image resize: a drag from the right edge changes the width, from the bottom edge the height, from the
	/// corner both (ui-reference 12.13.1). TI draws no handles; the pointer shows the edge.
	fn resizable(&self, p: &gtk::Picture, anchor: &gtk::TextChildAnchor) {
		/// Width, height and the edges a drag holds.
		type Grip = (i32, i32, bool, bool);
		const EDGE: f64 = 8.0;
		let edges =
			|p: &gtk::Picture, x: f64, y: f64| (x > f64::from(p.width()) - EDGE, y > f64::from(p.height()) - EDGE);
		let motion = gtk::EventControllerMotion::new();
		let pic = p.clone();
		motion.connect_motion(move |_, x, y| {
			let cursor = match edges(&pic, x, y) {
				(true, true) => Some("se-resize"),
				(true, false) => Some("e-resize"),
				(false, true) => Some("s-resize"),
				(false, false) => None,
			};
			pic.set_cursor_from_name(cursor);
		});
		p.add_controller(motion);
		let drag = gtk::GestureDrag::new();
		let start: Rc<Cell<Option<Grip>>> = Rc::default();
		let (pic, s) = (p.clone(), start.clone());
		drag.connect_drag_begin(move |g, x, y| {
			let (right, bottom) = edges(&pic, x, y);
			if right || bottom {
				g.set_state(gtk::EventSequenceState::Claimed);
				s.set(Some((pic.width(), pic.height(), right, bottom)));
			} else {
				g.set_state(gtk::EventSequenceState::Denied);
			}
		});
		// At most the text's width and the page's height, so the page does not grow sideways.
		let text = self.view.downgrade();
		let size = Rc::new(move |(w, h, right, bottom): Grip, dx: f64, dy: f64| {
			let most = text.upgrade().map_or((w, h), |t| {
				(t.width() - t.left_margin() - t.right_margin() - 2, super::zoom::BASE.1)
			});
			let grow = |v: i32, d: f64, on: bool, most: i32| {
				if on {
					((f64::from(v) + d).round() as i32).min(most.max(v)).max(4)
				} else {
					v
				}
			};
			(grow(w, dx, right, most.0), grow(h, dy, bottom, most.1))
		});
		let (pic, s, sz) = (p.clone(), start.clone(), size.clone());
		drag.connect_drag_update(move |_, dx, dy| {
			if let Some(from) = s.get() {
				let (w, h) = sz(from, dx, dy);
				pic.set_size_request(w, h);
			}
		});
		let (weak, a) = (Rc::downgrade(&self.0), anchor.clone());
		drag.connect_drag_end(move |_, dx, dy| {
			let (Some(from), Some(v)) = (start.take(), weak.upgrade().map(NotesView)) else {
				return;
			};
			let (w, h) = size(from, dx, dy);
			v.resize_image(&a, from_page(w), from_page(h));
		});
		p.add_controller(drag);
	}

	/// Stores the image at `anchor` shown at `width` × `height` handheld pixels.
	fn resize_image(&self, anchor: &gtk::TextChildAnchor, width: u32, height: u32) {
		{
			let area = self.text_width();
			let mut anchors = self.anchors.borrow_mut();
			let Some((_, Anchor::Keep(Inline::Image(i)))) = anchors.iter_mut().find(|(a, _)| a == anchor) else {
				return;
			};
			if i.size_in(area) == (width, height) {
				return;
			}
			*i = i.with_size(width, height, area);
		}
		self.store();
	}

	fn insert_math(&self, it: &mut gtk::TextIter, text: &str, original: Option<MathBox>, active: bool) -> MathEdit {
		let anchor = self.buffer.create_child_anchor(it);
		let entry = MathEdit::new();
		entry.set_text(text);
		entry.set_editable(self.view.is_editable());
		entry.add_css_class("flat");
		entry.set_known(&self.known.borrow());
		entry.add_css_class("math-input");
		entry.update_property(&[gtk::accessible::Property::Label("Math Box")]);
		let result = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		result.add_css_class("math-result");
		// A result drawn from the top of a taller box sat above the input.
		result.set_valign(gtk::Align::Center);
		let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
		b.add_css_class("math-box");
		if !active {
			b.add_css_class("deactivated");
		}
		if original.as_ref().and_then(|m| m.setting("wrap")) == Some("false") {
			b.add_css_class("one-line");
		}
		b.append(&entry);
		b.append(&result);
		// A click on the mark shows the warning, as Math Box Options ▸ Show Warning Info... does.
		let mark = gtk::Button::builder()
			.label("\u{26A0}")
			.has_frame(false)
			.focus_on_click(false)
			.tooltip_text("Show Warning Info")
			.css_classes(["warning-sign"])
			.visible(false)
			.build();
		let (weak, e) = (Rc::downgrade(&self.0), entry.downgrade());
		mark.connect_clicked(move |_| {
			let Some((v, e)) = weak.upgrade().map(NotesView).zip(e.upgrade()) else {
				return;
			};
			e.grab_focus();
			let text = v.box_of(&e).and_then(|m| mathbox::warnings(&m));
			if let (Some(text), Some(w)) = (text, v.tab.upgrade().and_then(|t| t.window())) {
				let win = w.win.clone();
				glib::spawn_future_local(async move {
					dialogs::ask(&win, dialogs::WARNING, &text, &["OK"], 0).await;
				});
			}
		});
		b.append(&mark);
		self.view.add_child_at_anchor(&b, &anchor);
		let iomode = original.as_ref().and_then(|m| m.setting("iomode"));
		result.set_visible(iomode != Some("3"));
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(&self.0);
		focus.connect_enter(move |f| {
			if let Some(v) = weak.upgrade().map(NotesView) {
				v.set_in_box(true);
				v.enter_box(f.widget());
			}
		});
		if iomode == Some("2") {
			// Hide Input: the input shows while the box has the keyboard; a click on the box gives it the keyboard.
			entry.set_visible(false);
			let e = entry.clone();
			focus.connect_leave(move |_| {
				let e = e.clone();
				glib::idle_add_local_once(move || {
					if !e.has_focus() {
						e.set_visible(false);
					}
				});
			});
			let click = gtk::GestureClick::new();
			let e = entry.clone();
			click.connect_pressed(move |g, _, _, _| {
				g.set_state(gtk::EventSequenceState::Claimed);
				e.set_visible(true);
				e.grab_focus();
			});
			b.add_controller(click);
		}
		entry.add_controller(focus);
		let weak = Rc::downgrade(&self.0);
		entry.connect_activate(move |e| {
			if let Some(v) = weak.upgrade().map(NotesView) {
				// First, so that the new box is in one undo step with what was typed.
				v.open_next(e);
				v.evaluate_entry(e, false);
			}
		});
		// Ctrl+Enter approximates; the field itself takes any Enter as `activate`.
		let keys = super::keypad::controller();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |k, key, _, state| {
			let Some(e) = k.widget().and_downcast::<MathEdit>().filter(|e| !e.composes()) else {
				return glib::Propagation::Proceed;
			};
			if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
				&& state.contains(gdk::ModifierType::CONTROL_MASK)
				&& let Some(v) = weak.upgrade().map(NotesView)
			{
				v.evaluate_entry(&e, true);
				return glib::Propagation::Stop;
			}
			let alone = !state.intersects(MODIFIERS);
			if alone && key == gdk::Key::BackSpace && e.is_editable() && e.text().is_empty() {
				if let Some(v) = weak.upgrade().map(NotesView) {
					v.remove_box(&e);
				}
				return glib::Propagation::Stop;
			}
			// An arrow or Tab that finds nothing more in the box leaves it, and Esc does at once.
			let mut at = e.editor();
			let (moves, to) = match (key, arrow(key, state)) {
				(_, Some(Arrow::Left)) => (at.left(false), Arrow::Left),
				(_, Some(Arrow::Right)) => (at.right(false), Arrow::Right),
				(_, Some(Arrow::Up)) => (at.vertical(true), Arrow::Up),
				(_, Some(Arrow::Down)) => (at.vertical(false), Arrow::Down),
				(gdk::Key::Tab | gdk::Key::KP_Tab, None) if alone => (at.tab(false), Arrow::Right),
				(gdk::Key::Escape, None) if alone => (false, Arrow::Right),
				_ => return glib::Propagation::Proceed,
			};
			if !moves && matches!(to, Arrow::Up | Arrow::Down) && e.step_line(matches!(to, Arrow::Down)) {
				return glib::Propagation::Stop;
			}
			if !moves && let Some(v) = weak.upgrade().map(NotesView) {
				v.leave_box(&e, to);
				return glib::Propagation::Stop;
			}
			glib::Propagation::Proceed
		});
		entry.add_controller(keys);
		let (weak, shown) = (Rc::downgrade(&self.0), result.clone());
		entry.connect_changed(move |e| {
			if let Some(v) = weak.upgrade().map(NotesView)
				&& !v.loading.get()
			{
				// As in TI's Notes: the result belongs to the input that was evaluated.
				if !v.show_stored(e, &shown) {
					show_result(&shown, "", None);
					if let Some(mark) = shown.next_sibling() {
						mark.set_visible(false);
					}
				}
				v.show_box(false);
				v.schedule_flush();
			}
		});
		let frame = b.downgrade();
		let refit = move |_: &MathEdit| {
			if let Some(b) = frame.upgrade() {
				fit(&b);
			}
		};
		entry.connect_changed(refit.clone());
		// Hide Input shows the input while the box has the keyboard.
		entry.connect_visible_notify(refit);
		fit(&b);
		self.anchors.borrow_mut().push((
			anchor,
			Anchor::Math {
				entry: entry.clone(),
				result,
				original,
				active,
			},
		));
		entry
	}

	/// Fits the boxes and images again when the page has another width.
	fn connect_fit(&self) {
		let weak = Rc::downgrade(&self.0);
		let refit = move |a: &gtk::Adjustment| {
			let (weak, width) = (weak.clone(), a.page_size());
			// Not while the page is laid out.
			glib::idle_add_local_once(move || {
				let Some(v) = weak.upgrade().map(NotesView) else { return };
				if v.fitted.replace(width) == width {
					return;
				}
				for (at, a) in v.anchors.borrow().iter() {
					match a {
						Anchor::Math { result, .. } => {
							if let Some(b) = result.parent().and_downcast::<gtk::Box>() {
								fit(&b);
							}
						}
						Anchor::Keep(Inline::Image(i)) => {
							let (w, h) = v.size_of(i);
							let pictures = at
								.widgets()
								.into_iter()
								.filter_map(|p| p.downcast::<gtk::Picture>().ok());
							pictures.for_each(|p| p.set_size_request(w, h));
						}
						_ => {}
					}
				}
			});
		};
		let follow = move |v: &gtk::TextView| {
			if let Some(a) = v.hadjustment() {
				refit(&a);
				a.connect_page_size_notify(refit.clone());
			}
		};
		follow(&self.view);
		// The scrolled window gives the view another one.
		self.view.connect_hadjustment_notify(follow);
	}

	/// Where the box of `entry` stands in the text.
	fn place_of(&self, entry: &MathEdit) -> Option<gtk::TextIter> {
		let anchor = self.anchors.borrow().iter().find_map(|(a, k)| match k {
			Anchor::Math { entry: e, .. } if e == entry => Some(a.clone()),
			_ => None,
		});
		let anchor = anchor.filter(|a| !a.is_deleted())?;
		Some(self.buffer.iter_at_child_anchor(&anchor))
	}

	/// Enter in a box with nothing after it opens an empty one on a new line, as in TI. Text that cannot run opens none.
	fn open_next(&self, entry: &MathEdit) {
		let text = entry.text();
		let runs = text.trim().is_empty() || mathbox::notice(&text).is_none() && nspire_math::parse(&text).is_ok();
		let Some(mut at) = self.place_of(entry).filter(|_| runs && self.view.is_editable()) else {
			return;
		};
		at.forward_char();
		if at.is_end() {
			self.buffer.insert(&mut at, "\n");
			self.insert_math(&mut at, "", None, true).grab_focus();
			self.schedule_flush();
		}
	}

	/// Takes the box of `entry` out of the text and puts the caret in its place.
	fn remove_box(&self, entry: &MathEdit) {
		let Some(mut start) = self.place_of(entry) else { return };
		self.buffer.place_cursor(&start);
		self.view.grab_focus();
		let mut end = start;
		end.forward_char();
		self.buffer.delete(&mut start, &mut end);
	}

	/// Puts the caret from the box of `entry` into the text: beside the box, or on the line above or below.
	fn leave_box(&self, entry: &MathEdit, to: Arrow) {
		let Some(mut at) = self.place_of(entry) else { return };
		match to {
			Arrow::Left => {}
			Arrow::Right => {
				at.forward_char();
			}
			Arrow::Up => {
				self.view.backward_display_line(&mut at);
			}
			Arrow::Down => {
				if !self.view.forward_display_line(&mut at) {
					at.forward_to_line_end();
				}
			}
		}
		self.buffer.place_cursor(&at);
		self.view.grab_focus();
		self.view.scroll_mark_onscreen(&self.buffer.get_insert());
	}

	/// F12, TI's Break on a computer, stops the math boxes that run, and so does Esc after Enter in one.
	fn connect_break(&self) {
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		keys.connect_key_pressed(move |_, key, _, _| {
			let Some((v, tab)) = weak.upgrade().and_then(|v| Some((v.clone(), v.tab.upgrade()?))) else {
				return glib::Propagation::Proceed;
			};
			if key != gdk::Key::F12 && (key != gdk::Key::Escape || v.running.get() == 0) {
				return glib::Propagation::Proceed;
			}
			tab.break_cas(v.pane.problem);
			glib::Propagation::Stop
		});
		self.view.add_controller(keys);
	}

	/// The math box at `at`, when its input shows.
	fn box_at(&self, at: &gtk::TextIter) -> Option<MathEdit> {
		let anchor = at.child_anchor()?;
		let anchors = self.anchors.borrow();
		let entry = anchors.iter().find_map(|(a, k)| match k {
			Anchor::Math { entry, .. } if *a == anchor => Some(entry.clone()),
			_ => None,
		});
		entry.filter(WidgetExt::is_visible)
	}

	/// After Undo and Redo: the caret goes behind what the step changed, or into the math box that it changed. The
	/// page had `old` before and has `new` now.
	pub(super) fn show_change(&self, old: &Notes, new: &Notes) {
		let Some((start, end)) = model::changed_part(old, new) else {
			if let (Some(v), Some(old), Some(new)) = (&self.answer, &old.answer, &new.answer) {
				v.show_change(old, new);
			}
			return;
		};
		let at = |i: usize| i32::try_from(i).unwrap_or(i32::MAX);
		while self.rest().is_some_and(|r| r.offset() < at(end)) {
			self.build_more();
		}
		self.buffer.place_cursor(&self.buffer.iter_at_offset(at(end)));
		let changed = (end == start + 1).then(|| self.box_at(&self.buffer.iter_at_offset(at(start))));
		if let Some(entry) = changed.flatten() {
			entry.grab_focus();
			entry.edit(|e| e.end());
		} else {
			self.view.grab_focus();
		}
		super::program::show_caret(&self.view);
	}

	/// Left and Right in the text go into a math box, not over it.
	fn connect_arrows(&self) {
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(&self.0);
		let composing = super::im::composing(&self.view);
		keys.connect_key_pressed(move |_, key, _, state| {
			let Some(v) = weak.upgrade().map(NotesView).filter(|_| !composing.get()) else {
				return glib::Propagation::Proceed;
			};
			let right = match arrow(key, state) {
				Some(Arrow::Right) => true,
				Some(Arrow::Left) => false,
				_ => return glib::Propagation::Proceed,
			};
			if !v.view.has_focus() || v.buffer.has_selection() {
				return glib::Propagation::Proceed;
			}
			let mut at = v.buffer.iter_at_mark(&v.buffer.get_insert());
			if !right && !at.backward_char() {
				return glib::Propagation::Proceed;
			}
			let Some(entry) = v.box_at(&at) else {
				return glib::Propagation::Proceed;
			};
			entry.grab_focus();
			entry.edit(|e| if right { e.home() } else { e.end() });
			glib::Propagation::Stop
		});
		self.view.add_controller(keys);
	}

	/// Edit ▸ Copy: the selection with its boxes, images and formats for Notes pages, its text for all else.
	fn copy(&self) {
		let Some((start, end)) = self.buffer.selection_bounds() else {
			return;
		};
		let Some(tab) = self.tab.upgrade() else { return };
		let paras = self.pieces_in(start, end);
		let doc = tab.doc.borrow();
		let images = paras
			.iter()
			.flatten()
			.filter_map(|p| match p {
				Piece::Keep(Inline::Image(i)) => Some((i.name.clone(), doc.file(&i.name)?.data.clone())),
				_ => None,
			})
			.collect();
		let text = gdk::ContentProvider::for_value(&plain(&paras, true).to_value());
		let copied = glib::BoxedAnyObject::new(Copied {
			paras,
			images,
			from: Rc::downgrade(&self.0),
		});
		let own = gdk::ContentProvider::for_value(&copied.to_value());
		// Refused only while another program holds the clipboard; what it holds then stays.
		let _ = self
			.view
			.clipboard()
			.set_content(Some(&gdk::ContentProvider::new_union(&[own, text])));
	}

	/// Whether the point of the view is in a selection with a box or an image.
	fn holds_anchors_at(&self, x: f64, y: f64) -> bool {
		let Some((start, end)) = self.buffer.selection_bounds() else {
			return false;
		};
		let (x, y) = self
			.view
			.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
		self.view
			.iter_at_location(x, y)
			.is_some_and(|at| at.in_range(&start, &end))
			&& self.buffer.slice(&start, &end, true).contains('\u{FFFC}')
	}

	/// Pastes a picture another program copied, at the caret; `false` when the clipboard holds none, or text too.
	fn paste_picture(&self) -> bool {
		let clipboard = self.view.clipboard();
		let formats = clipboard.formats();
		if !formats.contains_type(gdk::Texture::static_type()) || formats.contains_type(String::static_type()) {
			return false;
		}
		let weak = Rc::downgrade(&self.0);
		clipboard.read_texture_async(None::<&gio::Cancellable>, move |t| {
			if let (Ok(Some(t)), Some(v)) = (t, weak.upgrade().map(NotesView))
				&& let Some(image) = image_of(&t)
			{
				v.insert_image(image);
			}
		});
		true
	}

	/// Edit ▸ Paste of what a Notes page copied, as one undo step; `false` when the clipboard holds something else.
	fn paste_copied(&self) -> bool {
		let content = self.view.clipboard().content();
		let copied = content.and_then(|c| c.value(glib::BoxedAnyObject::static_type()).ok());
		let Some(copied) = copied.and_then(|v| v.get::<glib::BoxedAnyObject>().ok()) else {
			return false;
		};
		let Ok(copied) = copied.try_borrow::<Copied>() else {
			return false;
		};
		let Some(tab) = self.tab.upgrade().filter(|_| self.view.is_editable()) else {
			return true;
		};
		self.flush();
		let same = Weak::ptr_eq(&copied.from, &Rc::downgrade(&self.0));
		// Attachments this document lacks come along under names of its own.
		let mut names = HashMap::new();
		for (name, data) in &copied.images {
			let doc = tab.doc.borrow();
			if doc.file(name).is_some_and(|f| f.data == *data) {
				continue;
			}
			let Ok(image) = Image::from_bmp(data) else { continue };
			let Ok(new) = doc.next_image_name(&image) else { continue };
			// The name follows from the picture: two attachments with one picture become one.
			if !names.values().any(|n| *n == new) {
				self.textures.borrow_mut().insert(new.clone(), Some(texture(&image)));
				self.pending.borrow_mut().push(Edit::AddImage { image });
			}
			names.insert(name.as_str(), new);
		}
		let mut paras = copied.paras.clone();
		for p in paras.iter_mut().flatten() {
			match p {
				// The other page's format entries are not this one's: the format itself finds or makes one here.
				Piece::Text { id, .. } => *id = None,
				Piece::Shape { runs, original, .. } => {
					runs.iter_mut().for_each(|r| r.id = None);
					if !same {
						*original = None;
					}
				}
				Piece::Math { original, .. } if !same => *original = original.take().map(|m| m.without_formats()),
				Piece::Keep(Inline::Image(i)) => {
					if let Some(new) = names.get(i.name.as_str()) {
						let area = self.text_width();
						let (own, shown) = ((i.width, i.height), i.size_in(area));
						let new = ImageRef::new(new, own.0, own.1);
						*i = if own == shown {
							new
						} else {
							new.with_size(shown.0, shown.1, area)
						};
					}
				}
				Piece::Keep(inline) if !same => {
					if let Inline::Other(e) = &*inline
						&& let Some(text) = chem_text(e)
					{
						*inline = chem_box(None, &text);
					}
				}
				_ => {}
			}
		}
		let from = self.anchors.borrow().len();
		self.loading.set(true);
		self.buffer.delete_selection(false, true);
		let caret = self.buffer.get_insert();
		self.append(&self.buffer.iter_at_mark(&caret), paras);
		self.loading.set(false);
		self.whole.set(true);
		self.build_soon();
		self.show_results(from);
		self.typing.set(self.attrs_before(&self.buffer.iter_at_mark(&caret)));
		self.sync();
		if self.store() {
			self.view.scroll_mark_onscreen(&caret);
		} else {
			// Refused (the error is shown): the page goes back to what the document holds.
			tab.render();
		}
		true
	}

	/// The text as paragraphs of pieces.
	fn pieces(&self) -> Vec<Vec<Piece>> {
		self.pieces_in(self.buffer.start_iter(), self.buffer.end_iter())
	}

	/// The text from `it` to `end` as paragraphs of pieces.
	fn pieces_in(&self, mut it: gtk::TextIter, end: gtk::TextIter) -> Vec<Vec<Piece>> {
		let anchors = self.anchors.borrow();
		let anchors = by_anchor(&anchors);
		let mut paras: Vec<Vec<Piece>> = vec![Vec::new()];
		while it < end {
			let Some(para) = paras.last_mut() else { break };
			if let Some(a) = it.child_anchor() {
				match anchors.get(&a) {
					Some(Anchor::Math {
						entry,
						original,
						active,
						..
					}) => para.push(Piece::Math {
						text: entry.text(),
						original: original.clone(),
						active: *active,
					}),
					Some(Anchor::Chem { entry, original }) => {
						para.push(Piece::Keep(chem_box(original.as_ref(), &entry.text())));
					}
					Some(Anchor::Shape { kind, text, original }) => para.push(Piece::Shape {
						kind: *kind,
						runs: text.runs(),
						original: original.clone(),
					}),
					Some(Anchor::Slider { control, original }) => para.push(slider::piece(control, original)),
					Some(Anchor::Keep(i)) => para.push(Piece::Keep(i.clone())),
					Some(Anchor::Rest(r)) => {
						para.extend(r.first().into_iter().flatten().cloned());
						paras.extend(r.iter().skip(1).cloned());
					}
					None => {}
				}
			} else if let Some(p) = it.paintable() {
				let strip = self.images.borrow().get(&p).cloned().unwrap_or_default();
				para.extend(strip.into_iter().map(|i| Piece::Keep(Inline::Image(i))));
			} else if it.char() == '\n' {
				paras.push(Vec::new());
			} else {
				let (format, id) = attrs(&it);
				let c = it.char();
				match para.last_mut() {
					Some(Piece::Text { text, format: f, id: i }) if *f == format && *i == id => text.push(c),
					_ => para.push(Piece::Text {
						text: c.to_string(),
						format,
						id,
					}),
				}
			}
			it.forward_char();
		}
		paras
	}

	fn schedule_flush(&self) {
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
		let weak = Rc::downgrade(&self.0);
		let id = glib::timeout_add_local_once(FLUSH_DELAY, move || {
			if let Some(v) = weak.upgrade() {
				v.timer.borrow_mut().take();
				NotesView(v.clone()).flush();
				if let Some(t) = v.tab.upgrade() {
					t.undo_changed();
				}
			}
		});
		*self.timer.borrow_mut() = Some(id);
		if let Some(t) = self.tab.upgrade() {
			t.undo_changed();
		}
	}

	/// Whether something was typed that the document does not have yet.
	pub(super) fn is_typing(&self) -> bool {
		self.parts().iter().any(|v| v.timer.borrow().is_some())
	}

	/// The page is re-rendered: this view never stores again.
	pub fn detach(&self) {
		if let Some(a) = &self.answer {
			a.detach();
		}
		self.detached.set(true);
		self.asked.store(true, Ordering::Relaxed);
		self.drawn.borrow().store(true, Ordering::Relaxed);
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
	}

	/// Store the paragraphs that changed since the document last saw them, as one undo step.
	pub fn flush(&self) {
		if let Some(a) = &self.answer {
			a.flush();
		}
		self.store();
		self.own_sliders().iter().for_each(super::slider::Control::flush);
	}

	/// [`NotesView::flush`] for this part only; `false` when the document refused the change.
	fn store(&self) -> bool {
		if let Some(t) = self.timer.borrow_mut().take() {
			t.remove();
		}
		if self.detached.get() {
			return true;
		}
		if !self.view.is_editable() {
			return true;
		}
		let Some(tab) = self.tab.upgrade() else { return true };
		let notes = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Notes(n)) => n,
			_ => return true,
		};
		let notes = match (self.answer_part, notes) {
			(false, n) => n,
			(true, Notes { answer: Some(a), .. }) => *a,
			(true, _) => return true,
		};
		let old: Vec<Vec<Piece>> = notes.paragraphs.iter().map(|p| model::pieces_of(&notes, p)).collect();
		let new = self.pieces();
		let mut pre = 0;
		while pre < old.len() && pre < new.len() && model::same_pieces(&old[pre], &new[pre]) {
			pre += 1;
		}
		let mut suf = 0;
		while suf < old.len() - pre
			&& suf < new.len() - pre
			&& model::same_pieces(&old[old.len() - 1 - suf], &new[new.len() - 1 - suf])
		{
			suf += 1;
		}
		let lead: Vec<Edit> = self.pending.borrow_mut().drain(..).collect();
		if (old.len() - pre - suf, new.len() - pre - suf) == (0, 0) && lead.is_empty() {
			return true;
		}
		// The formats this change needs that the note lacks.
		let mut added = Vec::new();
		for p in &new[pre..new.len() - suf] {
			model::paragraph_of(p, &notes, &mut added, false);
		}
		let explicit = !notes.formats.is_empty() || !added.is_empty();
		if notes.formats.is_empty() && !added.is_empty() {
			// The note gets its first formatManager: every run then names its format, as TI writes it.
			(pre, suf) = (0, 0);
		}
		let (om, nm) = (old.len() - pre - suf, new.len() - pre - suf);
		added.clear();
		let mut paras = Vec::new();
		for k in 0..om.min(nm) {
			paras.push(NotesEdit::SetParagraph {
				index: pre + k,
				paragraph: model::paragraph_of(&new[pre + k], &notes, &mut added, explicit),
			});
		}
		for k in om..nm {
			paras.push(NotesEdit::InsertParagraph {
				index: pre + k,
				paragraph: model::paragraph_of(&new[pre + k], &notes, &mut added, explicit),
			});
		}
		for _ in nm..om {
			paras.push(NotesEdit::RemoveParagraph(pre + nm));
		}
		let answer = self.answer_part;
		// A slider's value is the engine's already.
		let synced = lead.iter().any(|e| matches!(e, Edit::SetVariable { .. }));
		let edits = lead
			.into_iter()
			.chain(
				added
					.into_iter()
					.map(|(id, format)| NotesEdit::AddFormat { id, format })
					.chain(paras)
					.map(|edit| Edit::Notes {
						pane: self.pane,
						edit: if answer {
							NotesEdit::Answer(Box::new(edit))
						} else {
							edit
						},
					}),
			)
			.collect();
		tab.transaction("Edit Notes", edits, Some(self.pane), synced)
	}

	/// Format ▸ Bold / Italic / Underline / Strikethrough / Superscript / Subscript (`bold`, `italic`, `underline`,
	/// `strike`, `superscript`, `subscript`): toggles the selection, or the format of what is typed next.
	pub fn toggle(&self, which: &str) {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.toggle(which);
		}
		if !self.view.is_editable() || !FORMAT_TAGS.contains(&which) {
			return;
		}
		// Off only where every character has it.
		let has = |f: &TextFormat| match which {
			"bold" => f.bold,
			"italic" => f.italic,
			"underline" => f.underline,
			"strike" => f.strike,
			"subscript" => f.subscript,
			_ => f.superscript,
		};
		let set = |f: TextFormat, on: bool| if has(&f) == on { f } else { toggled(f, which) };
		if let Some(t) = self.current_shape() {
			let on = !t.formats().iter().all(has);
			return self.restyle_shape(&t, &|f| set(f, on));
		}
		if let Some((start, end)) = self.buffer.selection_bounds() {
			let shapes = self.shapes_between(start.offset(), end.offset());
			let table = self.buffer.tag_table();
			let Some(tag) = table.lookup(which) else {
				return;
			};
			let mut it = start;
			let mut all = shapes.iter().flat_map(ShapeText::all_formats).all(|f| has(&f));
			while it < end {
				if it.char() != '\n' && it.child_anchor().is_none() && !it.has_tag(&tag) {
					all = false;
					break;
				}
				it.forward_char();
			}
			for t in shapes {
				t.change(true, &|f| set(f, !all));
			}
			if all {
				self.buffer.remove_tag(&tag, &start, &end);
			} else {
				let other = match which {
					"subscript" => table.lookup("superscript"),
					"superscript" => table.lookup("subscript"),
					_ => None,
				};
				if let Some(o) = other {
					self.buffer.remove_tag(&o, &start, &end);
				}
				self.buffer.apply_tag(&tag, &start, &end);
			}
			self.schedule_flush();
		} else {
			let (f, id) = self.typing.get();
			self.typing.set((toggled(f, which), id));
		}
		self.view.grab_focus();
	}

	/// Insert ▸ Chem Box (Ctrl+E) at the cursor; the new box has the keyboard.
	pub fn insert_chem_box(&self) -> Option<gtk::Entry> {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_chem_box();
		}
		if !self.view.is_editable() {
			return None;
		}
		let mut it = self.buffer.iter_at_mark(&self.buffer.get_insert());
		let entry = self.insert_chem(&mut it, None);
		entry.grab_focus();
		self.schedule_flush();
		Some(entry)
	}

	/// A chem box: typed text shown as TI shows it (subscript digits, spaces around `+`), never evaluated.
	fn insert_chem(&self, it: &mut gtk::TextIter, original: Option<nspire_doc::xml::Element>) -> gtk::Entry {
		let anchor = self.buffer.create_child_anchor(it);
		let entry = gtk::Entry::builder()
			.text(original.as_ref().and_then(chem_text).unwrap_or_default())
			.editable(self.view.is_editable())
			.has_frame(false)
			.build();
		// The field is as wide as its text.
		let fit = |e: &gtk::Entry| e.set_width_chars(i32::try_from(e.text().chars().count()).unwrap_or(0).max(2));
		fit(&entry);
		entry.add_css_class("math-box");
		entry.update_property(&[gtk::accessible::Property::Label("Chem Box")]);
		keep_xml_chars_in(&entry);
		self.view.add_child_at_anchor(&entry, &anchor);
		let weak = Rc::downgrade(&self.0);
		let focus = gtk::EventControllerFocus::new();
		focus.connect_enter(move |f| {
			if let Some(v) = weak.upgrade() {
				NotesView(v).enter_box(f.widget());
			}
		});
		entry.add_controller(focus);
		let weak = Rc::downgrade(&self.0);
		entry.connect_changed(move |e| {
			fit(e);
			let Some(v) = weak.upgrade().map(NotesView) else { return };
			if v.loading.get() {
				return;
			}
			subscript_typing(e);
			v.show_box(false);
			v.schedule_flush();
		});
		self.anchors.borrow_mut().push((
			anchor,
			Anchor::Chem {
				entry: entry.clone(),
				original,
			},
		));
		entry
	}

	/// Insert ▸ Shape at the cursor: what is typed next goes into the shape, and Right leaves it
	/// (ui-reference 12.13.1).
	pub fn insert_shape(&self, kind: usize) -> Option<gtk::Text> {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_shape(kind);
		}
		if !self.view.is_editable() || self.in_box.get() {
			return None;
		}
		let mut it = self.buffer.iter_at_mark(&self.buffer.get_insert());
		self.buffer.place_cursor(&it);
		let entry = self.insert_shape_box(&mut it, kind, &[], None);
		entry.grab_focus();
		Some(entry)
	}

	/// A shape: its text in a field, with TI's mark before it (Angle, Triangle, Circle) or over it.
	fn insert_shape_box(
		&self,
		it: &mut gtk::TextIter,
		kind: usize,
		runs: &[ShapeRun],
		original: Option<nspire_doc::xml::Element>,
	) -> gtk::Text {
		let anchor = self.buffer.create_child_anchor(it);
		// A bare text field: an entry's padding would lift the text off the line.
		let entry = gtk::Text::builder()
			.text(runs.iter().map(|r| r.text.as_str()).collect::<String>())
			.editable(self.view.is_editable())
			.build();
		let fit = |e: &gtk::Text| e.set_width_chars(i32::try_from(e.text().chars().count()).unwrap_or(0).max(1));
		fit(&entry);
		let name = SHAPES.get(kind).map_or("Shape", |s| s.1);
		entry.update_property(&[gtk::accessible::Property::Label(name)]);
		keep_xml_chars_in(&entry);
		let glyph = SHAPE_GLYPHS.get(kind).map(|g| gtk::Label::new(Some(g)));
		let shape = if let Some(glyph) = &glyph {
			let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
			b.append(glyph);
			b
		} else {
			let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
			let mark = gtk::DrawingArea::builder().content_height(7).build();
			mark.set_draw_func(move |a, cr, w, h| draw_over_mark(a, cr, w, h, kind));
			b.append(&mark);
			b
		};
		shape.append(&entry);
		self.view.add_child_at_anchor(&shape, &anchor);
		// The view sets a widget's bottom on the baseline: lower the shape by the font's descent.
		let table = self.buffer.tag_table();
		let rise = table.lookup(SHAPE_RISE).unwrap_or_else(|| {
			let descent = self.view.pango_context().metrics(None, None).descent();
			let t = gtk::TextTag::builder().name(SHAPE_RISE).rise(-descent).build();
			table.add(&t);
			t
		});
		let mut end = self.buffer.iter_at_child_anchor(&anchor);
		let start = end;
		end.forward_char();
		self.buffer.apply_tag(&rise, &start, &end);
		// Right at the end of the text leaves the shape, as in TI.
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let (weak, e, a) = (Rc::downgrade(&self.0), entry.clone(), anchor.clone());
		let composing = super::im::composing(&entry);
		keys.connect_key_pressed(move |_, key, _, state| {
			let plain =
				!state.intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::CONTROL_MASK) && !composing.get();
			let at_end = e.position() == i32::try_from(e.text().chars().count()).unwrap_or(-1);
			if matches!(key, gdk::Key::Right | gdk::Key::KP_Right)
				&& plain
				&& at_end
				&& e.selection_bounds().is_none()
				&& let Some(v) = weak.upgrade().map(NotesView)
				&& !a.is_deleted()
			{
				let mut after = v.buffer.iter_at_child_anchor(&a);
				after.forward_char();
				v.buffer.place_cursor(&after);
				v.view.grab_focus();
				return glib::Propagation::Stop;
			}
			glib::Propagation::Proceed
		});
		entry.add_controller(keys);
		let text = ShapeText::new(&entry, glyph, runs, self.default_format.get(), self.dark.get());
		// The format commands go to the shape while it has the keyboard, and the bar shows its format.
		let show = |v: &std::rc::Weak<Inner>, e: &gtk::Text| {
			if let Some(v) = v.upgrade().map(NotesView)
				&& e.has_focus()
			{
				let own = v.anchors.borrow().iter().find_map(|(_, a)| match a {
					Anchor::Shape { text, .. } if text.entry() == e => Some(text.clone()),
					_ => None,
				});
				v.in_shape.replace(own);
				v.sync();
				v.enter_box(Some(e.clone().upcast()));
			}
		};
		let weak = Rc::downgrade(&self.0);
		entry.connect_has_focus_notify(move |e| show(&weak, e));
		let weak = Rc::downgrade(&self.0);
		entry.connect_cursor_position_notify(move |e| {
			show(&weak, e);
			if let Some(v) = weak.upgrade().filter(|_| e.has_focus()) {
				NotesView(v).show_box(false);
			}
		});
		let weak = Rc::downgrade(&self.0);
		entry.connect_selection_bound_notify(move |e| show(&weak, e));
		let weak = Rc::downgrade(&self.0);
		entry.connect_changed(move |e| {
			fit(e);
			if let Some(v) = weak.upgrade().map(NotesView)
				&& !v.loading.get()
			{
				v.schedule_flush();
			}
		});
		self.anchors
			.borrow_mut()
			.push((anchor, Anchor::Shape { kind, text, original }));
		entry
	}

	/// The shapes in order, with their kind (tests type into them).
	pub fn shapes(&self) -> Vec<(usize, gtk::Text)> {
		self.anchors
			.borrow()
			.iter()
			.filter_map(|(_, a)| match a {
				Anchor::Shape { kind, text, .. } => Some((*kind, text.entry().clone())),
				_ => None,
			})
			.collect()
	}

	/// The chem boxes in order (tests type into them).
	pub fn chem_boxes(&self) -> Vec<gtk::Entry> {
		self.anchors
			.borrow()
			.iter()
			.filter_map(|(_, a)| match a {
				Anchor::Chem { entry, .. } => Some(entry.clone()),
				_ => None,
			})
			.collect()
	}

	/// Insert ▸ Math Box (Ctrl+M) at the cursor; the new box has the keyboard.
	pub fn insert_math_box(&self) -> Option<MathEdit> {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_math_box();
		}
		if !self.view.is_editable() {
			return None;
		}
		let mut it = self.buffer.iter_at_mark(&self.buffer.get_insert());
		let entry = self.insert_math(&mut it, "", None, true);
		entry.grab_focus();
		self.schedule_flush();
		Some(entry)
	}

	/// Insert ▸ Image...: `image` at the cursor, stored with its attachment as one undo step.
	pub fn insert_image(&self, image: Image) -> bool {
		let v = self.target();
		if !Rc::ptr_eq(&v.0, &self.0) {
			return v.insert_image(image);
		}
		if !self.view.is_editable() {
			return false;
		}
		let Some(tab) = self.tab.upgrade() else { return false };
		self.flush();
		let name = tab.doc.borrow().next_image_name(&image);
		let name = match name {
			Ok(n) => n,
			Err(e) => {
				if let Some(w) = tab.window() {
					dialogs::show_error(w.win.upcast_ref(), e.to_string());
				}
				return false;
			}
		};
		let mut it = self.buffer.iter_at_mark(&self.buffer.get_insert());
		let inline = Inline::Image(ImageRef::new(&name, image.width, image.height));
		let anchor = self.insert_keep(&mut it, inline, Some(&texture(&image)));
		self.pending.borrow_mut().push(Edit::AddImage { image });
		if self.store() {
			super::program::show_caret(&self.view);
			return true;
		}
		// Refused (the error is shown): the text goes back to what the document holds.
		self.loading.set(true);
		let mut start = self.buffer.iter_at_child_anchor(&anchor);
		let mut end = start;
		end.forward_char();
		self.buffer.delete(&mut start, &mut end);
		self.anchors.borrow_mut().retain(|(a, _)| *a != anchor);
		self.loading.set(false);
		false
	}

	/// Every active math box that has a result or an error again, after a variable changed. One left without Enter
	/// waits for it.
	pub fn evaluate_all(&self) {
		for v in self.parts() {
			v.evaluate_own();
		}
	}

	fn evaluate_own(&self) {
		// A box further down may define what others use: the rest of the page is built, and so evaluated, step by step.
		self.refreshed.set(self.refreshed.get() + 1);
		self.whole.set(true);
		if let Some(tab) = self.tab.upgrade() {
			self.know_names(&tab);
		}
		self.build_soon();
		if !self.detached.get() && self.drawn.borrow().load(Ordering::Relaxed) {
			self.drawn.take();
		}
		for (entry, result, active) in self.boxes(0) {
			let failed = result.last_child().is_some_and(|w| w.widget_name() == ERROR);
			if active && (failed || self.box_of(&entry).is_some_and(|m| m.evaluated())) {
				self.evaluate_box(&entry, &result, None);
			}
		}
	}

	/// The part (question or answer) whose editable text holds `entry`.
	fn part_of(&self, entry: &MathEdit) -> Option<NotesView> {
		self.parts().into_iter().find(|v| {
			v.view.is_editable()
				&& v.anchors
					.borrow()
					.iter()
					.any(|(_, a)| matches!(a, Anchor::Math { entry: e, .. } if e == entry))
		})
	}

	/// Enter (Ctrl+Enter with `approx`) in the box of `entry`: it is evaluated and its result stored. As in TI's Notes,
	/// a deactivated box too.
	fn evaluate_entry(&self, entry: &MathEdit, approx: bool) {
		self.flush();
		let result = self.anchors.borrow().iter().find_map(|(_, a)| match a {
			Anchor::Math { entry: e, result, .. } if e == entry => Some(result.clone()),
			_ => None,
		});
		if let Some(r) = result {
			self.evaluate_box(entry, &r, Some(approx));
		}
	}

	/// Actions ▸ Evaluate (Enter) and Approximate (Ctrl+Enter, `approx`): the math box that last had the keyboard,
	/// as Enter does; with a selection in it, the selection (TI's Evaluate Selection).
	pub fn evaluate_current(&self, approx: bool) {
		let Some(entry) = mathview::last_focused() else { return };
		let Some(v) = self.part_of(&entry) else { return };
		if entry.editor().copy().is_some() {
			self.evaluate_selection(approx);
		} else {
			v.evaluate_entry(&entry, approx);
		}
	}

	/// Actions ▸ Deactivate All (`false`) and Activate All: every math box of the page.
	pub fn set_all_active(&self, active: bool) {
		for v in self.parts().into_iter().filter(|v| v.view.is_editable()) {
			let changed: Vec<(MathEdit, gtk::Box)> = v
				.anchors
				.borrow_mut()
				.iter_mut()
				.filter_map(|(_, a)| match a {
					Anchor::Math {
						entry,
						result,
						active: flag,
						..
					} if *flag != active => {
						*flag = active;
						Some((entry.clone(), result.clone()))
					}
					Anchor::Rest(paras) => {
						for p in paras.iter_mut().flatten() {
							if let Piece::Math { active: flag, .. } = p {
								*flag = active;
							}
						}
						None
					}
					_ => None,
				})
				.collect();
			for (entry, _) in &changed {
				mark_active(entry, active);
			}
			v.flush();
			if active {
				v.whole.set(true);
				v.build_soon();
				for (entry, result) in &changed {
					v.evaluate_box(entry, result, None);
				}
			}
		}
	}

	/// Actions ▸ Deactivate (`false`) and Activate: the math box that last had the keyboard. A deactivated box
	/// keeps the result it shows when a variable changes. Only Enter or Evaluate runs it.
	pub fn set_active(&self, active: bool) {
		let Some(entry) = mathview::last_focused() else { return };
		let Some(v) = self.part_of(&entry) else { return };
		let result = {
			let mut anchors = v.anchors.borrow_mut();
			let Some((result, flag)) = anchors.iter_mut().find_map(|(_, a)| match a {
				Anchor::Math {
					entry: e,
					result,
					active: flag,
					..
				} if *e == entry => Some((result.clone(), flag)),
				_ => None,
			}) else {
				return;
			};
			if *flag == active {
				return;
			}
			*flag = active;
			result
		};
		mark_active(&entry, active);
		v.flush();
		if active {
			v.evaluate_box(&entry, &result, None);
		}
	}

	/// Actions ▸ Evaluate Selection: the selected part of the math box that last had the keyboard is replaced by its
	/// result (approximated with `approx`).
	pub fn evaluate_selection(&self, approx: bool) {
		self.replace_selection(approx, false);
	}

	/// The selection replaced by its result; `select` leaves the result selected (Evaluate & Replace in TI).
	fn replace_selection(&self, approx: bool, select: bool) {
		let Some(entry) = mathview::last_focused() else { return };
		if self.part_of(&entry).is_none() {
			return;
		}
		let Some(text) = entry.editor().copy() else { return };
		let Some(tab) = self.tab.upgrade() else { return };
		let window = tab.window();
		let fail = move |msg: String| {
			if let Some(w) = &window {
				dialogs::show_error(w.win.upcast_ref(), msg);
			}
		};
		let node = match nspire_math::parse(&text) {
			Ok(n) => n,
			Err(e) => return fail(format!("Error: {}", e.message)),
		};
		let mut settings = tab.doc.borrow().display_settings();
		if approx {
			settings.calculation = CalculationMode::Approximate;
		}
		let cas = tab.cas(self.pane.problem);
		glib::spawn_future_local(async move {
			let out = cas.call(move |c| c.evaluate(&node, &settings)).await;
			// Something else was typed or selected meanwhile.
			if entry.editor().copy().as_ref() != Some(&text) {
				return;
			}
			match out {
				Some(Ok(o)) => {
					let start = entry
						.editor()
						.selection()
						.map_or(entry.editor().caret().pos, |(a, _)| a);
					entry.insert_text(&nspire_math::to_linear(&o.display));
					let end = entry.editor().caret().pos;
					if select {
						entry.edit(|e| {
							for _ in start..end {
								e.left(true);
							}
						});
					}
				}
				Some(Err(e)) => fail(model::error_text(&e)),
				None => fail("Error: Internal error".to_owned()),
			}
		});
	}

	/// Actions ▸ Evaluate & Replace: the selection, or else the whole math box that last had the keyboard, is
	/// replaced by its result, which stays selected; the box shows no result after it (ui-reference 12.17).
	pub fn evaluate_replace(&self) {
		let Some(entry) = mathview::last_focused() else { return };
		if self.part_of(&entry).is_none() {
			return;
		}
		if entry.editor().copy().is_none() {
			entry.set_position(0);
			entry.edit(|e| while e.right(true) {});
		}
		self.replace_selection(false, true);
	}

	/// The box an anchored math field stands for, as the document will store it.
	fn box_of(&self, entry: &MathEdit) -> Option<MathBox> {
		self.anchors.borrow().iter().find_map(|(_, a)| match a {
			Anchor::Math { entry: e, original, .. } if e == entry => Some(match original {
				Some(m) if m.text() == entry.text() => m.clone(),
				Some(m) => m.with_text(&entry.text()),
				None => MathBox::from_text(&entry.text()),
			}),
			_ => None,
		})
	}

	/// Evaluates the box of `entry` into `result`; with `store` (`Some(approx)`: Enter, Ctrl+Enter) the result is
	/// also stored in the box as one undo step.
	fn evaluate_box(&self, entry: &MathEdit, result: &gtk::Box, store: Option<bool>) {
		let Some(m) = self.box_of(entry) else { return };
		let symbol = mathbox::symbol(m.setting("symbol"));
		let show = move |r: &gtk::Box, w: Option<gtk::Widget>| show_result(r, symbol, w);
		let text = entry.text();
		let Some(tab) = self.tab.upgrade() else { return };
		if text.trim().is_empty() || m.setting("iomode") == Some("4") {
			show(result, None);
			return;
		}
		if let Some(notice) = mathbox::notice(&text) {
			if store.is_some()
				&& let Some(w) = tab.window()
			{
				super::dialogs::show_error(w.win.upcast_ref(), notice.into());
			}
			return;
		}
		// Shown only: a failure keeps the stored result (TI's engine made it; ours may lack a function), unless it is
		// of older values.
		let keep = store.is_none() && m.result().is_some();
		// A box last approximated (`comp="3"`) stays approximated when it is evaluated again for display.
		let approx = store.unwrap_or(m.setting("comp") == Some("3"));
		let (cas, node, settings) = match self.evaluation(&tab, &text, &m, approx) {
			Ok(e) => e,
			Err(_) if keep => return,
			Err(msg) => {
				show(result, Some(error_label(&msg)));
				return self.update_actions();
			}
		};
		// Drawing a page must not store `a:=5` again over a newer `a`.
		let node = if store.is_some() {
			Some(node)
		} else {
			mathbox::shown(node)
		};
		let Some(node) = node else { return };
		let r = result.clone();
		let (weak, e) = (Rc::downgrade(&self.0), entry.clone());
		let (asked, problem) = (store.is_some(), self.pane.problem);
		let end = if asked {
			self.asked.clone()
		} else {
			self.drawn.borrow().clone()
		};
		let mut io = cas.box_io(end, if asked { Cause::Enter } else { Cause::Page });
		self.running.set(self.running.get() + usize::from(asked));
		let (sets, refreshed) = (tab.sets.get(), self.refreshed.get());
		// A closed document stops its runs: they must not keep it.
		let tab = tab.downgrade();
		glib::spawn_future_local(async move {
			let ran = cas
				.call(move |c| {
					let before = c.variables();
					let out = io.run(c, &node, &settings);
					(out, io.broken(), before, c.variables())
				})
				.await;
			if let Some(v) = weak.upgrade() {
				v.running.set(v.running.get() - usize::from(asked));
			}
			let (out, broken, before, after) = match ran {
				Some((out, broken, before, after)) => (Some(out), broken, before, after),
				None => (None, false, Vec::new(), Vec::new()),
			};
			let current = |t: &DocTab| t.is_current(problem, &cas, sets);
			if asked && !tab.upgrade().is_some_and(|t| current(&t)) {
				// A variable changed meanwhile, or Undo took one back: the box runs again with what the document has.
				if let (Some(v), Some(tab)) = (weak.upgrade().map(NotesView), tab.upgrade())
					&& !v.detached.get()
					&& e.text() == text
				{
					// What it defined there is not in the document.
					if tab.is_engine(problem, &cas) {
						tab.reset_cas(problem);
					}
					if broken {
						let text = model::error_text(&nspire_cas::CasError::ti(180));
						show(&r, Some(error_label(&text)));
						v.update_actions();
					} else {
						v.evaluate_box(&e, &r, store);
					}
				}
				return;
			}
			// Drawing a page changes no variable, whatever a program in a box did.
			if !asked
				&& before != after
				&& let Some(tab) = tab.upgrade().filter(|t| t.is_engine(problem, &cas))
			{
				tab.reset_cas(problem);
			}
			// Every box of the page runs again since.
			if !asked && weak.upgrade().is_some_and(|v| v.refreshed.get() != refreshed) {
				return;
			}
			let shown = weak.upgrade().is_some_and(|v| !v.detached.get());
			if let Some(tab) = tab.upgrade().filter(|_| shown) {
				tab.box_ran(&m, matches!(out, Some(Ok(_))));
			}
			// The box can hold another text by now, which this is no answer for.
			if e.text() == text {
				let w: gtk::Widget = match &out {
					Some(Ok(o)) => MathView::new(Some(&o.display)).upcast(),
					_ if keep && !weak.upgrade().is_some_and(|v| NotesView(v).outdated(&m)) => return,
					Some(Err(e)) => error_label(&model::error_text(e)),
					None => error_label("Error: Internal error"),
				};
				r.set_widget_name("evaluated");
				show(&r, Some(w));
				if let Some(v) = weak.upgrade() {
					NotesView(v).update_actions();
				}
			}
			let (Some(approx), Some(tab)) = (store, tab.upgrade()) else {
				return;
			};
			let mut stored = false;
			// Errors are not stored: tns-format 7.1 records only results. Text typed meanwhile is not evaluated.
			if let Some(v) = weak.upgrade().map(NotesView)
				&& e.text() == text
			{
				let with = variables_stored(&tab, problem, &before, &after);
				stored = v.change_box(&e, "Evaluate", with, false, |m| match &out {
					Some(Ok(o)) => m.with_result(&o.display, &o.full, approx),
					_ => m,
				});
				if let Some(m) = v.box_of(&e) {
					show_mark(&r, &m);
				}
			}
			// What the document did not take (its page is gone) must not stay in the engine.
			if !stored && before != after {
				tab.reset_cas(problem);
			}
			tab.follow_cas(problem, &cas);
		});
	}

	/// The document has the second box of each pair where the first stood: the page shows it too.
	fn adopt(&self, swaps: &[(MathBox, MathBox)]) {
		let new_of = |m: &MathBox| swaps.iter().find(|(old, _)| old == m).map(|(_, new)| new);
		for v in self.parts() {
			let mut again = Vec::new();
			for (_, a) in v.anchors.borrow_mut().iter_mut() {
				match a {
					Anchor::Math {
						entry,
						result,
						original: Some(m),
						..
					} => {
						let Some(new) = new_of(m) else { continue };
						if entry.text() == m.text() {
							entry.set_text(new.text());
							again.push((entry.clone(), result.clone()));
						}
						*m = new.clone();
					}
					Anchor::Rest(paras) => {
						for p in paras.iter_mut().flatten() {
							if let Piece::Math {
								text,
								original: Some(m),
								..
							} = p
								&& let Some(new) = new_of(m)
							{
								new.text().clone_into(text);
								*m = new.clone();
							}
						}
					}
					_ => {}
				}
			}
			for (entry, result) in again {
				v.show_stored(&entry, &result);
			}
		}
	}

	/// What evaluating `text`, the input of box `m`, takes: the problem's engine, the parsed text and the document's
	/// settings with the box's Display Digits and Angle (Approximate with `approx`). `Err` is the message for text
	/// that does not parse.
	fn evaluation(
		&self,
		tab: &DocTab,
		text: &str,
		m: &MathBox,
		approx: bool,
	) -> Result<(CasWorker, MathNode, DisplaySettings), String> {
		let node = nspire_math::parse(text).map_err(|e| format!("Error: {}", e.message))?;
		let mut settings = mathbox::box_settings(
			tab.doc.borrow().display_settings(),
			m.setting("digits"),
			m.setting("angle"),
		);
		if approx {
			settings.calculation = CalculationMode::Approximate;
		}
		Ok((tab.cas(self.pane.problem), node, settings))
	}

	/// Whether the stored result of `m` is of older values. The boxes are looked up once each time they all run.
	fn outdated(&self, m: &MathBox) -> bool {
		let Some(tab) = self.tab.upgrade().filter(|_| !self.detached.get()) else {
			return false;
		};
		let pass = self.refreshed.get();
		let mut known = self.outdated.borrow_mut();
		if known.as_ref().is_none_or(|k| k.0 != pass) {
			*known = Some((pass, tab.outdated(self.pane)));
		}
		known.as_ref().is_some_and(|k| k.1.contains(m))
	}

	/// Stores `change` of the box of `entry` and `with` as one undo step; with `redraw` the page is then drawn again
	/// from the document. `false` when nothing was stored.
	fn change_box(
		&self,
		entry: &MathEdit,
		label: &str,
		with: Vec<Edit>,
		redraw: bool,
		change: impl FnOnce(MathBox) -> MathBox,
	) -> bool {
		let Some(v) = self.part_of(entry) else { return false };
		let Some(tab) = self.tab.upgrade() else { return false };
		// A page drawn again since (a late result) no longer stands for the document.
		if v.detached.get() {
			return false;
		}
		v.flush();
		let Some((para, k)) = v.locate(entry) else { return false };
		let notes = match tab.doc.borrow().pane(self.pane).and_then(|p| p.app()) {
			Ok(App::Notes(n)) if v.answer_part => n.answer.map(|a| *a),
			Ok(App::Notes(n)) => Some(n),
			_ => None,
		};
		let Some(mut items) = notes.and_then(|n| n.paragraphs.into_iter().nth(para)).map(|p| p.items) else {
			return false;
		};
		let Some(Inline::Math(m)) = items.iter_mut().filter(|i| matches!(i, Inline::Math(_))).nth(k) else {
			return false;
		};
		let new = change(m.clone());
		if new == *m && with.is_empty() {
			return false;
		}
		*m = new.clone();
		let edit = NotesEdit::SetParagraph {
			index: para,
			paragraph: Paragraph::new(items),
		};
		let edit = if v.answer_part {
			NotesEdit::Answer(Box::new(edit))
		} else {
			edit
		};
		let origin = (!redraw).then_some(self.pane);
		let mut edits = vec![Edit::Notes { pane: self.pane, edit }];
		edits.extend(with);
		tab.own_boxes.replace(vec![new.clone()]);
		let stored = tab.store_ran(label, edits, origin);
		tab.own_boxes.take();
		if !stored {
			return false;
		}
		// The paragraph's next store starts from the stored box.
		for (_, a) in v.anchors.borrow_mut().iter_mut() {
			if let Anchor::Math { entry: e, original, .. } = a
				&& e == entry
			{
				*original = Some(new.clone());
			}
		}
		true
	}

	fn set_in_box(&self, on: bool) {
		if on {
			self.in_shape.take();
		}
		if self.in_box.replace(on) != on {
			self.update_actions();
		}
	}

	/// Enables and disables the menu items, after the page that may be drawing this view is in place.
	fn update_actions(&self) {
		let tab = self.tab.clone();
		glib::idle_add_local_once(move || {
			if let Some(w) = tab.upgrade().and_then(|t| t.window()) {
				w.update_actions();
			}
		});
	}

	/// The warnings that came with the current math box's result (Math Box Options ▸ Show Warning Info...).
	pub fn current_warnings(&self) -> Option<String> {
		mathbox::warnings(&self.current_box()?.2)
	}

	/// The error the current math box shows (Math Box Options ▸ Show Error...).
	pub fn current_error(&self) -> Option<String> {
		let (v, entry, _) = self.current_box()?;
		let (_, result, _) = v.boxes(0).into_iter().find(|(e, ..)| *e == entry)?;
		let label = result.last_child().filter(|w| w.widget_name() == ERROR)?;
		Some(label.downcast::<gtk::Label>().ok()?.label().into())
	}

	/// Whether a math box, not the text, had the keyboard last (Math Box Options apply to it).
	pub fn in_math_box(&self) -> bool {
		self.current_box().is_some_and(|(v, ..)| v.in_box.get())
	}

	/// A Calculations item (`spec` as the Calculator menu has it) at the caret of the math box that last had the
	/// keyboard. A math box has no `Ans`: a postfix item inserts only its operator.
	pub fn insert_item(&self, spec: &str) {
		let Some((_, entry, _)) = self.current_box() else {
			return;
		};
		let spec = spec.strip_prefix("Ans").unwrap_or(spec);
		entry.edit(|e| crate::model::calcmenu::apply(e, spec));
		entry.grab_focus();
	}

	/// The editable part holding the math box that last had the keyboard, that box's field and its attributes.
	pub fn current_box(&self) -> Option<(NotesView, MathEdit, MathBox)> {
		let entry = mathview::last_focused()?;
		let v = self.part_of(&entry)?;
		let m = v.box_of(&entry)?;
		Some((v, entry, m))
	}

	/// Paragraph and position among the paragraph's math boxes of `entry`.
	fn locate(&self, entry: &MathEdit) -> Option<(usize, usize)> {
		let anchors = self.anchors.borrow();
		let anchors = by_anchor(&anchors);
		let (mut para, mut k) = (0, 0);
		let mut it = self.buffer.start_iter();
		while !it.is_end() {
			if let Some(a) = it.child_anchor() {
				if let Some(Anchor::Math { entry: e, .. }) = anchors.get(&a) {
					if e == entry {
						return Some((para, k));
					}
					k += 1;
				}
			} else if it.char() == '\n' {
				(para, k) = (para + 1, 0);
			}
			it.forward_char();
		}
		None
	}

	/// Math Box Attributes...: stores `changes` (attribute, value) in the box of `entry` as one undo step; the page
	/// is then drawn again from the document. `false` when nothing was stored.
	pub fn set_attributes(&self, entry: &MathEdit, changes: &[(String, String)]) -> bool {
		const LABEL: &str = "Math Box Attributes";
		let rescale = changes.iter().any(|(n, _)| matches!(n.as_str(), "digits" | "angle"));
		let all = changes.to_vec();
		let apply = |m: MathBox| changes.iter().fold(m, |m, (name, value)| m.with_setting(name, value));
		let Some(new) = self.box_of(entry).map(apply) else {
			return false;
		};
		// No Calculation leaves the box never evaluated (tns-format 7.1).
		if new.setting("iomode") == Some("4") {
			return self.change_box(entry, LABEL, Vec::new(), true, |m| apply(m).without_result());
		}
		let Some(tab) = self.tab.upgrade().filter(|_| rescale && new.evaluated()) else {
			return self.change_box(entry, LABEL, Vec::new(), true, apply);
		};
		let approx = new.setting("comp") == Some("3");
		let ready = self.evaluation(&tab, &entry.text(), &new, approx).ok();
		let Some((cas, node, settings)) = ready.and_then(|(c, n, s)| Some((c, mathbox::shown(n)?, s))) else {
			return self.change_box(entry, LABEL, Vec::new(), true, apply);
		};
		// An evaluated box shows its result in the new digits or angle: evaluated first, stored with them as one step.
		let (weak, e) = (Rc::downgrade(&self.0), entry.clone());
		let mut io = cas.box_io(self.asked.clone(), Cause::Enter);
		let (problem, sets, tab) = (self.pane.problem, tab.sets.get(), tab.downgrade());
		glib::spawn_future_local(async move {
			let out = cas.call(move |c| io.run(c, &node, &settings)).await;
			let (Some(v), Some(tab)) = (weak.upgrade().map(NotesView), tab.upgrade()) else {
				return;
			};
			if !tab.is_current(problem, &cas, sets) && !v.detached.get() {
				v.set_attributes(&e, &all);
				return;
			}
			let apply = |m: MathBox| all.iter().fold(m, |m, (name, value)| m.with_setting(name, value));
			v.change_box(&e, LABEL, Vec::new(), true, |m| match out {
				Some(Ok(o)) => apply(m).with_result(&o.display, &o.full, approx),
				_ => apply(m),
			});
		});
		true
	}

	/// The text with math boxes as their linear text (tests read it).
	pub fn text(&self) -> String {
		plain(&self.pieces(), false)
	}

	/// The results shown after the math boxes, as linear text (tests read them).
	pub fn results(&self) -> Vec<String> {
		self.anchors
			.borrow()
			.iter()
			.filter_map(|(_, a)| match a {
				Anchor::Math { result, .. } => {
					let w = result.last_child().filter(|_| result.is_visible())?;
					Some(match w.downcast_ref::<MathView>() {
						Some(m) => m.node().map(|n| nspire_math::to_linear(&n)).unwrap_or_default(),
						None => w
							.downcast_ref::<gtk::Label>()
							.map(|l| l.label().to_string())
							.unwrap_or_default(),
					})
				}
				Anchor::Chem { .. }
				| Anchor::Shape { .. }
				| Anchor::Slider { .. }
				| Anchor::Keep(_)
				| Anchor::Rest(_) => None,
			})
			.collect()
	}

	/// The math boxes in order (tests type into them).
	pub fn math_boxes(&self) -> Vec<MathEdit> {
		self.anchors
			.borrow()
			.iter()
			.filter(|(at, _)| !at.is_deleted())
			.filter_map(|(_, a)| match a {
				Anchor::Math { entry, .. } => Some(entry.clone()),
				Anchor::Chem { .. }
				| Anchor::Shape { .. }
				| Anchor::Slider { .. }
				| Anchor::Keep(_)
				| Anchor::Rest(_) => None,
			})
			.collect()
	}

	/// The pictures of the images shown (tests read their sizes).
	pub fn pictures(&self) -> Vec<gtk::Picture> {
		self.anchors
			.borrow()
			.iter()
			.flat_map(|(a, _)| a.widgets())
			.filter_map(|w| w.downcast::<gtk::Picture>().ok())
			.collect()
	}

	/// The underlying buffer (tests type and select through it).
	pub fn buffer(&self) -> gtk::TextBuffer {
		self.buffer.clone()
	}
}

/// An image file (PNG, JPEG, BMP) for a Notes page, made smaller when it passes the size TI's software stores.
pub fn load_image(path: &Path) -> Result<Image, String> {
	let texture = gdk::Texture::from_filename(path).map_err(|e| e.to_string())?;
	image_of(&texture).ok_or_else(|| "The image could not be read.".to_owned())
}

fn image_of(texture: &gdk::Texture) -> Option<Image> {
	let mut d = gdk::TextureDownloader::new(texture);
	d.set_format(gdk::MemoryFormat::R8g8b8a8);
	let (bytes, stride) = d.download_bytes();
	let (w, h) = (
		u32::try_from(texture.width()).unwrap_or(0),
		u32::try_from(texture.height()).unwrap_or(0),
	);
	let size = model::stored_image_size(w, h);
	if size == (w, h) {
		return model::image_on_white(w, h, stride, &bytes);
	}
	let row = i32::try_from(stride).ok()?;
	let full = Pixbuf::from_bytes(&bytes, Colorspace::Rgb, true, 8, texture.width(), texture.height(), row);
	let small = full.scale_simple(size.0 as i32, size.1 as i32, InterpType::Bilinear)?;
	let stride = usize::try_from(small.rowstride()).ok()?;
	model::image_on_white(size.0, size.1, stride, &small.read_pixel_bytes())
}

/// A chooser for images: files with one of the suffixes `kinds`.
pub(super) async fn choose_image(parent: &gtk::Window, kinds: &[&str]) -> Option<PathBuf> {
	let filter = gtk::FileFilter::new();
	filter.set_name(Some(&format!("Images (*.{})", kinds.join(", *."))));
	for s in kinds {
		filter.add_suffix(s);
	}
	let filters = gio::ListStore::new::<gtk::FileFilter>();
	filters.append(&filter);
	let dialog = gtk::FileDialog::builder()
		.title("Insert image")
		.modal(true)
		.filters(&filters)
		.default_filter(&filter)
		.build();
	dialog.open_future(Some(parent)).await.ok()?.path()
}

/// Insert ▸ Image...: the image goes into the active Notes page or behind the active Graphs or Geometry page.
pub async fn insert_image_dialog(tab: DocTab) {
	let Some(w) = tab.window() else { return };
	let Some(path) = choose_image(w.win.upcast_ref(), &["png", "jpg", "jpeg", "bmp"]).await else {
		return;
	};
	let image = gio::spawn_blocking(move || load_image(&path)).await;
	match image.unwrap_or_else(|_| Err("The image could not be read.".to_owned())) {
		Ok(image) => {
			if let Some(v) = tab.notes_view() {
				v.insert_image(image);
			} else if let Some(v) = tab.graphs_view() {
				v.insert_image(image);
			} else if let Some(v) = tab.geometry_view() {
				v.insert_image(image);
			} else if let Some(v) = tab.datastats_view() {
				v.insert_image(image);
			}
		}
		Err(msg) => dialogs::error(&w.win, &msg).await,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn storable_text_has_only_what_a_document_holds() {
		assert_eq!(storable("a\tb \u{F000}\n"), None);
		assert_eq!(storable("a\r\nb\rc\u{c}d\u{1}").as_deref(), Some("a\nb\ncd"));
	}

	#[test]
	fn a_copied_box_brings_its_result_as_text() {
		let node = |t: &str| nspire_math::parse(t).unwrap();
		let m = MathBox::from_text("x^2").with_result(&node("1/4"), &node("1/4"), false);
		assert_eq!(box_text("x^2", Some(&m)), "x^2 \u{25b8} 1/4");
		assert_eq!(
			box_text("x^2", Some(&m.clone().with_setting("symbol", "2"))),
			"x^2 = 1/4"
		);
		// Edited since, never evaluated, and Hide Output.
		assert_eq!(box_text("x^3", Some(&m)), "x^3");
		assert_eq!(box_text("x^2", Some(&MathBox::from_text("x^2"))), "x^2");
		assert_eq!(box_text("x^2", Some(&m.clone().with_setting("iomode", "3"))), "x^2");
	}

	#[test]
	fn a_photo_is_scaled_to_what_a_page_takes() {
		let red = vec![[200_u8, 0, 0, 255]; 4000 * 30].concat();
		let bytes = glib::Bytes::from_owned(red);
		let photo = gdk::MemoryTexture::new(4000, 30, gdk::MemoryFormat::R8g8b8a8, &bytes, 16_000);
		let image = image_of(photo.upcast_ref()).unwrap();
		assert_eq!((image.width, image.height), (845, 6));
		assert!(image.rgba.as_chunks::<4>().0.iter().all(|p| *p == [200, 0, 0, 255]));
	}

	#[test]
	fn foreign_image_sizes_are_capped() {
		assert_eq!(image_size(64, 48), (96, 72));
		assert_eq!(image_size(u32::MAX, u32::MAX), (1272, 1272));
		assert_eq!(image_size(u32::MAX, 1), (1830, 1));
		assert_eq!(image_size(0, 0), (1, 1));
	}
}
