//! TI's Screen Capture window: thumbnails or one screen at a time, `n of m`, captions, copy, delete, border,
//! zoom, and saving one capture to a file or several into a dated folder.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use nspire_link::Screenshot;

use super::dialogs;
use crate::config::Config;
use crate::model::capture::{self, Day, Format};
use crate::model::transfer::{Answer, Replace, Verdict};

/// Thumbnail widths per zoom step; single view shows `SINGLE_SCALE` times the screen.
const THUMB: [i32; 6] = [80, 120, 160, 240, 320, 480];
const SINGLE_SCALE: [f64; 6] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0];
const DEFAULT_ZOOM: usize = 2;
const SAVE_ERROR_TITLE: &str = "Error Saving ScreenShot(s)";

#[derive(Clone, Debug)]
struct Shot {
	shot: Screenshot,
	caption: String,
	border: bool,
	saved: bool,
}

impl Shot {
	fn image(&self) -> Screenshot {
		if self.border {
			capture::with_border(&self.shot)
		} else {
			self.shot.clone()
		}
	}

	fn texture(&self) -> gdk::Texture {
		texture(&self.image())
	}
}

pub(super) fn texture(s: &Screenshot) -> gdk::Texture {
	gdk::MemoryTexture::new(
		i32::from(s.width),
		i32::from(s.height),
		gdk::MemoryFormat::R8g8b8,
		&glib::Bytes::from(&s.rgb),
		usize::from(s.width) * 3,
	)
	.upcast()
}

/// The Screen Capture window. Clones share it.
#[derive(Clone)]
pub struct Captures(Rc<Inner>);

/// Its widgets and state.
pub struct Inner {
	window: gtk::Window,
	config: Rc<RefCell<Config>>,
	shots: RefCell<Vec<Shot>>,
	current: Cell<Option<usize>>,
	zoom: Cell<usize>,
	single: Cell<bool>,
	next_number: Cell<u32>,
	flow: gtk::FlowBox,
	picture: gtk::Picture,
	caption: gtk::Label,
	stack: gtk::Stack,
	body: gtk::Box,
	counter: gtk::Label,
	border_button: gtk::Button,
	border_items: gio::Menu,
	context: gtk::PopoverMenu,
	group: gio::SimpleActionGroup,
	keys: gtk::ShortcutController,
	rendering: Cell<bool>,
}

impl std::ops::Deref for Captures {
	type Target = Inner;

	fn deref(&self) -> &Inner {
		&self.0
	}
}

/// TI's question before a capture replaces the file `path`.
fn present(path: &Path) -> String {
	format!(
		"File \"{}\" already present.  Do you wish to replace it?",
		path.file_name().unwrap_or_default().to_string_lossy()
	)
}

fn item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
	let i = gio::MenuItem::new(Some(label), Some(action));
	if let Some(a) = accel {
		i.set_attribute_value("accel", Some(&a.to_variant()));
	}
	i
}

fn section(items: &[gio::MenuItem]) -> gio::Menu {
	let m = gio::Menu::new();
	for i in items {
		m.append_item(i);
	}
	m
}

fn button(icon: &str, tooltip: &str, action: &str) -> gtk::Button {
	gtk::Button::builder()
		.icon_name(icon)
		.tooltip_text(tooltip)
		.action_name(action)
		.css_classes(["flat"])
		.build()
}

