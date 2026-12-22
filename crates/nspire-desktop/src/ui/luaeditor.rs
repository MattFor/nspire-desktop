//! The text editors of a Lua page (`D2Editor`): GTK text views over the script's picture. The script's side holds the
//! text (`prelude.lua` of nspire-lua); what the user types goes there, and what the script sets comes here.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::luaview::{UNIT, key_event};
use crate::lua::{Font, Text};

/// Characters that one editor shows and takes, and that all editors of a page show: GTK lays a line out as a whole.
const MAX_CHARS: usize = 1 << 14;
const MAX_PAGE: usize = 1 << 15;
/// The least time between two changes of the style sheet: each one restyles the window.
const RESTYLE: Duration = Duration::from_millis(250);
/// Stands for the start and the end of a math or chem box.
const EDGE: char = '\u{2009}';
/// TI's boxes in an expression, and the tag of each box's start.
const BOXES: [(&str, &str); 2] = [("\\0el {", "el"), ("\\0chem {", "chem")];

/// What goes to the script: an event and its arguments.
type Send = Box<dyn Fn(&'static str, Vec<String>)>;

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
	send: Send,
}

struct Editor {
	id: String,
	page: Weak<Editors>,
	view: gtk::TextView,
	frame: gtk::ScrolledWindow,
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

	/// Whether the page or one of its editors has the keyboard.
	pub fn have_focus(&self) -> bool {
		self.inside.contains_focus()
	}

	/// The page got the keyboard: it goes to the editor that the script gave it to, if there is one.
	pub fn focus_in(&self) -> bool {
		let editor = self.focus.borrow().as_ref().and_then(Weak::upgrade);
		let some = editor.is_some();
		if let Some(e) = editor {
			glib::idle_add_local_once(move || _ = e.view.grab_focus());
		}
		some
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
				return e.view.set_editable(!on && !e.cut.get());
			}
			"selectable" => {
				e.view.set_focusable(on);
				return e.frame.set_can_target(on);
			}
			"wrap" => {
				let mode = if number(0) < 0.0 {
					gtk::WrapMode::None
				} else {
					gtk::WrapMode::WordChar
				};
				return e.view.set_wrap_mode(mode);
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
			"move" | "resize" | "visible" => {
				e.frame.set_visible(e.visible.get() && e.size.get().is_some());
				over.queue_allocate();
			}
			_ => {
				self.restyle();
				e.tell_size();
			}
		}
	}

	fn set_focus(&self, over: &gtk::Overlay, e: &Rc<Editor>, on: bool) {
		*self.focus.borrow_mut() = on.then(|| Rc::downgrade(e));
		// The keyboard stays where the user has it when that is not this page.
		if !self.have_focus() {
			return;
		}
		if on {
			e.view.grab_focus();
		} else if e.view.is_focus()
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
		let mut css = String::new();
		for (id, e) in &*self.list.borrow() {
			let (l, name) = (e.look.borrow(), format!("#{}-{id}", self.name));
			let weight = if l.style.contains('b') { "bold" } else { "normal" };
			let slant = if l.style.contains('i') { "italic" } else { "normal" };
			css += &format!(
				"{name} {{ background: #{:06x}; border: {}px solid #{:06x}; }}\n\
				 {name} textview, {name} textview text {{ background: #{:06x}; color: #{:06x}; caret-color: #{:06x}; \
				 font: {slant} {weight} {}px {}; }}\n",
				l.background,
				(f64::from(l.border) * UNIT).round(),
				l.border_colour,
				l.background,
				l.colour,
				l.colour,
				self.text.size(&Font::new(l.serif, &l.style, l.size)) * UNIT,
				if l.serif { "Serif" } else { "Sans" },
			);
		}
		css
	}
}

