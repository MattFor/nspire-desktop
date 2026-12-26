//! The text editors of a Lua page (`D2Editor`): GTK text views over the script's picture. The script's side holds the
//! text (`prelude.lua` of nspire-lua); what the user types goes there, and what the script sets comes here.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use nspire_math::edit::{Caret, Editor as Math, Elem};

use super::luaview::{UNIT, key_event};
use super::mathview::MathEdit;
use crate::lua::{Font, Text};

/// Characters that one editor shows and takes, and that all editors of a page show: GTK lays a line out as a whole.
const MAX_CHARS: usize = 1 << 14;
const MAX_PAGE: usize = 1 << 15;
/// The least time between two changes of the style sheet: each one restyles the window.
const RESTYLE: Duration = Duration::from_millis(250);
/// The least time between two sizes for `setSizeChangeListener`: each one lays the whole text out.
const RESIZE: Duration = Duration::from_millis(100);
/// Characters of a box that shows in 2D, and such boxes on a page. The others show as one line of text.
const MAX_MATH: usize = 256;
const MAX_BOXES: usize = 64;
/// Stands for the start and the end of a box that shows as text.
const EDGE: char = '\u{2009}';
/// Stands for a 2D box in the buffer, as GTK has it.
const ANCHOR: char = '\u{FFFC}';
/// Space beside the text.
const MARGIN: i32 = 3;
/// Hidden pixels that get no mark: a field of one line cuts the space around its letters.
const SLACK: f64 = 8.0;
/// A box is as high as its text, not as the theme's entries. The marks where text is hidden are TI's red triangles, 8 of
/// its pixels wide and 4 high.
const FIELDS: &str = "\
.lua-field .lua-math { min-height: 0; padding: 0 3px; border-width: 0; }
.lua-field undershoot { background: none; box-shadow: none; }
.lua-field.more-top undershoot.top { background: conic-gradient(from 135deg at 50% 0%, #f00 90deg, transparent 90deg) \
no-repeat 50% 1px / 12px 6px; }
.lua-field.more-bottom undershoot.bottom { background: conic-gradient(from 315deg at 50% 100%, #f00 90deg, \
transparent 90deg) no-repeat 50% calc(100% - 1px) / 12px 6px; }
.lua-field.more-left undershoot.left { background: conic-gradient(from 45deg at 0% 50%, #f00 90deg, transparent 90deg) \
no-repeat 1px 50% / 6px 12px; }
.lua-field.more-right undershoot.right { background: conic-gradient(from 225deg at 100% 50%, #f00 90deg, \
transparent 90deg) no-repeat calc(100% - 1px) 50% / 6px 12px; }
";
/// Steps that Undo keeps for one editor.
const MAX_UNDO: usize = 100;
/// Finds the caret in linear text.
const CARET: char = '\u{E000}';
/// TI's boxes in an expression, and the tag of each box's start.
const BOXES: [(&str, &str); 2] = [("\\0el {", "el"), ("\\0chem {", "chem")];

/// What goes to the script: an event and its arguments.
type Send = Box<dyn Fn(&'static str, Vec<String>)>;

/// TI's expression, the cursor and the start of the selection, as the script has them.
type Shown = (String, usize, usize);

/// The editors of one page.
pub struct Editors {
	over: glib::WeakRef<gtk::Overlay>,
	/// Knows whether the page has the keyboard.
	inside: gtk::EventControllerFocus,
	list: RefCell<BTreeMap<String, Rc<Editor>>>,
	/// The editor that has the keyboard whenever the page has it.
	focus: RefCell<Option<Weak<Editor>>>,
	css: gtk::CssProvider,
	text: Text,
	/// Names this page's editors in the style sheet.
	name: String,
	/// The style sheet is written anew soon, and when it was last.
	restyling: Cell<bool>,
	restyled: Cell<Option<Instant>>,
	/// Time that the script's texts took or will take outside its calls: sizes, and the drawing of new 2D boxes.
	owed: Cell<Duration>,
	send: Send,
}

struct Editor {
	id: String,
	page: Weak<Editors>,
	view: gtk::TextView,
	frame: gtk::ScrolledWindow,
	/// The 2D boxes, and the one with the caret.
	maths: RefCell<Vec<(gtk::TextChildAnchor, MathEdit)>>,
	inside: RefCell<Option<MathEdit>>,
	/// `setDisable2DinRT`.
	flat: Cell<bool>,
	/// [`Editor::mark`] runs soon.
	marking: Cell<bool>,
	/// It brings the caret into sight, which waits for the size of the field.
	to_caret: Cell<bool>,
	/// `setWordWrapWidth`: 0 is the width of the editor, less is no wrapping.
	wrap: Cell<i32>,
	at: Cell<(i32, i32)>,
	/// Nothing shows before the first `resize`, as TI has it.
	size: Cell<Option<(i32, i32)>>,
	visible: Cell<bool>,
	look: RefCell<Look>,
	/// The number of the script's last text.
	turn: RefCell<String>,
	/// `setReadOnly`, or the text is too long to show whole.
	read_only: Cell<bool>,
	cut: Cell<bool>,
	/// The script changes the text now, not the user.
	setting: Cell<bool>,
	filter: RefCell<Vec<String>>,
	/// `setSizeChangeListener`, and the size it heard last.
	watched: Cell<bool>,
	optimal: Cell<(i32, i32)>,
	/// The size is measured soon, and when it was last.
	sizing: Cell<bool>,
	sized: Cell<Option<Instant>>,
	/// What the user did since the script's last text. GTK's own Undo cannot bring a 2D box back.
	now: RefCell<Shown>,
	past: RefCell<Vec<Shown>>,
	future: RefCell<Vec<Shown>>,
	/// The last change was a letter: the next one joins it.
	typing: Cell<bool>,
}

struct Look {
	border: i32,
	border_colour: u32,
	colour: u32,
	background: u32,
	size: f64,
	serif: bool,
	style: String,
}

impl Look {
	/// The ground of a box: the background with a tenth of the text's colour.
	fn tint(&self) -> String {
		let mix = |shift: u32| {
			let part = |colour: u32| colour >> shift & 0xFF;
			(part(self.background) * 9 + part(self.colour)) / 10
		};
		format!("#{:02x}{:02x}{:02x}", mix(16), mix(8), mix(0))
	}
}

impl Drop for Editors {
	fn drop(&mut self) {
		if let Some(d) = gdk::Display::default() {
			gtk::style_context_remove_provider_for_display(&d, &self.css);
		}
	}
}

impl Editors {
	/// Editors over the main child of `over`.
	pub fn new(over: &gtk::Overlay, handheld: bool, send: Send) -> Rc<Editors> {
		let css = gtk::CssProvider::new();
		if let Some(d) = gdk::Display::default() {
			// The page is paper in every theme.
			gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
		}
		let inside = gtk::EventControllerFocus::new();
		over.add_controller(inside.clone());
		let page = Rc::new(Editors {
			over: over.downgrade(),
			inside,
			list: RefCell::default(),
			focus: RefCell::default(),
			css,
			text: Text::new(handheld),
			name: format!("lua-{}", glib::uuid_string_random()),
			restyling: Cell::default(),
			restyled: Cell::default(),
			owed: Cell::default(),
			send,
		});
		let weak = Rc::downgrade(&page);
		over.connect_get_child_position(move |_, child| {
			let page = weak.upgrade()?;
			let list = page.list.borrow();
			let e = list.values().find(|e| e.frame.upcast_ref::<gtk::Widget>() == child)?;
			let ours = |v: i32| (f64::from(v) * UNIT).round() as i32;
			let ((x, y), (w, h)) = (e.at.get(), e.size.get()?);
			Some(gdk::Rectangle::new(ours(x), ours(y), ours(w), ours(h)))
		});
		page
	}

	/// Takes all editors away.
	pub fn clear(&self) {
		let list = std::mem::take(&mut *self.list.borrow_mut());
		if let Some(over) = self.over.upgrade() {
			for e in list.values() {
				over.remove_overlay(&e.frame);
			}
		}
	}

	/// Characters in all editors.
	fn shown(&self) -> usize {
		let list = self.list.borrow();
		list.values().map(|e| e.view.buffer().char_count() as usize).sum()
	}

	fn boxes(&self) -> usize {
		self.list.borrow().values().map(|e| e.maths.borrow().len()).sum()
	}

	/// Time that the script's last texts take beside that of the calls themselves.
	pub fn owed(&self) -> Duration {
		self.owed.take()
	}

	/// Whether the page or one of its editors has the keyboard.
	pub fn have_focus(&self) -> bool {
		self.inside.contains_focus()
	}

	/// The page got the keyboard: it goes to the editor that the script gave it to, if there is one.
	pub fn focus_in(&self) -> bool {
		let editor = self.focus.borrow().as_ref().and_then(Weak::upgrade);
		let some = editor.is_some();
		if let Some(e) = editor {
			glib::idle_add_local_once(move || e.grab());
		}
		some
	}

	/// Undo, or Redo with `again`, of what the user did in the editor with the keyboard; `false`: nothing there.
	pub fn step(&self, again: bool) -> bool {
		let editor = self.focus.borrow().as_ref().and_then(Weak::upgrade);
		editor.is_some_and(|e| e.step(again))
	}

	/// The keyboard is the page's own again.
	pub fn focus_out(&self) {
		self.focus.take();
	}

	/// `call ed ID WHAT …` of `nspire_lua::protocol`.
	pub fn call(self: &Rc<Self>, id: &str, what: &str, args: &[&str]) {
		let Some(over) = self.over.upgrade() else { return };
		// The id becomes part of the style sheet.
		if what == "new" && id.parse::<u32>().is_ok() {
			let e = Editor::new(self, id);
			over.add_overlay(&e.frame);
			self.list.borrow_mut().insert(id.to_owned(), e);
			return self.restyle();
		}
		let Some(e) = self.list.borrow().get(id).cloned() else {
			return;
		};
		let number = |i: usize| args.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
		let whole = |i: usize| number(i) as i32;
		let on = args.first() == Some(&"1");
		let mut look = e.look.borrow_mut();
		match what {
			"move" => e.at.set((whole(0), whole(1))),
			"resize" => e.size.set(Some((whole(0), whole(1)))),
			"visible" => e.visible.set(on),
			"text" => {
				drop(look);
				return e.set_text(args);
			}
			"focus" => {
				drop(look);
				return self.set_focus(&over, &e, on);
			}
			"readonly" => {
				e.read_only.set(on);
				return e.unlock();
			}
			"selectable" => {
				e.view.set_focusable(on);
				for (_, m) in &*e.maths.borrow() {
					m.set_focusable(on);
				}
				return e.frame.set_can_target(on);
			}
			"flat" => return e.flat.set(on),
			"wrap" => {
				let mode = if number(0) < 0.0 {
					gtk::WrapMode::None
				} else {
					gtk::WrapMode::WordChar
				};
				e.view.set_wrap_mode(mode);
				e.wrap.set(whole(0));
				drop(look);
				e.set_margin();
				return e.tell_size();
			}
			"filter" => {
				*e.filter.borrow_mut() = args.iter().map(|&s| s.to_owned()).collect();
				return;
			}
			"watch" => {
				e.watched.set(on);
				e.optimal.take();
				drop(look);
				return e.tell_size();
			}
			"pass" => {
				drop(look);
				return e.act(args);
			}
			"border" => look.border = whole(0),
			"bordercolor" => look.border_colour = whole(0) as u32,
			"color" => look.colour = whole(0) as u32,
			"background" => look.background = whole(0) as u32,
			"size" => look.size = number(0),
			"font" => {
				look.serif = args.first() == Some(&"serif");
				look.style = args.get(1).map(|&s| s.to_owned()).unwrap_or_default();
			}
			_ => return,
		}
		drop(look);
		match what {
			"move" | "visible" => {}
			"resize" => {
				e.set_margin();
				e.tell_size();
			}
			_ => {
				self.restyle();
				e.set_margin();
				return e.tell_size();
			}
		}
		e.frame.set_visible(e.visible.get() && e.size.get().is_some());
		over.queue_allocate();
	}

	fn set_focus(&self, over: &gtk::Overlay, e: &Rc<Editor>, on: bool) {
		*self.focus.borrow_mut() = on.then(|| Rc::downgrade(e));
		// The keyboard stays where the user has it when that is not this page.
		if !self.have_focus() {
			return;
		}
		if on {
			e.grab();
		} else if e.has_keyboard()
			&& let Some(page) = over.child()
		{
			page.grab_focus();
		}
	}

	/// Writes the style sheet once for all that a script changes in one go.
	fn restyle(self: &Rc<Self>) {
		if self.restyling.replace(true) {
			return;
		}
		let weak = Rc::downgrade(self);
		let wait = self
			.restyled
			.get()
			.map_or(Duration::ZERO, |t| RESTYLE.saturating_sub(t.elapsed()));
		glib::timeout_add_local_once(wait, move || {
			if let Some(page) = weak.upgrade() {
				page.restyling.set(false);
				page.restyled.set(Some(Instant::now()));
				page.css.load_from_string(&page.style_sheet());
			}
		});
	}

	fn style_sheet(&self) -> String {
		let mut css = FIELDS.to_owned();
		for (id, e) in &*self.list.borrow() {
			let (l, name) = (e.look.borrow(), format!("#{}-{id}", self.name));
			let weight = if l.style.contains('b') { "bold" } else { "normal" };
			let slant = if l.style.contains('i') { "italic" } else { "normal" };
			let size = self.text.size(&Font::new(l.serif, &l.style, l.size)) * UNIT;
			css += &format!(
				"{name} {{ background: #{:06x}; border: {}px solid #{:06x}; }}\n\
				 {name} textview, {name} textview text {{ background: #{:06x}; color: #{:06x}; caret-color: #{:06x}; \
				 font: {slant} {weight} {}px {}; }}\n\
				 {name} textview.in-box, {name} textview.in-box text {{ caret-color: transparent; }}\n\
				 {name} textview .lua-math {{ background: {}; color: #{:06x}; margin-bottom: {}px; }}\n",
				l.background,
				(f64::from(l.border) * UNIT).round(),
				l.border_colour,
				l.background,
				l.colour,
				l.colour,
				size,
				if l.serif { "Serif" } else { "Sans" },
				l.tint(),
				l.colour,
				// The descent of a line and the space below it.
				-(size * 0.24 + 2.0).round(),
			);
			if let Some(tag) = e.view.buffer().tag_table().lookup("box") {
				tag.set_background(Some(&l.tint()));
			}
		}
		css
	}
}

impl Editor {
	fn new(page: &Rc<Editors>, id: &str) -> Rc<Editor> {
		let view = gtk::TextView::builder()
			.wrap_mode(gtk::WrapMode::WordChar)
			.accepts_tab(false)
			.left_margin(MARGIN)
			.right_margin(MARGIN)
			.build();
		view.update_property(&[gtk::accessible::Property::Label("Text editor")]);
		view.buffer().set_enable_undo(false);
		let table = view.buffer().tag_table();
		for name in ["box", "el", "chem", "close"] {
			table.add(&gtk::TextTag::new(Some(name)));
		}
		let frame = gtk::ScrolledWindow::builder()
			.child(&view)
			.hscrollbar_policy(gtk::PolicyType::External)
			.vscrollbar_policy(gtk::PolicyType::External)
			.visible(false)
			.build();
		frame.set_widget_name(&format!("{}-{id}", page.name));
		frame.add_css_class("lua-field");
		let e = Rc::new(Editor {
			id: id.to_owned(),
			page: Rc::downgrade(page),
			view,
			frame,
			maths: RefCell::default(),
			inside: RefCell::default(),
			flat: Cell::default(),
			marking: Cell::default(),
			to_caret: Cell::default(),
			wrap: Cell::default(),
			at: Cell::default(),
			size: Cell::default(),
			visible: Cell::new(true),
			look: RefCell::new(Look {
				border: 0,
				border_colour: 0,
				colour: 0,
				background: 0xFF_FFFF,
				size: 12.0,
				serif: false,
				style: String::new(),
			}),
			turn: RefCell::new("0".into()),
			read_only: Cell::default(),
			cut: Cell::default(),
			setting: Cell::default(),
			filter: RefCell::default(),
			watched: Cell::default(),
			optimal: Cell::default(),
			sizing: Cell::default(),
			sized: Cell::default(),
			now: RefCell::new((String::new(), 1, 1)),
			past: RefCell::default(),
			future: RefCell::default(),
			typing: Cell::default(),
		});
		e.connect();
		e
	}

	fn connect(self: &Rc<Self>) {
		let b = self.view.buffer();
		let weak = Rc::downgrade(self);
		b.connect_insert_text(move |b, _, new| {
			let user = weak.upgrade().is_some_and(|e| !e.setting.get());
			if user && b.char_count() as usize + new.chars().count() > MAX_CHARS {
				b.stop_signal_emission_by_name("insert-text");
			}
		});
		let weak = Rc::downgrade(self);
		b.connect_changed(move |_| {
			if let Some(e) = weak.upgrade() {
				e.tell_text();
				e.tell_size();
			}
		});
		let weak = Rc::downgrade(self);
		b.connect_mark_set(move |b, _, m| {
			if let Some(e) = weak
				.upgrade()
				.filter(|_| *m == b.get_insert() || *m == b.selection_bound())
			{
				e.tell_text();
			}
		});
		let keys = gtk::EventControllerKey::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(self);
		keys.connect_key_pressed(move |_, key, _, mods| {
			let Some(e) = weak.upgrade() else {
				return glib::Propagation::Proceed;
			};
			// The window's Undo has these keys only while the document has a step.
			if mods.contains(gdk::ModifierType::CONTROL_MASK)
				&& matches!(key, gdk::Key::z | gdk::Key::y)
				&& e.step(key == gdk::Key::y)
			{
				return glib::Propagation::Stop;
			}
			let Some((name, args)) = key_event(key, mods, [true; 3]) else {
				return glib::Propagation::Proceed;
			};
			if e.filtered(name, &args) || e.key(key, mods) {
				return glib::Propagation::Stop;
			}
			// What a text has no use for goes to the script.
			if matches!(name, "tabKey" | "backtabKey" | "escapeKey" | "help") {
				e.send(name, args);
				return glib::Propagation::Stop;
			}
			glib::Propagation::Proceed
		});
		self.view.add_controller(keys);
		let click = gtk::GestureClick::new();
		click.set_propagation_phase(gtk::PropagationPhase::Capture);
		let weak = Rc::downgrade(self);
		click.connect_pressed(move |g, _, x, y| {
			if weak.upgrade().is_some_and(|e| e.pointer("mouseDown", x, y)) {
				g.set_state(gtk::EventSequenceState::Claimed);
			}
		});
		let weak = Rc::downgrade(self);
		click.connect_released(move |_, _, x, y| {
			if let Some(e) = weak.upgrade() {
				e.pointer("mouseUp", x, y);
			}
		});
		self.view.add_controller(click);
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(self);
		focus.connect_enter(move |_| {
			let Some(e) = weak.upgrade() else { return };
			if let Some(p) = e.page.upgrade() {
				*p.focus.borrow_mut() = Some(Rc::downgrade(&e));
			}
			e.send("edfocus", vec![e.id.clone(), "1".into()]);
		});
		let weak = Rc::downgrade(self);
		focus.connect_leave(move |_| {
			if let Some(e) = weak.upgrade() {
				e.send("edfocus", vec![e.id.clone(), "0".into()]);
			}
		});
		self.view.add_controller(focus);
		let weak = Rc::downgrade(self);
		self.view.connect_has_focus_notify(move |v| {
			if let Some(e) = weak.upgrade().filter(|_| v.has_focus()) {
				v.remove_css_class("in-box");
				if e.inside.take().is_some() {
					e.tell_text();
				}
			}
		});
		for a in [self.frame.vadjustment(), self.frame.hadjustment()] {
			let weak = Rc::downgrade(self);
			// GTK tells this while it lays the page out, where a change of style leaves it with one that is gone.
			let mark = move |_: &gtk::Adjustment| {
				if weak.upgrade().is_some_and(|e| !e.marking.replace(true)) {
					let weak = weak.clone();
					glib::idle_add_local_once(move || {
						if let Some(e) = weak.upgrade() {
							e.marking.set(false);
							e.mark();
						}
					});
				}
			};
			a.connect_changed(mark.clone());
			a.connect_value_changed(mark);
		}
		// GTK copies no box, so a text with one goes to the clipboard as plain text.
		for (name, cut) in [("copy-clipboard", false), ("cut-clipboard", true)] {
			let weak = Rc::downgrade(self);
			self.view.connect_local(name, false, move |_| {
				if let Some(e) = weak.upgrade()
					&& let Some(text) = e.selected_boxes()
				{
					e.view.stop_signal_emission_by_name(name);
					e.view.clipboard().set_text(&text);
					if cut {
						e.view.buffer().delete_selection(true, e.view.is_editable());
					}
				}
				None
			});
		}
	}

	/// The size inside the border, once the script has set one.
	fn inner(&self) -> Option<(i32, i32)> {
		let ours = |v: i32| (f64::from(v) * UNIT).round() as i32;
		let border = 2 * ours(self.look.borrow().border);
		let (w, h) = self.size.get()?;
		Some((ours(w) - border, ours(h) - border))
	}

	/// The width of the text's lines with `wrap` of `setWordWrapWidth`, once the script has set a size.
	fn room(&self, wrap: i32) -> Option<i32> {
		let whole = self.inner()?.0 - 2 * MARGIN;
		let wrap = (f64::from(wrap) * UNIT).round() as i32;
		Some(if wrap > 0 { whole.min(wrap) } else { whole }.max(1))
	}

	fn set_margin(&self) {
		if let Some((all, lines)) = self.room(0).zip(self.room(self.wrap.get())) {
			self.view.set_right_margin(MARGIN + all - lines);
		}
	}

	/// Marks the sides where text is hidden.
	fn mark(&self) {
		let show = |side: &str, on: bool| {
			if on == self.frame.has_css_class(side) {
				return;
			}
			if on {
				self.frame.add_css_class(side);
			} else {
				self.frame.remove_css_class(side);
			}
			// GTK 4.24 does not see that a mark has changed.
			self.frame.queue_draw();
		};
		let Some((width, height)) = self.inner() else {
			return;
		};
		if self.view.height() > 0 && self.to_caret.take() {
			self.view.scroll_mark_onscreen(&self.view.buffer().get_insert());
		}
		for (a, page, before, after) in [
			(self.frame.vadjustment(), height, "more-top", "more-bottom"),
			(self.frame.hadjustment(), width, "more-left", "more-right"),
		] {
			// While GTK scrolls it does not see that the field has grown, and leaves room below the text's end.
			let end = a.upper() - f64::from(page);
			if a.value() > end {
				a.set_value(end);
			}
			show(before, a.value() > SLACK);
			show(after, end - a.value() > SLACK);
		}
	}

	/// The selected text when it holds a 2D box.
	fn selected_boxes(&self) -> Option<String> {
		let b = self.view.buffer();
		let (start, end) = b.selection_bounds()?;
		let mut any = false;
		let text = (start.offset()..end.offset())
			.map(|i| {
				let at = b.iter_at_offset(i);
				self.math_at(&at).map_or(at.char().to_string(), |m| {
					any = true;
					m.text()
				})
			})
			.collect();
		any.then_some(text)
	}

	/// The box that starts at `at`.
	fn math_at(&self, at: &gtk::TextIter) -> Option<MathEdit> {
		let anchor = at.child_anchor()?;
		let maths = self.maths.borrow();
		maths.iter().find(|(a, _)| *a == anchor).map(|(_, m)| m.clone())
	}

	/// Where `math` stands in the text.
	fn place_of(&self, math: &MathEdit) -> Option<gtk::TextIter> {
		let maths = self.maths.borrow();
		let (anchor, _) = maths.iter().find(|(a, m)| m == math && !a.is_deleted())?;
		Some(self.view.buffer().iter_at_child_anchor(anchor))
	}

	/// The box with the caret, and its place.
	fn inside(&self) -> Option<(MathEdit, gtk::TextIter)> {
		let math = self.inside.borrow().clone()?;
		let at = self.place_of(&math)?;
		Some((math, at))
	}

	fn has_keyboard(&self) -> bool {
		self.view.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN)
	}

	/// The keyboard goes to where the caret is.
	fn grab(&self) {
		match self.inside() {
			Some((math, _)) => math.grab_focus(),
			None => self.view.grab_focus(),
		};
	}

	/// The user may type, unless the script or a cut text forbids it.
	fn unlock(&self) {
		let on = !self.read_only.get() && !self.cut.get();
		self.view.set_editable(on);
		for (_, m) in &*self.maths.borrow() {
			m.set_editable(on);
		}
	}

	/// Puts a 2D box at `at`.
	fn insert_math(self: &Rc<Self>, at: &mut gtk::TextIter, text: &str) {
		let anchor = self.view.buffer().create_child_anchor(at);
		let math = MathEdit::new();
		math.set_text(text);
		math.set_focusable(self.view.is_focusable());
		math.add_css_class("lua-math");
		math.update_property(&[gtk::accessible::Property::Label("Math Box")]);
		let weak = Rc::downgrade(self);
		math.connect_changed(move |_| {
			if let Some(e) = weak.upgrade() {
				e.tell_text();
				e.tell_size();
			}
		});
		let focus = gtk::EventControllerFocus::new();
		let weak = Rc::downgrade(self);
		focus.connect_enter(move |f| {
			if let Some((e, m)) = weak.upgrade().zip(f.widget().and_downcast()) {
				e.view.add_css_class("in-box");
				*e.inside.borrow_mut() = Some(m);
				e.tell_later();
			}
		});
		math.add_controller(focus);
		self.view.add_child_at_anchor(&math, &anchor);
		self.maths.borrow_mut().push((anchor, math));
	}

	/// The caret's new place, once the box has moved it.
	fn tell_later(self: &Rc<Self>) {
		let weak = Rc::downgrade(self);
		glib::idle_add_local_once(move || {
			if let Some(e) = weak.upgrade() {
				e.tell_text();
			}
		});
	}

	/// What a key does with the 2D boxes: an arrow goes into one and out of it, Tab goes from field to field, Enter
	/// goes on behind the box, and Backspace takes an empty box away. `false`: the key does what it always does.
	fn key(self: &Rc<Self>, key: gdk::Key, mods: gdk::ModifierType) -> bool {
		use gdk::Key;
		let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK;
		let (b, alone) = (self.view.buffer(), !mods.intersects(held));
		let Some((math, mut at)) = self.inside() else {
			if !alone || b.has_selection() || self.maths.borrow().is_empty() {
				return false;
			}
			let mut at = b.iter_at_mark(&b.get_insert());
			let back = matches!(key, Key::Left | Key::KP_Left);
			let near = match key {
				Key::Left | Key::KP_Left => at.backward_char(),
				Key::Right | Key::KP_Right => true,
				_ => false,
			};
			let Some(m) = self.math_at(&at).filter(|m| near && m.is_focusable()) else {
				return false;
			};
			m.edit(if back { Math::end } else { Math::home });
			return m.grab_focus();
		};
		let mut moved = math.editor();
		let stays = match key {
			Key::Tab | Key::KP_Tab | Key::ISO_Left_Tab => {
				let back = key == Key::ISO_Left_Tab || mods.contains(gdk::ModifierType::SHIFT_MASK);
				let more = math.edit(|e| e.tab(back));
				self.tell_later();
				return more;
			}
			Key::BackSpace if alone && math.is_editable() && math.is_empty() => {
				let mut end = at;
				end.forward_char();
				b.place_cursor(&at);
				self.view.grab_focus();
				b.delete(&mut at, &mut end);
				return true;
			}
			Key::Return | Key::KP_Enter if alone => false,
			Key::Left | Key::KP_Left if alone => moved.left(false),
			Key::Right | Key::KP_Right if alone => moved.right(false),
			Key::Up | Key::KP_Up if alone => moved.vertical(true),
			Key::Down | Key::KP_Down if alone => moved.vertical(false),
			_ => true,
		};
		if stays {
			self.tell_later();
			return false;
		}
		match key {
			Key::Left | Key::KP_Left => {}
			Key::Up | Key::KP_Up => _ = self.view.backward_display_line(&mut at),
			Key::Down | Key::KP_Down => _ = self.view.forward_display_line(&mut at),
			_ => _ = at.forward_char(),
		}
		b.place_cursor(&at);
		self.view.grab_focus();
		if matches!(key, Key::Return | Key::KP_Enter) {
			b.insert_interactive_at_cursor("\n", self.view.is_editable());
		}
		true
	}

	fn send(&self, name: &'static str, args: Vec<String>) {
		if let Some(p) = self.page.upgrade() {
			(p.send)(name, args);
		}
	}

	/// Asks the script's filter about an event; `false` when it has none for it.
	fn filtered(&self, name: &str, args: &[String]) -> bool {
		let has = |n: &str| self.filter.borrow().iter().any(|f| f == n);
		let (name, args) = match (name, args) {
			(n, args) if has(n) => (n, args),
			("returnKey", _) if has("enterKey") => ("enterKey", args),
			("enterKey", _) if has("returnKey") => ("returnKey", args),
			("arrowKey", [way]) => {
				let own = match way.as_str() {
					"up" => "arrowUp",
					"down" => "arrowDown",
					"left" => "arrowLeft",
					_ => "arrowRight",
				};
				if !has(own) {
					return false;
				}
				(own, &[][..])
			}
			_ => return false,
		};
		let event = [self.id.clone(), name.to_owned()];
		self.send("edkey", event.into_iter().chain(args.iter().cloned()).collect());
		true
	}

	/// The pointer at (x, y) of this view, for a filter: in the page's pixels, as in the script's other events.
	fn pointer(&self, name: &str, x: f64, y: f64) -> bool {
		let (left, top) = self.at.get();
		let at = |v: f64, from: i32| ((v / UNIT).floor() as i32 + from).to_string();
		self.filtered(name, &[at(x, left), at(y, top)])
	}

	/// An event that the filter let pass: `NAME ARGS…`.
	fn act(self: &Rc<Self>, event: &[&str]) {
		use gdk::Key;
		let press = match event {
			["returnKey" | "enterKey"] => Some(Key::Return),
			["backspaceKey"] => Some(Key::BackSpace),
			["deleteKey" | "clearKey"] => Some(Key::Delete),
			["arrowKey", "left"] | ["arrowLeft"] => Some(Key::Left),
			["arrowKey", "right"] | ["arrowRight"] => Some(Key::Right),
			["arrowKey", "up"] | ["arrowUp"] => Some(Key::Up),
			["arrowKey", "down"] | ["arrowDown"] => Some(Key::Down),
			["tabKey"] => Some(Key::Tab),
			["backtabKey"] => Some(Key::ISO_Left_Tab),
			_ => None,
		};
		if press.is_some_and(|key| self.key(key, gdk::ModifierType::empty())) {
			return;
		}
		if let Some((math, _)) = self.inside() {
			let ctrl = |key| Some((key, gdk::ModifierType::CONTROL_MASK));
			let press = match event {
				["charIn", text] => {
					if math.is_editable() {
						math.put(|e| text.chars().for_each(|c| e.type_char(c)));
					}
					return;
				}
				["cut"] => ctrl(Key::x),
				["copy"] => ctrl(Key::c),
				["paste"] => ctrl(Key::v),
				["tabKey" | "backtabKey"] => None,
				_ => press.map(|key| (key, gdk::ModifierType::empty())),
			};
			if let Some((key, mods)) = press {
				math.key(key, mods);
				return self.tell_later();
			}
		}
		let (v, b, editable) = (&self.view, self.view.buffer(), self.view.is_editable());
		let step = |step, count| v.emit_move_cursor(step, count, false);
		let (sideways, lines) = (gtk::MovementStep::VisualPositions, gtk::MovementStep::DisplayLines);
		let insert = |text: &str| {
			b.begin_user_action();
			b.delete_selection(true, editable);
			b.insert_interactive_at_cursor(text, editable);
			b.end_user_action();
		};
		match event {
			["charIn", text] => insert(text),
			["returnKey" | "enterKey"] => insert("\n"),
			["backspaceKey"] => v.emit_backspace(),
			["deleteKey" | "clearKey"] => v.emit_delete_from_cursor(gtk::DeleteType::Chars, 1),
			["arrowKey", "left"] | ["arrowLeft"] => step(sideways, -1),
			["arrowKey", "right"] | ["arrowRight"] => step(sideways, 1),
			["arrowKey", "up"] | ["arrowUp"] => step(lines, -1),
			["arrowKey", "down"] | ["arrowDown"] => step(lines, 1),
			["cut"] => v.emit_cut_clipboard(),
			["copy"] => v.emit_copy_clipboard(),
			["paste"] => v.emit_paste_clipboard(),
			["mouseDown", x, y] => {
				let (left, top) = self.at.get();
				let at = |v: &str, from: i32| (f64::from(v.parse::<i32>().unwrap_or(0) - from) * UNIT) as i32;
				let (x, y) = v.window_to_buffer_coords(gtk::TextWindowType::Widget, at(x, left), at(y, top));
				if let Some(i) = v.iter_at_location(x, y) {
					if let Some(m) = self.math_at(&i) {
						m.grab_focus();
						return;
					}
					b.place_cursor(&i);
				}
				v.grab_focus();
			}
			["tabKey"] => self.send("tabKey", Vec::new()),
			["backtabKey"] => self.send("backtabKey", Vec::new()),
			["escapeKey"] => self.send("escapeKey", Vec::new()),
			["help"] => self.send("help", Vec::new()),
			_ => {}
		}
	}

	/// `text TURN TEXT CURSOR FROM` from the script.
	fn set_text(self: &Rc<Self>, args: &[&str]) {
		let [turn, text, places @ ..] = args else { return };
		*self.turn.borrow_mut() = (*turn).to_owned();
		let wanted = |i: usize| places.get(i).and_then(|p| p.parse().ok()).unwrap_or(usize::MAX);
		self.show(text, wanted(0), wanted(1));
		self.past.take();
		self.future.take();
		self.typing.set(false);
		*self.now.borrow_mut() = self.shown();
	}

	/// Undo, or Redo with `again`, of one step; `false` when there is none.
	fn step(self: &Rc<Self>, again: bool) -> bool {
		let (from, to) = if again {
			(&self.future, &self.past)
		} else {
			(&self.past, &self.future)
		};
		if !self.view.is_editable() {
			return false;
		}
		let Some((text, cursor, start)) = from.borrow_mut().pop() else {
			return false;
		};
		self.show(&text, cursor, start);
		let now = self.shown();
		to.borrow_mut().push(self.now.replace(now.clone()));
		self.typing.set(false);
		self.tell(now);
		true
	}

	fn show(self: &Rc<Self>, text: &str, cursor: usize, from: usize) {
		let start = Instant::now();
		self.setting.set(true);
		let had = self.has_keyboard();
		if had {
			// The box that has it goes.
			self.view.grab_focus();
		}
		self.inside.take();
		self.maths.take();
		let b = self.view.buffer();
		b.set_text("");
		let others = self.page.upgrade().map_or(0, |p| p.shown());
		let room = MAX_PAGE.saturating_sub(others).min(MAX_CHARS);
		let short = text.char_indices().nth(room).map_or(text, |(end, _)| &text[..end]);
		self.cut.set(short.len() < text.len());
		let mut boxes = MAX_BOXES.saturating_sub(self.page.upgrade().map_or(0, |p| p.boxes()));
		for piece in pieces(short) {
			let start = b.end_iter().offset();
			match piece {
				Piece::Text(t) => b.insert(&mut b.end_iter(), &t),
				Piece::Box("el", t) if boxes > 0 && !self.flat.get() && t.chars().count() <= MAX_MATH => {
					boxes -= 1;
					self.insert_math(&mut b.end_iter(), &t);
				}
				Piece::Box(tag, t) => {
					b.insert_with_tags_by_name(&mut b.end_iter(), &EDGE.to_string(), &[tag]);
					b.insert(&mut b.end_iter(), &t);
					b.insert_with_tags_by_name(&mut b.end_iter(), &EDGE.to_string(), &["close"]);
					b.apply_tag_by_name("box", &b.iter_at_offset(start), &b.end_iter());
				}
			}
		}
		self.unlock();
		let (_, starts) = self.expression();
		let place = |wanted: usize| {
			let at = starts.iter().position(|s| s + 1 >= wanted).unwrap_or(starts.len());
			b.iter_at_offset(i32::try_from(at).unwrap_or(i32::MAX))
		};
		b.select_range(&place(cursor), &place(from));
		// A place in a box: the text's caret stands behind it now.
		let mut before = place(cursor);
		if before.backward_char()
			&& let Some(m) = self.math_at(&before)
			&& let Some(open) = usize::try_from(before.offset()).ok().and_then(|i| starts.get(i))
			&& let Some(n) = cursor.checked_sub(open + 1 + BOXES[0].0.len())
			&& n <= escaped(&m.template_text())
		{
			let to = from.checked_sub(open + 1 + BOXES[0].0.len());
			m.edit(|e| {
				let caret = caret_at(e, n);
				match to.filter(|to| *to != n) {
					Some(to) => e.select(&caret_at(e, to), &caret),
					None => e.set_caret(caret),
				}
			});
			*self.inside.borrow_mut() = Some(m);
		}
		if had {
			self.grab();
		}
		// Without a size yet, each caret is out of sight: `mark` does it then.
		self.to_caret.set(self.view.height() == 0);
		if !self.to_caret.get() {
			self.view.scroll_mark_onscreen(&b.get_insert());
		}
		// Lays the line out now, in the time that the script has.
		self.view.iter_location(&b.iter_at_mark(&b.get_insert()));
		if let Some(p) = self.page.upgrade().filter(|_| !self.maths.borrow().is_empty()) {
			p.owed.set(p.owed.get() + start.elapsed() * 2);
		}
		self.setting.set(false);
		self.tell_size();
	}

	/// The user changed the text or moved the cursor.
	fn tell_text(&self) {
		if self.setting.get() {
			return;
		}
		let new = self.shown();
		let old = self.now.replace(new.clone());
		if old.0 != new.0 {
			let letter = typed_letter(&old, &new);
			let joins = self.typing.replace(letter) && letter;
			if !joins {
				let mut past = self.past.borrow_mut();
				if past.len() == MAX_UNDO {
					past.remove(0);
				}
				past.push(old);
			}
			self.future.take();
		} else if old != new {
			self.typing.set(false);
		}
		self.tell(new);
	}

	fn tell(&self, (text, cursor, from): Shown) {
		let turn = self.turn.borrow().clone();
		self.send(
			"edtext",
			vec![self.id.clone(), turn, text, cursor.to_string(), from.to_string()],
		);
	}

	fn shown(&self) -> Shown {
		let b = self.view.buffer();
		let (text, starts) = self.expression();
		let at = |i: gtk::TextIter| {
			let offset = usize::try_from(i.offset()).unwrap_or(0);
			starts.get(offset).copied().unwrap_or(0) + 1
		};
		let (cursor, from) = match self.inside() {
			Some((math, place)) => {
				let (e, start) = (math.editor(), at(place) + BOXES[0].0.len());
				let caret = e.caret().clone();
				let other = (e.selection()).map_or(caret.pos, |(a, b)| if a == caret.pos { b } else { a });
				let place = |pos| {
					let path = caret.path.clone();
					start + offset(&e, Caret { path, pos }).min(escaped(&math.template_text()))
				};
				(place(caret.pos), place(other))
			}
			None => (
				at(b.iter_at_mark(&b.get_insert())),
				at(b.iter_at_mark(&b.selection_bound())),
			),
		};
		(text, cursor, from)
	}

	/// The text as TI's expression, and for each place in the buffer the number of characters before it there.
	fn expression(&self) -> (String, Vec<usize>) {
		let b = self.view.buffer();
		let edges = ["el", "chem", "close"].map(|name| b.tag_table().lookup(name));
		let marks: Vec<Mark> = (b.slice(&b.start_iter(), &b.end_iter(), true).chars())
			.enumerate()
			.map(|(i, c)| {
				if c != EDGE && c != ANCHOR {
					return Mark::Char(c);
				}
				let i = b.iter_at_offset(i32::try_from(i).unwrap_or(i32::MAX));
				if c == ANCHOR {
					// The user can paste the character alone.
					return self
						.math_at(&i)
						.map_or(Mark::Nothing, |m| Mark::Math(m.template_text()));
				}
				match edges.iter().position(|t| t.as_ref().is_some_and(|t| i.has_tag(t))) {
					Some(2) => Mark::Close,
					Some(n) => Mark::Open(BOXES[n].0),
					None => Mark::Char(c),
				}
			})
			.collect();
		spell(&marks)
	}

	/// The size that shows the whole text, for `setSizeChangeListener`, once the style is in place.
	fn tell_size(&self) {
		if !self.watched.get() || self.sizing.replace(true) {
			return;
		}
		let (id, page) = (self.id.clone(), self.page.clone());
		let last = self.sized.get();
		let wait = last.map_or(Duration::ZERO, |t| RESIZE.saturating_sub(t.elapsed()));
		glib::timeout_add_local_once(wait, move || {
			let Some(e) = page.upgrade().and_then(|p| p.list.borrow().get(&id).cloned()) else {
				return;
			};
			e.sizing.set(false);
			e.sized.set(Some(Instant::now()));
			let b = e.view.buffer();
			let text = b.slice(&b.start_iter(), &b.end_iter(), true);
			let layout = e.view.create_pango_layout(Some(&text));
			let shapes = pango::AttrList::new();
			for (byte, m) in (text.match_indices(ANCHOR))
				.zip(e.maths_in_order())
				.map(|((i, _), m)| (i, m))
			{
				let (_, size) = m.preferred_size();
				let unit = pango::SCALE;
				let r = pango::Rectangle::new(0, -size.height() * unit, size.width() * unit, size.height() * unit);
				let mut shape = pango::AttrShape::new(&r, &r);
				shape.set_start_index(byte as u32);
				shape.set_end_index((byte + ANCHOR.len_utf8()) as u32);
				shapes.insert(shape);
			}
			layout.set_attributes(Some(&shapes));
			if let Some(room) = e.room(e.wrap.get()).filter(|_| e.wrap.get() >= 0) {
				layout.set_wrap(pango::WrapMode::WordChar);
				layout.set_width(room * pango::SCALE);
			}
			let (w, h) = layout.pixel_size();
			if let Some((p, since)) = e.page.upgrade().zip(e.sized.get()) {
				p.owed.set(p.owed.get() + since.elapsed());
			}
			let edges = e.look.borrow().border * 2;
			let theirs = |v: i32| (f64::from(v) / UNIT).ceil() as i32 + edges;
			let size = (theirs(w + 2 * MARGIN + 2), theirs(h));
			if e.optimal.replace(size) != size {
				e.send("edsize", vec![e.id.clone(), size.0.to_string(), size.1.to_string()]);
			}
		});
	}

	fn maths_in_order(&self) -> Vec<MathEdit> {
		let maths = self.maths.borrow();
		let mut all: Vec<_> = (maths.iter())
			.filter_map(|(_, m)| Some((self.place_of(m)?.offset(), m.clone())))
			.collect();
		all.sort_by_key(|(at, _)| *at);
		all.into_iter().map(|(_, m)| m).collect()
	}
}

/// Whether `new` is `old` with one letter typed at the cursor.
fn typed_letter(old: &Shown, new: &Shown) -> bool {
	new.1 == old.1 + 1
		&& new.0.chars().count() == old.0.chars().count() + 1
		&& new.0.chars().nth(old.1 - 1).is_some_and(|c| !c.is_whitespace())
}

/// Characters of `text` in a box, where a backslash is two.
fn escaped(text: &str) -> usize {
	text.chars().map(|c| if c == '\\' { 2 } else { 1 }).sum()
}

/// Characters before `caret` in the linear text of `e`, as a box has them.
fn offset(e: &Math, caret: Caret) -> usize {
	let mut e = e.clone();
	e.set_caret(caret);
	e.insert(vec![Elem::Char(CARET)]);
	let text = e.template_text();
	escaped(text.split(CARET).next().unwrap_or_default())
}

/// The first caret with `n` characters before it, or the end.
fn caret_at(e: &Math, n: usize) -> Caret {
	let mut e = e.clone();
	e.home();
	while offset(&e, e.caret().clone()) < n && e.right(false) {}
	e.caret().clone()
}

#[derive(Debug, PartialEq)]
enum Piece {
	Text(String),
	/// A box: its tag and what it holds.
	Box(&'static str, String),
}

/// TI's expression as it shows: text, and boxes `\0el {…}` and `\0chem {…}`; `\\` is one backslash.
fn pieces(expression: &str) -> Vec<Piece> {
	let mut out = Vec::new();
	let mut text = String::new();
	let mut rest = expression;
	while let Some(c) = rest.chars().next() {
		let boxed = BOXES
			.iter()
			.find_map(|(open, tag)| Some((*tag, rest.strip_prefix(open)?)));
		if let Some((tag, inside)) = boxed
			&& let Some(end) = closing(inside)
		{
			if !text.is_empty() {
				out.push(Piece::Text(std::mem::take(&mut text)));
			}
			out.push(Piece::Box(tag, inside[..end].replace("\\\\", "\\")));
			rest = &inside[end + 1..];
			continue;
		}
		rest = rest.strip_prefix("\\\\").unwrap_or(&rest[c.len_utf8()..]);
		// A text view refuses a NUL.
		text.extend(Some(c).filter(|c| *c != '\0'));
	}
	if !text.is_empty() {
		out.push(Piece::Text(text));
	}
	out
}

/// Where the `}` is that closes a box.
fn closing(inside: &str) -> Option<usize> {
	let mut depth = 0;
	inside.char_indices().find_map(|(i, c)| {
		match c {
			'{' => depth += 1,
			'}' if depth == 0 => return Some(i),
			'}' => depth -= 1,
			_ => {}
		}
		None
	})
}

/// One place of the buffer.
#[derive(Clone, Debug)]
enum Mark {
	Char(char),
	/// The start of a box that shows as text, as TI writes it, and the end.
	Open(&'static str),
	Close,
	/// A 2D box and what it holds.
	Math(String),
	Nothing,
}

/// See [`Editor::expression`].
fn spell(marks: &[Mark]) -> (String, Vec<usize>) {
	let mut out = String::new();
	let mut starts = Vec::with_capacity(marks.len() + 1);
	let (mut n, mut open) = (0, false);
	for (i, mark) in marks.iter().enumerate() {
		starts.push(n);
		let from = out.len();
		match mark {
			// The user can delete one end: then it is no box any more.
			Mark::Open(start) => {
				let next = marks[i + 1..].iter().find(|m| matches!(m, Mark::Open(_) | Mark::Close));
				open = matches!(next, Some(Mark::Close));
				out.push_str(if open { start } else { "" });
			}
			Mark::Close => out.push_str(if std::mem::take(&mut open) { "}" } else { "" }),
			// TI has no box in a box.
			Mark::Math(text) if open => out.push_str(&text.replace('\\', "\\\\")),
			Mark::Math(text) => out.extend([BOXES[0].0, &text.replace('\\', "\\\\"), "}"]),
			Mark::Char('\\') => out.push_str("\\\\"),
			Mark::Char(c) => out.push(*c),
			Mark::Nothing => {}
		}
		n += out[from..].chars().count();
	}
	starts.push(n);
	(out, starts)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn boxes_in_an_expression() {
		let text = |s: &str| Piece::Text(s.into());
		assert_eq!(
			pieces("a \\0el {x^{2}} b"),
			[text("a "), Piece::Box("el", "x^{2}".into()), text(" b")]
		);
		assert_eq!(pieces("\\0chem {H2O}"), [Piece::Box("chem", "H2O".into())]);
		assert_eq!(pieces("a\\\\b"), [text("a\\b")]);
		assert_eq!(pieces("\\0el {x"), [text("\\0el {x")]);
		assert_eq!(pieces("\\\\0el {x}"), [text("\\0el {x}")]);
		assert_eq!(pieces(""), []);
	}

	#[test]
	fn expression_of_what_shows() {
		let marks = |s: &str| -> Vec<Mark> {
			s.chars()
				.map(|c| match c {
					'e' => Mark::Open(BOXES[0].0),
					'l' => Mark::Open(BOXES[1].0),
					'c' => Mark::Close,
					'm' => Mark::Math("x\\2".into()),
					'n' => Mark::Nothing,
					c => Mark::Char(c),
				})
				.collect()
		};
		assert_eq!(spell(&marks("ae1cb")), ("a\\0el {1}b".into(), vec![0, 1, 7, 8, 9, 10]));
		// One end is gone.
		assert_eq!(spell(&marks("e1")).0, "1");
		assert_eq!(spell(&marks("1cx")).0, "1x");
		assert_eq!(spell(&marks("e1l2c")).0, "1\\0chem {2}");
		assert_eq!(spell(&marks("\\é")), ("\\\\é".into(), vec![0, 2, 3]));
		// 2D boxes.
		assert_eq!(
			spell(&marks("amnb")),
			("a\\0el {x\\\\2}b".into(), vec![0, 1, 12, 12, 13])
		);
	}

	#[test]
	fn letters_typed_in_a_row() {
		let shown = |text: &str, cursor| (text.to_owned(), cursor, cursor);
		assert!(typed_letter(&shown("ab", 2), &shown("axb", 3)));
		assert!(!typed_letter(&shown("ab", 3), &shown("ab ", 4)));
		assert!(!typed_letter(&shown("ab", 3), &shown("a", 2)));
		assert!(!typed_letter(&shown("ab", 3), &shown("abcd", 5)));
	}

	#[test]
	fn the_caret_in_a_box() {
		let mut e = Math::from_text("1/2+x");
		assert_eq!(e.template_text(), "((1)/(2))+x");
		// Behind the fraction, in its lower field, and behind all.
		e.home();
		let places: Vec<usize> = std::iter::from_fn(|| {
			let at = offset(&e, e.caret().clone());
			e.right(false).then_some(at)
		})
		.collect();
		assert!(places.is_sorted(), "{places:?}");
		assert_eq!((places[0], offset(&e, e.caret().clone())), (0, 11));
		for n in &places {
			assert_eq!(offset(&e, caret_at(&e, *n)), *n);
		}
		assert_eq!(offset(&e, caret_at(&e, 99)), 11);
	}
}