impl Captures {
	/// Build the (hidden) window.
	pub fn new(app: &gtk::Application, config: Rc<RefCell<Config>>) -> Captures {
		let window = gtk::Window::builder()
			.title(format!("{} Screen Capture", super::NAME))
			.default_width(847)
			.default_height(621)
			.hide_on_close(true)
			.build();
		window.set_application(Some(app));
		let border_items = section(&[item("Remove Border", "cap.border", None)]);
		let save = section(&[
			item("Save Selected Screen(s)", "cap.save", Some("<Control>s")),
			item("Save All Screens...", "cap.save-all", None),
		]);
		let file = gio::Menu::new();
		file.append_section(None, &save);
		file.append_section(None, &section(&[item("Close", "cap.close", Some("<Control>w"))]));
		let edit = gio::Menu::new();
		edit.append_section(
			None,
			&section(&[
				item("Copy", "cap.copy", Some("<Control>c")),
				item("Delete", "cap.delete", Some("Delete")),
			]),
		);
		edit.append_section(
			None,
			&section(&[item("Select All", "cap.select-all", Some("<Control>a"))]),
		);
		edit.append_section(None, &border_items);
		let nav = section(&[
			item("Previous", "cap.prev", Some("Left")),
			item("Next", "cap.next", Some("Right")),
		]);
		let zoom = section(&[
			item("Zoom In", "cap.zoom-in", Some("<Control>plus")),
			item("Zoom Out", "cap.zoom-out", Some("<Control>minus")),
		]);
		let view = gio::Menu::new();
		view.append_section(
			None,
			&section(&[
				item("Thumbnail View", "cap.thumbs", None),
				item("Single Screen View", "cap.single", None),
			]),
		);
		view.append_section(None, &nav);
		view.append_section(None, &zoom);
		let bar = gio::Menu::new();
		bar.append_submenu(Some("File"), &file);
		bar.append_submenu(Some("Edit"), &edit);
		bar.append_submenu(Some("View"), &view);
		let context_menu = gio::Menu::new();
		context_menu.append_section(None, &save);
		context_menu.append_section(
			None,
			&section(&[
				item("Copy", "cap.copy", Some("<Control>c")),
				item("Delete", "cap.delete", Some("Delete")),
				item("Select All", "cap.select-all", Some("<Control>a")),
			]),
		);
		context_menu.append_section(None, &border_items);
		context_menu.append_section(None, &nav);
		context_menu.append_section(None, &zoom);

		let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
		toolbar.add_css_class("toolbar");
		toolbar.append(&button(
			"nspire-document-save-symbolic",
			"Save Selected Screen(s)",
			"cap.save",
		));
		toolbar.append(&button("nspire-copy-symbolic", "Copy Screen", "cap.copy"));
		toolbar.append(&button("nspire-delete-symbolic", "Delete Screen", "cap.delete"));
		toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
		toolbar.append(&button("nspire-zoom-in-symbolic", "Zoom In", "cap.zoom-in"));
		toolbar.append(&button("nspire-zoom-out-symbolic", "Zoom Out", "cap.zoom-out"));
		toolbar.append(&button(
			"nspire-single-screen-symbolic",
			"Single Screen View",
			"cap.single",
		));
		toolbar.append(&button("nspire-thumbnails-symbolic", "Thumbnail View", "cap.thumbs"));
		let border_button = button("nspire-border-symbolic", "Remove Border from Screen(s)", "cap.border");
		toolbar.append(&border_button);
		toolbar.append(&gtk::Separator::new(gtk::Orientation::Vertical));
		toolbar.append(&button("nspire-previous-symbolic", "Previous Screen", "cap.prev"));
		let counter = gtk::Label::new(Some("0 of 0"));
		toolbar.append(&counter);
		toolbar.append(&button("nspire-next-symbolic", "Next Screen", "cap.next"));

		let flow = gtk::FlowBox::builder()
			.selection_mode(gtk::SelectionMode::Multiple)
			.activate_on_single_click(false)
			.valign(gtk::Align::Start)
			.column_spacing(15)
			.row_spacing(15)
			.homogeneous(false)
			.max_children_per_line(64)
			.margin_top(12)
			.margin_start(12)
			.margin_end(12)
			.build();
		let picture = gtk::Picture::builder()
			.can_shrink(true)
			.content_fit(gtk::ContentFit::Contain)
			.build();
		let caption = gtk::Label::new(None);
		let single = gtk::Box::new(gtk::Orientation::Vertical, 4);
		single.set_halign(gtk::Align::Center);
		single.set_valign(gtk::Align::Center);
		single.append(&picture);
		single.append(&caption);
		let stack = gtk::Stack::new();
		stack.add_named(&gtk::ScrolledWindow::builder().child(&flow).build(), Some("thumbs"));
		stack.add_named(&gtk::ScrolledWindow::builder().child(&single).build(), Some("single"));
		stack.set_vexpand(true);
		let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
		body.append(&gtk::PopoverMenuBar::from_model(Some(&bar)));
		body.append(&toolbar);
		body.append(&stack);
		window.set_child(Some(&body));
		// Parented to the Box: a GtkStack loops forever on a foreign child when it is disposed.
		let context = gtk::PopoverMenu::from_model(Some(&context_menu));
		context.set_parent(&body);
		context.set_has_arrow(false);
		context.set_halign(gtk::Align::Start);

		// Capture phase: Left/Right/Delete step through captures before the thumbnail grid sees them.
		let keys = gtk::ShortcutController::new();
		keys.set_propagation_phase(gtk::PropagationPhase::Capture);
		window.add_controller(keys.clone());
		let c = Captures(Rc::new(Inner {
			window,
			config,
			shots: RefCell::new(Vec::new()),
			current: Cell::new(None),
			zoom: Cell::new(DEFAULT_ZOOM),
			single: Cell::new(false),
			next_number: Cell::new(1),
			flow,
			picture,
			caption,
			stack,
			body,
			counter,
			border_button,
			border_items,
			context,
			group: gio::SimpleActionGroup::new(),
			keys,
			rendering: Cell::new(false),
		}));
		c.setup_actions();
		c.setup_signals();
		c.render();
		c
	}