impl Editor {
	fn new(page: &Rc<Editors>, id: &str) -> Rc<Editor> {
		let view = gtk::TextView::builder()
			.wrap_mode(gtk::WrapMode::WordChar)
			.accepts_tab(false)
			.left_margin(3)
			.right_margin(3)
			.build();
		view.update_property(&[gtk::accessible::Property::Label("Text editor")]);
		let table = view.buffer().tag_table();
		table.add(&gtk::TextTag::builder().name("box").background("#e0e8f4").build());
		for name in ["el", "chem", "close"] {
			table.add(&gtk::TextTag::new(Some(name)));
		}
		let frame = gtk::ScrolledWindow::builder()
			.child(&view)
			.hscrollbar_policy(gtk::PolicyType::External)
			.vscrollbar_policy(gtk::PolicyType::External)
			.visible(false)
			.build();
		frame.set_widget_name(&format!("{}-{id}", page.name));
		let e = Rc::new(Editor {
			id: id.to_owned(),
			page: Rc::downgrade(page),
			view,
			frame,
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
			let Some((e, (name, args))) = weak.upgrade().zip(key_event(key, mods, [true; 3])) else {
				return glib::Propagation::Proceed;
			};
			if e.filtered(name, &args) {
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
	fn act(&self, event: &[&str]) {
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
	fn set_text(&self, args: &[&str]) {
		let [turn, text, places @ ..] = args else { return };
		self.setting.set(true);
		*self.turn.borrow_mut() = (*turn).to_owned();
		let b = self.view.buffer();
		b.set_text("");
		let others = self.page.upgrade().map_or(0, |p| p.shown());
		let room = MAX_PAGE.saturating_sub(others).min(MAX_CHARS);
		let short = text.char_indices().nth(room).map_or(*text, |(end, _)| &text[..end]);
		self.cut.set(short.len() < text.len());
		self.view.set_editable(!self.read_only.get() && !self.cut.get());
		for piece in pieces(short) {
			let start = b.end_iter().offset();
			match piece {
				Piece::Text(t) => b.insert(&mut b.end_iter(), &t),
				Piece::Box(tag, t) => {
					b.insert_with_tags_by_name(&mut b.end_iter(), &EDGE.to_string(), &[tag]);
					b.insert(&mut b.end_iter(), &t);
					b.insert_with_tags_by_name(&mut b.end_iter(), &EDGE.to_string(), &["close"]);
					b.apply_tag_by_name("box", &b.iter_at_offset(start), &b.end_iter());
				}
			}
		}
		let (_, starts) = expression(&b);
		let place = |i: usize| {
			let at = places
				.get(i)
				.and_then(|p| p.parse::<usize>().ok())
				.unwrap_or(usize::MAX);
			let at = starts.iter().position(|s| s + 1 >= at).unwrap_or(starts.len());
			b.iter_at_offset(i32::try_from(at).unwrap_or(i32::MAX))
		};
		b.select_range(&place(0), &place(1));
		self.view.scroll_mark_onscreen(&b.get_insert());
		// Lays the line out now, in the time that the script has.
		self.view.iter_location(&b.iter_at_mark(&b.get_insert()));
		self.setting.set(false);
		self.tell_size();
	}

	/// The user changed the text or moved the cursor.
	fn tell_text(&self) {
		if self.setting.get() {
			return;
		}
		let b = self.view.buffer();
		let (text, starts) = expression(&b);
		let at = |m: &gtk::TextMark| {
			let offset = usize::try_from(b.iter_at_mark(m).offset()).unwrap_or(0);
			(starts.get(offset).copied().unwrap_or(0) + 1).to_string()
		};
		let (cursor, from) = (at(&b.get_insert()), at(&b.selection_bound()));
		self.send(
			"edtext",
			vec![self.id.clone(), self.turn.borrow().clone(), text, cursor, from],
		);
	}

	/// The size that shows the whole text, for `setSizeChangeListener`, once the style is in place.
	fn tell_size(&self) {
		if !self.watched.get() {
			return;
		}
		let (id, page) = (self.id.clone(), self.page.clone());
		glib::idle_add_local_once(move || {
			let Some(e) = page.upgrade().and_then(|p| p.list.borrow().get(&id).cloned()) else {
				return;
			};
			let b = e.view.buffer();
			let text = b.text(&b.start_iter(), &b.end_iter(), false);
			let (w, h) = e.view.create_pango_layout(Some(&text)).pixel_size();
			let edges = e.look.borrow().border * 2;
			let theirs = |v: i32| (f64::from(v) / UNIT).ceil() as i32 + edges;
			let size = (theirs(w + 8), theirs(h));
			if e.optimal.replace(size) != size {
				e.send("edsize", vec![e.id.clone(), size.0.to_string(), size.1.to_string()]);
			}
		});
	}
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

/// The text of `b` as TI's expression, and for each of its positions the number of characters before it there.
fn expression(b: &gtk::TextBuffer) -> (String, Vec<usize>) {
	let edges = ["el", "chem", "close"].map(|name| b.tag_table().lookup(name));
	let marks: Vec<(char, u8)> = (b.slice(&b.start_iter(), &b.end_iter(), true).chars())
		.enumerate()
		.map(|(i, c)| {
			if c != EDGE {
				return (c, 0);
			}
			let i = b.iter_at_offset(i32::try_from(i).unwrap_or(i32::MAX));
			let edge = edges.iter().position(|t| t.as_ref().is_some_and(|t| i.has_tag(t)));
			(c, edge.map_or(0, |n| n as u8 + 1))
		})
		.collect();
	spell(&marks)
}

/// See [`expression`]: characters, and 1 or 2 for the start of a box, 3 for its end.
fn spell(marks: &[(char, u8)]) -> (String, Vec<usize>) {
	let mut out = String::new();
	let mut starts = Vec::with_capacity(marks.len() + 1);
	let (mut n, mut open) = (0, false);
	for (i, &(c, mark)) in marks.iter().enumerate() {
		starts.push(n);
		let piece = match mark {
			// The user can delete one end: then it is no box any more.
			1 | 2 => {
				open = marks[i + 1..].iter().find(|m| m.1 != 0).is_some_and(|m| m.1 == 3);
				if open { BOXES[usize::from(mark) - 1].0 } else { "" }
			}
			3 => {
				if std::mem::take(&mut open) {
					"}"
				} else {
					""
				}
			}
			_ if c == '\\' => "\\\\",
			_ => {
				out.push(c);
				n += 1;
				continue;
			}
		};
		out.push_str(piece);
		n += piece.chars().count();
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
		let marks = |s: &str| -> Vec<(char, u8)> {
			s.chars()
				.map(|c| "elc".find(c).map_or((c, 0), |n| (EDGE, n as u8 + 1)))
				.collect()
		};
		assert_eq!(spell(&marks("ae1cb")), ("a\\0el {1}b".into(), vec![0, 1, 7, 8, 9, 10]));
		// One end is gone.
		assert_eq!(spell(&marks("e1")).0, "1");
		assert_eq!(spell(&marks("1cx")).0, "1x");
		assert_eq!(spell(&marks("e1l2c")).0, "1\\0chem {2}");
		assert_eq!(spell(&marks("\\é")), ("\\\\é".into(), vec![0, 2, 3]));
	}
}
