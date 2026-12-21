//! The end of the login session: a logout, a shutdown or a signal asks about unsaved documents first, as closing the
//! window does.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

use super::window::{WeakWindow, Window};

/// XFCE's session manager. GTK speaks to it up to 4.18 only, and then agrees to the logout at once; the desktop
/// portal cannot hold a logout up there.
const MANAGER: &str = "org.xfce.SessionManager";
const MANAGER_PATH: &str = "/org/xfce/SessionManager";
const MANAGER_INTERFACE: &str = "org.xfce.Session.Manager";
const CLIENT_INTERFACE: &str = "org.xfce.Session.Client";
/// `SmRestartNever`: a saved session does not start the app at the next login.
const RESTART_NEVER: u8 = 3;

/// Closes `w`, with its questions, when the session or the system asks the app to end.
pub fn watch(w: &Window) {
	let (tx, rx) = async_channel::unbounded();
	match signal_hook::iterator::Signals::new([SIGHUP, SIGINT, SIGTERM]) {
		Ok(mut signals) => {
			std::thread::spawn(move || signals.forever().all(|s| tx.send_blocking(s).is_ok()));
		}
		Err(e) => glib::g_warning!("nspire-desktop", "signals end the app without a question: {e}"),
	}
	let weak = w.downgrade();
	glib::spawn_future_local(async move {
		while rx.recv().await.is_ok() {
			let Some(w) = weak.upgrade() else { return };
			w.win.close();
		}
	});
	let weak = w.downgrade();
	glib::spawn_future_local(async move {
		// Other desktops: `Window::hold_session`.
		if let Err(e) = register(weak).await {
			glib::g_debug!("nspire-desktop", "no XFCE session: {e}");
		}
	});
}

/// Registers with XFCE's session manager. It asks every client before the session ends and waits up to a minute for the
/// answer; nothing the client says stops the logout.
async fn register(weak: WeakWindow) -> Result<(), glib::Error> {
	let bus = gio::bus_get_future(gio::BusType::Session).await?;
	let call = |path: &str, interface: &str, method: &str, args: &glib::Variant| {
		let flags = gio::DBusCallFlags::NO_AUTO_START;
		bus.call_future(Some(MANAGER), path, interface, method, Some(args), None, flags, -1)
	};
	let args = (super::APP_ID, "").to_variant();
	let reply = call(MANAGER_PATH, MANAGER_INTERFACE, "RegisterClient", &args).await?;
	let client = reply.child_value(0).str().unwrap_or_default().to_owned();
	let properties = glib::VariantDict::new(None);
	properties.insert("SmRestartStyleHint", RESTART_NEVER);
	let args = glib::Variant::tuple_from_iter([properties.end()]);
	call(&client, CLIENT_INTERFACE, "SetSmProperties", &args).await?;
	let answered = Rc::new(Cell::new(false));
	let _signals = bus.subscribe_to_signal(
		Some(MANAGER),
		Some(CLIENT_INTERFACE),
		None,
		Some(&client),
		None,
		gio::DBusSignalFlags::NONE,
		move |signal| {
			let Some(w) = weak.upgrade() else { return };
			let (bus, client) = (signal.connection.clone(), signal.object_path.to_owned());
			let agree = move || {
				bus.call_future(
					Some(MANAGER),
					&client,
					CLIENT_INTERFACE,
					"EndSessionResponse",
					Some(&(true, "").to_variant()),
					None,
					gio::DBusCallFlags::NO_AUTO_START,
					-1,
				)
			};
			match signal.signal_name {
				"QueryEndSession" => {
					let answered = answered.clone();
					glib::spawn_future_local(async move {
						w.win.present();
						answered.set(w.ask_unsaved(false).await);
						let _ = agree().await;
					});
				}
				"EndSession" => {
					glib::spawn_future_local(agree());
				}
				"CancelEndSession" => answered.set(false),
				"Stop" => {
					if answered.get() {
						w.end();
					} else {
						w.win.close();
					}
				}
				_ => {}
			}
		},
	);
	// The subscription lives as long as the app.
	std::future::pending().await
}