	fn downgrade(&self) -> std::rc::Weak<Inner> {
		Rc::downgrade(&self.0)
	}

	fn add_action(&self, name: &str, accels: &[&str], f: impl Fn(&Captures) + 'static) {
		let a = gio::SimpleAction::new(name, None);
		let weak = self.downgrade();
		a.connect_activate(move |_, _| {
			if let Some(c) = weak.upgrade() {
				f(&Captures(c));
			}
		});
		self.group.add_action(&a);
		for accel in accels {
			self.keys.add_shortcut(gtk::Shortcut::new(
				gtk::ShortcutTrigger::parse_string(accel),
				Some(gtk::NamedAction::new(&format!("cap.{name}"))),
			));
		}
	}

	fn setup_actions(&self) {
		self.window.insert_action_group("cap", Some(&self.group));
		self.add_action("save", &["<Control>s"], |c| {
			let c = c.clone();
			glib::spawn_future_local(async move {
				c.save_selected().await;
			});
		});
		self.add_action("save-all", &[], |c| {
			let c = c.clone();
			glib::spawn_future_local(async move {
				c.save_all().await;
			});
		});
		self.add_action("close", &["<Control>w"], |c| c.window.close());
		self.add_action("copy", &["<Control>c"], Captures::copy);
		self.add_action("delete", &["Delete", "KP_Delete"], Captures::delete_selected);
		self.add_action("select-all", &["<Control>a"], |c| c.flow.select_all());
		self.add_action("border", &[], Captures::toggle_border);
		self.add_action("thumbs", &[], |c| c.set_single(false));
		self.add_action("single", &[], |c| c.set_single(true));
		self.add_action("prev", &["Left"], |c| c.step(-1));
		self.add_action("next", &["Right"], |c| c.step(1));
		self.add_action(
			"zoom-in",
			&["<Control>plus", "<Control>equal", "<Control>KP_Add"],
			|c| c.zoom_by(1),
		);
		self.add_action("zoom-out", &["<Control>minus", "<Control>KP_Subtract"], |c| {
			c.zoom_by(-1)
		});
	}

	fn setup_signals(&self) {
		// The grid emits selection changes while it is torn down; menus must not be rebuilt then.
		let weak = self.downgrade();
		self.window.connect_destroy(move |_| {
			if let Some(c) = weak.upgrade() {
				c.rendering.set(true);
			}
		});
		let weak = self.downgrade();
		self.flow.connect_selected_children_changed(move |f| {
			let Some(c) = weak.upgrade().map(Captures) else { return };
			if c.rendering.get() {
				return;
			}
			let sel: Vec<usize> = f
				.selected_children()
				.iter()
				.filter_map(|ch| usize::try_from(ch.index()).ok())
				.collect();
			if !sel.contains(&c.current.get().unwrap_or(usize::MAX)) {
				c.current.set(sel.last().copied());
			}
			c.update_controls();
		});
		let weak = self.downgrade();
		self.flow.connect_child_activated(move |_, ch| {
			if let Some(c) = weak.upgrade().map(Captures) {
				c.current.set(usize::try_from(ch.index()).ok());
				c.set_single(true);
			}
		});
		let click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
		let weak = self.downgrade();
		click.connect_pressed(move |_, _, x, y| {
			let Some(c) = weak.upgrade().map(Captures) else { return };
			if !c.single.get()
				&& let Some(ch) = c.flow.child_at_pos(x as i32, y as i32)
				&& !ch.is_selected()
			{
				c.flow.unselect_all();
				c.flow.select_child(&ch);
			}
			let (px, py) = c
				.flow
				.compute_point(&c.body, &gtk::graphene::Point::new(x as f32, y as f32))
				.map_or((x, y), |p| (f64::from(p.x()), f64::from(p.y())));
			c.context
				.set_pointing_to(Some(&gdk::Rectangle::new(px as i32, py as i32, 1, 1)));
			c.context.popup();
		});
		self.flow.add_controller(click);
	}

