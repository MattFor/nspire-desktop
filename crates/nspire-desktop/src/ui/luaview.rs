//! A Lua page running its script (editor-design 7.9.1): `on.paint` draws on a white page, timers, keys and the mouse
//! reach the script's `on.*` handlers, and TI's error page takes the page's place when the script fails. The script
//! runs in a confined `nspire-lua-host` on a thread of its own (`crate::lua`), so nothing here waits for it; the page
//! going away stops it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use nspire_doc::PageSize;
use nspire_doc::apps::LuaScript;

use super::editor::DocTab;
use crate::lua::{Out, Size, Worker};

/// The app's pixels of one of TI's: a page is laid out at the 150 % look (see `zoom`).
const UNIT: f64 = 1.5;

mod imp {
	use std::cell::{Cell, RefCell};

	use gtk::subclass::prelude::*;
	use gtk::{gdk, glib, graphene, prelude::*};

	/// The page's picture: the last frame at the top left on white.
	#[derive(Default)]
	pub struct Screen {
		pub frame: RefCell<Option<gdk::MemoryTexture>>,
		/// The frame's size in this widget's pixels.
		pub size: Cell<(f32, f32)>,
	}

	#[glib::object_subclass]
	impl ObjectSubclass for Screen {
		const NAME: &'static str = "NspireLuaScreen";
		type Type = super::Screen;
		type ParentType = gtk::DrawingArea;
	}

	impl ObjectImpl for Screen {}

	impl WidgetImpl for Screen {
		fn snapshot(&self, snapshot: &gtk::Snapshot) {
			let w = self.obj();
			let page = graphene::Rect::new(0.0, 0.0, w.width() as f32, w.height() as f32);
			snapshot.append_color(&gdk::RGBA::WHITE, &page);
			if let Some(t) = self.frame.borrow().as_ref() {
				let (width, height) = self.size.get();
				snapshot.append_texture(t, &graphene::Rect::new(0.0, 0.0, width, height));
			}
		}
	}

	impl DrawingAreaImpl for Screen {}
}

