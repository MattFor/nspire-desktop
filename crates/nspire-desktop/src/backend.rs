//! Where handhelds come from. The app uses [`Nspired`]: the daemon's hotplug stream and connections when it
//! runs, USB polling and direct USB connections when it does not. Tests implement [`Backend`] over simulated
//! calculators.

use std::time::Duration;

use nspire_link::Calculator;
use nspired::{ConnectError, DeviceEvent, DeviceSummary, Selector};

/// A stream of hotplug events.
pub type Events = Box<dyn Iterator<Item = nspire_link::Result<DeviceEvent>> + Send>;

/// The source of handhelds. Every method blocks; the app calls them on worker threads only.
pub trait Backend: Send + Sync {
	/// Hotplug events (the first ones describe what is already connected). `Err` when nothing watches (no
	/// daemon): the app then polls [`Backend::list`].
	fn watch(&self) -> Result<Events, ConnectError>;

	/// The handhelds connected now.
	fn list(&self) -> Result<Vec<DeviceSummary>, ConnectError>;

	/// Open the handheld on this USB port.
	fn open(&self, port: &str) -> Result<Box<dyn Calculator>, ConnectError>;

	/// How often [`Backend::list`] is polled while [`Backend::watch`] fails.
	fn poll_interval(&self) -> Duration {
		Duration::from_secs(2)
	}

	/// Where Check for OS Update looks: TI's feed (tests use a local server).
	fn os_updates(&self) -> nspire_update::Client {
		nspire_update::Client::new()
	}
}

/// `nspired`: the daemon when it runs, USB directly otherwise.
#[derive(Debug, Default)]
pub struct Nspired;

impl Backend for Nspired {
	fn watch(&self) -> Result<Events, ConnectError> {
		Ok(Box::new(nspired::watch()?))
	}

	fn list(&self) -> Result<Vec<DeviceSummary>, ConnectError> {
		nspired::list_devices()
	}

	fn open(&self, port: &str) -> Result<Box<dyn Calculator>, ConnectError> {
		nspired::connect(&Selector::Port(port.to_owned()))
	}
}