	/// The window.
	pub fn window(&self) -> &gtk::Window {
		&self.window
	}

	/// Show the window in its last view.
	pub fn present(&self) {
		self.window.present();
	}

	/// Add a capture (selected, as TI selects the newest). Returns the image for the clipboard.
	pub fn add(&self, shot: Screenshot) -> gdk::Texture {
		let n = self.next_number.get();
		self.next_number.set(n + 1);
		let s = Shot {
			shot,
			caption: capture::caption(Day::today(), n),
			border: true,
			saved: false,
		};
		let t = s.texture();
		self.shots.borrow_mut().push(s);
		self.current.set(Some(self.shots.borrow().len() - 1));
		self.render();
		t
	}

	/// Number of captures.
	pub fn count(&self) -> usize {
		self.shots.borrow().len()
	}

	/// The image of capture `i`, as it is saved.
	pub fn texture(&self, i: usize) -> Option<gdk::Texture> {
		self.shots.borrow().get(i).map(Shot::texture)
	}

	/// Captions in order.
	pub fn captions(&self) -> Vec<String> {
		self.shots.borrow().iter().map(|s| s.caption.clone()).collect()
	}

	/// The `n of m` counter text.
	pub fn counter_text(&self) -> String {
		self.counter.label().into()
	}

	/// Whether captures were added and not saved.
	pub fn unsaved(&self) -> bool {
		self.shots.borrow().iter().any(|s| !s.saved)
	}

	/// Selected capture indices (the current one when nothing is selected).
	pub fn selected(&self) -> Vec<usize> {
		let mut sel: Vec<usize> = self
			.flow
			.selected_children()
			.iter()
			.filter_map(|ch| usize::try_from(ch.index()).ok())
			.collect();
		if sel.is_empty() {
			sel.extend(self.current.get());
		}
		sel.sort_unstable();
		sel
	}

	/// Select these captures; the last becomes current.
	pub fn select(&self, indices: &[usize]) {
		self.flow.unselect_all();
		for &i in indices {
			if let Some(ch) = i32::try_from(i).ok().and_then(|i| self.flow.child_at_index(i)) {
				self.flow.select_child(&ch);
			}
		}
		self.current.set(indices.last().copied());
		self.update_controls();
	}

	/// Whether the current capture has its border.
	pub fn current_has_border(&self) -> Option<bool> {
		let i = self.current.get()?;
		self.shots.borrow().get(i).map(|s| s.border)
	}

	/// Whether the single view is showing.
	pub fn single_view(&self) -> bool {
		self.single.get()
	}

	fn render(&self) {
		self.rendering.set(true);
		self.flow.remove_all();
		let width = THUMB[self.zoom.get()];
		for s in self.shots.borrow().iter() {
			let tex = s.texture();
			let pic = gtk::Picture::for_paintable(&tex);
			let height = width * tex.height() / tex.width().max(1);
			pic.set_size_request(width, height);
			pic.set_can_shrink(true);
			let tile = gtk::Box::new(gtk::Orientation::Vertical, 4);
			tile.add_css_class("capture-tile");
			tile.append(&pic);
			tile.append(&gtk::Label::new(Some(&s.caption)));
			// Dragging a capture into another program works like copy and paste.
			let drag = gtk::DragSource::new();
			drag.set_actions(gdk::DragAction::COPY);
			drag.set_content(Some(&gdk::ContentProvider::for_value(&tex.to_value())));
			tile.add_controller(drag);
			self.flow.append(&tile);
		}
		if let Some(ch) = self
			.current
			.get()
			.and_then(|i| i32::try_from(i).ok())
			.and_then(|i| self.flow.child_at_index(i))
		{
			self.flow.select_child(&ch);
		}
		self.rendering.set(false);
		self.update_controls();
	}