glib::wrapper! {
	/// The picture of a Lua page.
	pub struct Screen(ObjectSubclass<imp::Screen>)
		@extends gtk::DrawingArea, gtk::Widget,
		@implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

struct State {
	host: PathBuf,
	source: String,
	/// Runs once the page has a size, until the script fails.
	worker: RefCell<Option<Worker>>,
	started: std::cell::Cell<bool>,
	screen: glib::WeakRef<Screen>,
	error: glib::WeakRef<gtk::Label>,
	/// `1.1`: the page's number, for TI's error page.
	page: String,
	/// The Handheld preview, whose page is TI's 318 × 212.
	handheld: bool,
}

impl State {
	/// The page in TI's pixels, and the device pixels of one.
	fn size(&self, screen: &Screen) -> Size {
		let magnified = screen
			.root()
			.and_then(|r| screen.compute_transform(&r))
			.map_or(1.0, |m| f64::from(m.value(0, 0)));
		let (w, h) = (f64::from(screen.width()) / UNIT, f64::from(screen.height()) / UNIT);
		// The frame around a page takes one pixel of ours on each side, one of TI's there, and TI keeps three more
		// rows at the bottom.
		let (w, h) = if self.handheld { (w - 0.67, h - 3.67) } else { (w, h) };
		Size {
			width: w.max(1.0).round() as u32,
			height: h.max(1.0).round() as u32,
			scale: (UNIT * magnified * f64::from(screen.scale_factor())).clamp(0.25, 16.0),
		}
	}

	/// Starts the script with the page's first size, or tells it the new one.
	fn resized(self: &Rc<Self>) {
		let Some(screen) = self.screen.upgrade() else { return };
		let size = self.size(&screen);
		if self.started.replace(true) {
			if let Some(w) = self.worker.borrow().as_ref() {
				w.resize(size);
			}
			return;
		}
		let worker = Worker::spawn(self.host.clone(), self.source.clone(), size);
		let out = worker.out.clone();
		*self.worker.borrow_mut() = Some(worker);
		let weak = Rc::downgrade(self);
		glib::spawn_future_local(async move {
			while let Ok(o) = out.recv().await {
				let Some(st) = weak.upgrade() else { break };
				match o {
					Out::Frame(f, size) => st.show(f, size),
					Out::Failed(m) => st.fail(&m),
				}
			}
		});
	}

	fn show(&self, frame: gdk::MemoryTexture, size: Size) {
		use gtk::subclass::prelude::ObjectSubclassIsExt;
		let Some(screen) = self.screen.upgrade() else { return };
		let ours = |v: u32| (f64::from(v) * UNIT) as f32;
		screen.imp().size.set((ours(size.width), ours(size.height)));
		*screen.imp().frame.borrow_mut() = Some(frame);
		screen.queue_draw();
	}

	/// Stops the script and puts TI's error page in place of the page **[TI]**.
	fn fail(&self, message: &str) {
		self.worker.take();
		if let Some(s) = self.screen.upgrade() {
			s.set_visible(false);
		}
		if let Some(l) = self.error.upgrade() {
			l.set_text(&error_page(&self.page, message));
			l.set_visible(true);
		}
	}

	fn handler(&self, name: &'static str, args: Vec<String>) {
		if let Some(w) = self.worker.borrow().as_ref() {
			w.event(name, args);
		}
	}

	fn mouse(&self, name: &'static str, x: f64, y: f64) {
		let at = |v: f64| (v / UNIT).round().to_string();
		self.handler(name, vec![at(x), at(y)]);
	}
}

/// TI's text for a script error on page `page`: `Line N:` and Lua's message, or TI's memory notice.
pub fn error_page(page: &str, message: &str) -> String {
	// A label refuses a NUL; a script can put one in its message.
	let message = &message.replace('\0', "");
	if message == "not enough memory" {
		return "Insufficient Memory\n\nThis application was stopped because of insufficient available memory.".into();
	}
	let detail = message
		.strip_prefix("script:")
		.and_then(|m| m.split_once(": "))
		.filter(|(line, _)| line.parse::<u32>().is_ok())
		.map_or_else(|| message.to_owned(), |(line, m)| format!("Line {line}:\n{m}"));
	format!(
		"Error\n\nPage {page} has encountered an error.\nPlease contact the author with the following information.\n\n{detail}"
	)
}

/// A page that runs a script.
#[derive(Clone)]
pub struct LuaView {
	pub root: gtk::Widget,
	/// `None` without the host program.
	state: Option<Rc<State>>,
}

impl LuaView {
	/// Whether the script has drawn its page or failed.
	pub fn drawn(&self) -> bool {
		use gtk::subclass::prelude::ObjectSubclassIsExt;
		let Some(state) = &self.state else { return true };
		let failed = state.started.get() && state.worker.borrow().is_none();
		failed || state.screen.upgrade().is_none_or(|s| s.imp().frame.borrow().is_some())
	}

	/// The page for `script` on `pane`.
	pub fn new(tab: &DocTab, script: &LuaScript, pane: nspire_doc::PaneId) -> LuaView {
		let Some(host) = nspire_lua::locate_host() else {
			let l = gtk::Label::new(Some(
				"This page runs a Lua script, which needs nspire-lua-host. It comes with Nspire Desktop but was not \
				 found. Install the app again, or see docs/install.md to build it.",
			));
			l.set_wrap(true);
			return LuaView {
				root: l.upcast(),
				state: None,
			};
		};
		let screen = glib::Object::new::<Screen>();
		screen.set_hexpand(true);
		screen.set_vexpand(true);
		screen.set_focusable(true);
		screen.update_property(&[gtk::accessible::Property::Label("Lua page")]);
		let error = gtk::Label::new(None);
		error.set_xalign(0.0);
		error.set_yalign(0.0);
		error.set_wrap(true);
		error.set_selectable(true);
		error.set_visible(false);
		error.set_vexpand(true);
		error.add_css_class("lua-error");
		let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
		root.append(&screen);
		root.append(&error);
		let st = Rc::new(State {
			host,
			source: script.source.clone(),
			worker: RefCell::default(),
			started: std::cell::Cell::default(),
			screen: screen.downgrade(),
			error: error.downgrade(),
			page: format!("{}.{}", pane.problem + 1, pane.page + 1),
			handheld: tab.preview() == PageSize::Handheld,
		});
		let s = st.clone();
		screen.connect_resize(move |_, _, _| s.resized());
		connect_input(&st, &screen);
		LuaView {
			root: root.upcast(),
			state: Some(st),
		}
	}

	/// The magnification changed: a sharp picture needs a new one.
	pub fn rescale(&self) {
		if let Some(st) = &self.state
			&& st.started.get()
		{
			st.resized();
		}
	}
}

fn connect_input(st: &Rc<State>, screen: &Screen) {
	let keys = gtk::EventControllerKey::new();
	let s = st.clone();
	keys.connect_key_pressed(move |_, key, _, mods| {
		if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
			return glib::Propagation::Proceed;
		}
		let arrow = |d: &str| ("arrowKey", vec![d.to_string()]);
		let (name, args) = match key {
			gdk::Key::Return | gdk::Key::KP_Enter => ("enterKey", Vec::new()),
			gdk::Key::Escape => ("escapeKey", Vec::new()),
			gdk::Key::Tab => ("tabKey", Vec::new()),
			gdk::Key::BackSpace => ("backspaceKey", Vec::new()),
			gdk::Key::Delete => ("deleteKey", Vec::new()),
			gdk::Key::Up => arrow("up"),
			gdk::Key::Down => arrow("down"),
			gdk::Key::Left => arrow("left"),
			gdk::Key::Right => arrow("right"),
			k => match k.to_unicode().filter(|c| !c.is_control()) {
				Some(c) => ("charIn", vec![c.to_string()]),
				None => return glib::Propagation::Proceed,
			},
		};
		s.handler(name, args);
		glib::Propagation::Stop
	});
	screen.add_controller(keys);
	let click = gtk::GestureClick::new();
	let s = st.clone();
	click.connect_pressed(move |g, _, x, y| {
		if let Some(w) = g.widget() {
			w.grab_focus();
		}
		s.mouse("mouseDown", x, y);
	});
	let s = st.clone();
	click.connect_released(move |_, _, x, y| s.mouse("mouseUp", x, y));
	screen.add_controller(click);
}

#[cfg(test)]
mod tests {
	use super::error_page;

	#[test]
	fn error_page_as_ti_shows_it() {
		let head = "Error\n\nPage 2.3 has encountered an error.\nPlease contact the author with the following information.\n\n";
		assert_eq!(
			error_page("2.3", "script:4: attempt to index local 't' (a nil value)"),
			format!("{head}Line 4:\nattempt to index local 't' (a nil value)")
		);
		assert_eq!(
			error_page("2.3", "the script ran too long"),
			format!("{head}the script ran too long")
		);
		assert!(error_page("1.1", "not enough memory").starts_with("Insufficient Memory\n\n"));
		assert!(error_page("1.1", "script:2: a\0b").ends_with("Line 2:\nab"));
	}
}
