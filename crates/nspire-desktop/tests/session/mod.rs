//! What ends the app from outside asks about unsaved documents first: a signal, and XFCE's session manager, played
//! here on the private bus.

use std::rc::Rc;

use gtk::gio::prelude::*;
use nspire_desktop::ui::session::watch;

use super::*;

/// The cases of this file, run after those of `gui.rs`.
pub(super) const TESTS: &[(&str, Test)] = &[("session_end", session_end)];

const NAME: &str = "org.xfce.SessionManager";
const CLIENT: &str = "/org/xfce/SessionClients/Test";
const CLIENT_INTERFACE: &str = "org.xfce.Session.Client";
const XML: &str = r#"<node>
	<interface name="org.xfce.Session.Manager"><method name="RegisterClient">
		<arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="out" type="o"/>
	</method></interface>
	<interface name="org.xfce.Session.Client">
		<method name="SetSmProperties"><arg direction="in" type="a{sv}"/></method>
		<method name="EndSessionResponse"><arg direction="in" type="b"/><arg direction="in" type="s"/></method>
	</interface>
</node>"#;

type Calls = Rc<RefCell<Vec<String>>>;

/// A session manager that notes the calls it gets.
fn manager() -> Result<(gio::DBusConnection, Calls), String> {
	let text = |e: glib::Error| e.to_string();
	let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").map_err(|e| e.to_string())?;
	let flags = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
	let bus = gio::DBusConnection::for_address_sync(&address, flags, None, gio::Cancellable::NONE).map_err(text)?;
	let node = gio::DBusNodeInfo::for_xml(XML).map_err(text)?;
	let calls = Calls::default();
	for (path, interface) in [
		("/org/xfce/SessionManager", "org.xfce.Session.Manager"),
		(CLIENT, CLIENT_INTERFACE),
	] {
		let seen = calls.clone();
		bus.register_object(path, &node.lookup_interface(interface).ok_or("interface")?)
			.method_call(move |_, _, _, _, method, args, call| {
				seen.borrow_mut().push(format!("{method}{}", args.print(false)));
				let path = glib::variant::ObjectPath::try_from(CLIENT).expect("path");
				call.return_value((method == "RegisterClient").then(|| (path,).to_variant()).as_ref());
			})
			.build()
			.map_err(text)?;
	}
	gio::bus_own_name_on_connection(&bus, NAME, gio::BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
	Ok((bus, calls))
}

/// A signal asks as closing the window does. At a logout the question has no Cancel, for nothing stops the logout: it
/// comes back until it is answered, and the session manager gets its answer only then.
fn session_end(c: &Ctx) -> Result<(), String> {
	let (bus, calls) = manager()?;
	let called = |what: &str| calls.borrow().iter().filter(|m| m.starts_with(what)).count();
	watch(&c.w);
	c.wait("registered", || called("SetSmProperties") == 1)?;
	check(
		calls.borrow()[0].contains("com.mattfor.NspireDesktop") && calls.borrow()[1].contains("SmRestartStyleHint"),
		|| format!("{calls:?}"),
	)?;
	let path = c.docs.join("session.tns");
	let t = c.w.new_document();
	t.insert_app(NewApp::Notes);
	c.wait("Notes page", || t.notes_view().is_some())?;
	c.w.save_tab_to(&t, &path)?;
	// Typed just before: not in the document yet.
	t.notes_view().ok_or("notes")?.buffer().insert_at_cursor("typed");
	check(!t.dirty(), || "the text is in the document already".into())?;
	std::process::Command::new("kill")
		.args(["-TERM", &std::process::id().to_string()])
		.status()
		.map_err(|e| e.to_string())?;
	c.h.answer("Save Document", "Cancel")?;
	check(t.dirty() && !c.w.tabs().is_empty(), || "closed after Cancel".into())?;

	let emit = |signal: &str, arg: Option<glib::Variant>| {
		bus.emit_signal(None, CLIENT, CLIENT_INTERFACE, signal, arg.as_ref())
			.map_err(|e| e.to_string())
	};
	emit("QueryEndSession", Some((1u32,).to_variant()))?;
	let (question, _) = c.h.dialog("Save Document", 10)?;
	check(find_button(question.upcast_ref(), "Cancel").is_none(), || {
		"a Cancel that cannot stop the logout".into()
	})?;
	question.close();
	drop(question);
	c.h.pump(500);
	check(called("EndSessionResponse") == 0, || {
		"answered before the user did".into()
	})?;
	c.h.answer("Save Document", "Yes")?;
	c.wait("the answer to the session manager", || {
		called("EndSessionResponse(true") == 1
	})?;
	let saved = std::fs::read(&path).map_err(|e| e.to_string())?;
	check(!t.dirty() && Document::open(&saved).is_ok(), || "not saved".into())?;
	// Another program stopped the logout: the app goes on, and with nothing unsaved the next one asks nothing.
	emit("CancelEndSession", None)?;
	emit("QueryEndSession", Some((1u32,).to_variant()))?;
	c.wait("the second answer", || called("EndSessionResponse(true") == 2)?;
	check(c.h.window("Save Document").is_none() && c.w.win.is_visible(), || {
		"a question about a saved document".into()
	})?;
	drop(t);
	c.w.activate("close-document");
	c.wait("closed", || c.w.tabs().is_empty())
}