	fn update_controls(&self) {
		let shots = self.shots.borrow();
		let total = shots.len();
		let cur = self.current.get().filter(|&i| i < total);
		self.counter.set_label(&capture::counter(cur, total));
		let has = cur.is_some();
		let zoom = self.zoom.get();
		let border = cur.and_then(|i| shots.get(i)).is_none_or(|s| s.border);
		let (label, tip) = if border {
			("Remove Border", "Remove Border from Screen(s)")
		} else {
			("Add Border", "Add Border to Screen(s)")
		};
		self.border_button.set_tooltip_text(Some(tip));
		let shown = self
			.border_items
			.item_attribute_value(0, "label", Some(glib::VariantTy::STRING));
		if shown.and_then(|v| v.get::<String>()).as_deref() != Some(label) {
			self.border_items.remove_all();
			self.border_items.append_item(&item(label, "cap.border", None));
		}
		let set = |name: &str, on: bool| {
			if let Some(a) = self.group.lookup_action(name).and_downcast::<gio::SimpleAction>() {
				a.set_enabled(on);
			}
		};
		for name in ["save", "copy", "delete", "border"] {
			set(name, has);
		}
		set("save-all", total > 0);
		set("select-all", total > 0);
		set("prev", cur.is_some_and(|i| i > 0));
		set("next", cur.is_some_and(|i| i + 1 < total));
		set("zoom-in", zoom + 1 < THUMB.len());
		set("zoom-out", zoom > 0);
		set("thumbs", self.single.get());
		set("single", !self.single.get() && has);
		match cur.and_then(|i| shots.get(i)) {
			Some(s) => {
				let tex = s.texture();
				let f = SINGLE_SCALE[zoom];
				self.picture.set_paintable(Some(&tex));
				self.picture.set_size_request(
					(f64::from(tex.width()) * f) as i32,
					(f64::from(tex.height()) * f) as i32,
				);
				self.caption.set_label(&s.caption);
			}
			None => {
				self.picture.set_paintable(None::<&gdk::Paintable>);
				self.caption.set_label("");
			}
		}
		self.stack
			.set_visible_child_name(if self.single.get() { "single" } else { "thumbs" });
	}

	fn set_single(&self, on: bool) {
		self.single.set(on);
		self.update_controls();
	}

	fn step(&self, by: isize) {
		let total = self.count();
		let Some(cur) = self.current.get() else { return };
		let next = cur.saturating_add_signed(by);
		if next < total {
			self.select(&[next]);
		}
	}

	fn zoom_by(&self, by: isize) {
		let z = self.zoom.get().saturating_add_signed(by).min(THUMB.len() - 1);
		if z != self.zoom.get() {
			self.zoom.set(z);
			let sel = self.selected();
			let cur = self.current.get();
			self.render();
			self.select(&sel);
			self.current.set(cur);
			self.update_controls();
		}
	}

	fn copy(&self) {
		let Some(i) = self.current.get().or_else(|| self.selected().first().copied()) else {
			return;
		};
		if let Some(s) = self.shots.borrow().get(i) {
			self.window.clipboard().set_texture(&s.texture());
		}
	}

	fn delete_selected(&self) {
		let sel = self.selected();
		if sel.is_empty() {
			return;
		}
		{
			let mut shots = self.shots.borrow_mut();
			for &i in sel.iter().rev() {
				if i < shots.len() {
					shots.remove(i);
				}
			}
			let n = shots.len();
			self.current.set(if n == 0 { None } else { Some(sel[0].min(n - 1)) });
		}
		if self.count() == 0 {
			self.single.set(false);
		}
		self.render();
	}

	fn toggle_border(&self) {
		let sel = self.selected();
		let on = !self.current_has_border().unwrap_or(true);
		for &i in &sel {
			if let Some(s) = self.shots.borrow_mut().get_mut(i) {
				s.border = on;
			}
		}
		let cur = self.current.get();
		self.render();
		self.select(&sel);
		self.current.set(cur);
		self.update_controls();
	}

	async fn error(&self, msg: &str) {
		dialogs::ask(&self.window, SAVE_ERROR_TITLE, msg, &["OK"], 0).await;
	}

	fn write_error(path: &Path) -> String {
		format!(
			"There was an error saving {} The save location is either full, write protected or no longer accessible. Please try saving to a different location.",
			path.display()
		)
	}

	/// Save Selected Screen(s): one capture to a file, several into a new folder.
	pub async fn save_selected(&self) -> bool {
		let sel = self.selected();
		match sel.as_slice() {
			[] => false,
			[one] => self.save_one_dialog(*one).await,
			_ => self.save_folder_dialog(&sel).await,
		}
	}

	/// Save All Screens...: every capture into a new folder.
	pub async fn save_all(&self) -> bool {
		let all: Vec<usize> = (0..self.count()).collect();
		if all.is_empty() {
			return true;
		}
		self.save_folder_dialog(&all).await
	}

