//! Set Permissions, and the password that a protected script asks for. As in TI's software this keeps honest people
//! out: the script itself stays readable in the file.

use super::*;

const RUN: &str = "Protected (run script only, view/edit is disabled)";
const VIEW: &str = "View only (script can be viewed, but not edited)";

/// What TI keeps of a password: the Base64 text of its SHA-1 with a zero byte behind it, in Base64 again **[TI]**.
fn digest(password: &str) -> String {
	let mut sum = glib::Checksum::new(glib::ChecksumType::Sha1).expect("GLib has SHA-1");
	sum.update(password.as_bytes());
	let text = format!("{}\0", glib::base64_encode(&sum.digest()));
	glib::base64_encode(text.as_bytes()).into()
}

fn heading(text: &str) -> gtk::Widget {
	let label = gtk::Label::builder().label(text).xalign(0.0).build();
	label.add_css_class("heading");
	label.upcast()
}

fn password_row(text: &str) -> (gtk::PasswordEntry, gtk::Widget) {
	let input = gtk::PasswordEntry::builder()
		.activates_default(true)
		.hexpand(true)
		.build();
	let label = gtk::Label::builder().label(text).xalign(0.0).width_chars(18).build();
	input.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
	let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
	row.append(&label);
	row.append(&input);
	(input, row.upcast())
}

impl ScriptEditor {
	/// File ▸ Set Permissions.
	pub async fn set_permissions(&self) {
		let script = |e: &ScriptEditor| {
			let tab = e.tab.upgrade()?;
			let pane = e.target(&tab)?;
			script_of(&tab, pane).map(|s| (tab, pane, s))
		};
		let Some((_, _, before)) = script(self) else { return };
		let mut access = before.access;
		let mut refused = false;
		let password = loop {
			let choices = [
				(ScriptAccess::Run, RUN),
				(ScriptAccess::View, VIEW),
				(ScriptAccess::All, "Unprotected"),
			];
			let buttons = choices.map(|(a, text)| (a, gtk::CheckButton::with_label(text)));
			let (first, first_row) = password_row("Password:");
			let (again, again_row) = password_row("Re-type Password:");
			let open = &buttons[2].1;
			for (_, b) in &buttons[..2] {
				b.set_group(Some(open));
			}
			for (a, b) in &buttons {
				b.set_active(*a == access);
			}
			for w in [&first, &again] {
				open.bind_property("active", w, "sensitive")
					.invert_boolean()
					.sync_create()
					.build();
			}
			let warning = gtk::Label::builder()
				.label("Warning: Passwords are not recoverable.")
				.xalign(0.0)
				.build();
			if refused {
				first.connect_map(|f| _ = f.grab_focus());
			}
			let mut rows = vec![heading("Permissions Level")];
			rows.extend(buttons.iter().map(|(_, b)| b.clone().upcast()));
			rows.extend([heading("Security"), first_row, again_row, warning.upcast()]);
			if !textsearch::form(&self.win, "Set Permissions", &[], &rows).await {
				return;
			}
			access = buttons.iter().find(|(_, b)| b.is_active()).map_or(access, |(a, _)| *a);
			let (one, two) = (first.text(), again.text());
			if access == ScriptAccess::All {
				break String::new();
			}
			if one.is_empty() && two.is_empty() && access == before.access {
				return;
			}
			let fault = if one.is_empty() {
				"The selected permission level requires a password."
			} else if one != two {
				"Password Entries do not match.\nPlease retry."
			} else {
				break digest(&one);
			};
			dialogs::error(&self.win, fault).await;
			refused = true;
		};
		let Some((tab, pane, now)) = script(self) else { return };
		if (now.access, now.password.as_deref().unwrap_or_default()) != (access, &password) {
			tab.apply(Edit::Lua {
				pane,
				edit: LuaEdit::SetAccess(access, password),
			});
		}
	}
}

/// Asks for the password of the protected script on `pane`, then opens it.
pub(super) async fn unlock(tab: DocTab, pane: PaneId) {
	let (Some(parent), Some(script)) = (tab.window(), script_of(&tab, pane)) else {
		return;
	};
	let view_only = script.access == ScriptAccess::View;
	let what = if view_only { "edit" } else { "open" };
	loop {
		let text = gtk::Label::builder()
			.label(format!("This document requires a password to {what}."))
			.xalign(0.0)
			.build();
		let (input, row) = password_row("Enter Password:");
		let mut rows = vec![text.upcast(), row];
		let only_view = Rc::new(Cell::new(false));
		if view_only {
			let view = gtk::Button::builder().label("View").halign(gtk::Align::Start).build();
			let chosen = only_view.clone();
			view.connect_clicked(move |b| {
				chosen.set(true);
				dialogs::close_window(b);
			});
			rows.push(view.upcast());
		}
		let ok = textsearch::form(&parent.win, "Password Protected", &[], &rows).await;
		if only_view.get() {
			show(&tab, pane, &script, false);
			return;
		}
		if !ok {
			return;
		}
		if script.password.as_ref().is_some_and(|p| *p == digest(&input.text())) {
			show(&tab, pane, &script, true);
			return;
		}
		dialogs::error(&parent.win, "The Password you entered was incorrect.").await;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn password_as_ti_keeps_it() {
		// From a document that TI's software saved.
		assert_eq!(digest("zzpass"), "NTRveWZ3dmRYYVZKT0FxdFBQeUlLTlU1NVVrPQA=");
	}
}