	async fn save_one_dialog(&self, i: usize) -> bool {
		let format = self.config.borrow().capture_format();
		let Some(caption) = self.shots.borrow().get(i).map(|s| s.caption.clone()) else {
			return false;
		};
		let filters: gio::ListStore = Format::ALL
			.iter()
			.map(|f| {
				let filter = gtk::FileFilter::new();
				filter.set_name(Some(&f.label()));
				for e in f.extensions() {
					filter.add_suffix(e);
				}
				filter
			})
			.collect();
		let preferred = Format::ALL
			.iter()
			.position(|f| *f == format)
			.and_then(|i| filters.item(i as u32))
			.and_downcast::<gtk::FileFilter>();
		let dialog = gtk::FileDialog::builder()
			.title("Save as")
			.modal(true)
			.filters(&filters)
			.default_filter(&preferred.unwrap_or_default())
			.initial_folder(&gio::File::for_path(self.config.borrow().capture_folder()))
			.initial_name(format!("{caption}.{}", format.extension()))
			.build();
		let Some(path) = dialog.save_future(Some(&self.window)).await.ok().and_then(|f| f.path()) else {
			return false;
		};
		self.save_one_to(i, &path).await
	}

	/// Save capture `i` to `chosen` (the format follows the extension; none means the preferred format).
	pub async fn save_one_to(&self, i: usize, chosen: &Path) -> bool {
		let format = self.config.borrow().capture_format();
		let (path, format) = match capture::target(chosen, format) {
			Ok(t) => t,
			Err(msg) => {
				self.error(&msg).await;
				return false;
			}
		};
		let Some(image) = self.shots.borrow().get(i).map(Shot::image) else {
			return false;
		};
		// The dialog asked about the name without the extension.
		if chosen != path && path.exists() && !dialogs::yes_no(&self.window, &present(&path)).await {
			return false;
		}
		let p = path.clone();
		let res = gio::spawn_blocking(move || {
			let bytes = capture::encode(&image, format).map_err(std::io::Error::other)?;
			crate::model::files::write(&p, &bytes)
		})
		.await;
		if !matches!(res, Ok(Ok(()))) {
			self.error(&Self::write_error(&path)).await;
			return false;
		}
		if let Some(s) = self.shots.borrow_mut().get_mut(i) {
			s.saved = true;
		}
		if let Some(dir) = path.parent() {
			self.config.borrow_mut().set_capture_folder(dir);
		}
		true
	}

	async fn save_folder_dialog(&self, indices: &[usize]) -> bool {
		let dialog = gtk::FileDialog::builder()
			.title("Save All Selected Captures")
			.modal(true)
			.initial_folder(&gio::File::for_path(self.config.borrow().capture_folder()))
			.initial_name(capture::folder_name(Day::today()))
			.build();
		let Some(folder) = dialog.save_future(Some(&self.window)).await.ok().and_then(|f| f.path()) else {
			return false;
		};
		self.save_into(&folder, indices).await
	}

	/// Save captures into the folder `folder` (created if needed) as `<folder name> 001.png`, ... with TI's
	/// Replace / Replace All / Skip / Cancel prompt.
	pub async fn save_into(&self, folder: &Path, indices: &[usize]) -> bool {
		let format = self.config.borrow().capture_format();
		let name = folder
			.file_name()
			.map(|n| n.to_string_lossy().into_owned())
			.unwrap_or_default();
		let dir = folder.to_owned();
		if !matches!(
			gio::spawn_blocking(move || std::fs::create_dir_all(dir)).await,
			Ok(Ok(()))
		) {
			self.error(&Self::write_error(folder)).await;
			return false;
		}
		let mut replace = Replace::default();
		for (n, &i) in indices.iter().enumerate() {
			let path: PathBuf = folder.join(capture::file_in_folder(&name, n + 1, format));
			if replace.must_ask(path.exists()) {
				let a = match dialogs::ask(
					&self.window,
					dialogs::WARNING,
					&present(&path),
					&["Replace", "Replace All", "Skip", "Cancel"],
					0,
				)
				.await
				{
					Some(0) => Answer::Yes,
					Some(1) => Answer::YesToAll,
					Some(2) => Answer::No,
					_ => Answer::Cancel,
				};
				match replace.answer(a) {
					Verdict::Write => {}
					Verdict::Skip => continue,
					Verdict::Stop => return false,
				}
			}
			if !self.save_one_to(i, &path).await {
				return false;
			}
		}
		if let Some(parent) = folder.parent() {
			self.config.borrow_mut().set_capture_folder(parent);
		}
		true
	}
}
