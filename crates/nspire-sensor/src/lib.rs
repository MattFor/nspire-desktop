//! Vernier's Go! sensors on a USB port, without widgets: Go!Temp, Go!Link with an analog sensor, and Go!Motion.
//! TI sells the same devices as EasyTemp, EasyLink and CBR 2.
//!
//! [`devices`] lists what is plugged in, [`Port::open`] opens one, and [`Stream`] reads it on a thread of its own.
//! [`sim`] answers with the same bytes as a real device.
//!
//! Experimental: tested with the simulated sensor only, not yet with a real one. The protocol is the one Vernier
//! publishes with its GoIO SDK (BSD licence); no code comes from there.

mod device;
#[cfg(target_os = "linux")]
mod hidraw;
mod memory;
pub mod sim;
mod stream;

use std::path::PathBuf;
use std::time::Duration;
use std::{fmt, io};

pub use device::{Reading, Sensor};
pub use memory::{Equation, Memory, Page};
pub use stream::{Event, Stream};

/// One HID report: every packet in both directions has this size.
pub type Report = [u8; 8];

/// Vernier's USB vendor id.
pub const VENDOR: u16 = 0x08F7;

/// Carries reports to and from a device.
pub trait Transport: Send {
	/// Sends a command.
	fn send(&mut self, command: Report) -> io::Result<()>;
	/// The next report, or `None` when none comes within `timeout`. An error means that the device is gone.
	fn receive(&mut self, timeout: Duration) -> io::Result<Option<Report>>;
}

impl Transport for Box<dyn Transport> {
	fn send(&mut self, command: Report) -> io::Result<()> {
		(**self).send(command)
	}

	fn receive(&mut self, timeout: Duration) -> io::Result<Option<Report>> {
		(**self).receive(timeout)
	}
}

/// The devices this crate speaks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
	/// Go!Temp, a thermometer.
	Temp,
	/// Go!Link, the interface for one analog sensor.
	Link,
	/// Go!Motion, a motion detector.
	Motion,
}

impl Kind {
	/// The device with this product id of [`VENDOR`]. 0018 is the second revision of Go!Temp.
	pub fn of(product: u16) -> Option<Self> {
		match product {
			0x0002 | 0x0018 => Some(Self::Temp),
			0x0003 => Some(Self::Link),
			0x0004 => Some(Self::Motion),
			_ => None,
		}
	}

	/// Vernier's name.
	pub fn name(self) -> &'static str {
		match self {
			Self::Temp => "Go!Temp",
			Self::Link => "Go!Link",
			Self::Motion => "Go!Motion",
		}
	}

	/// Seconds per tick of the device's clock, then the fewest and the most ticks between two readings.
	const fn clock(self) -> (f64, u32, u32) {
		match self {
			Self::Temp => (0.000_128, 3906, 0xFF_FFFF),
			Self::Link => (0.001, 5, 0xFFFF),
			Self::Motion => (0.001, 20, 180_000),
		}
	}

	/// The shortest time between two readings, in seconds.
	pub fn fastest(self) -> f64 {
		let (tick, least, _) = self.clock();
		tick * f64::from(least)
	}
}

/// Where a device is.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
	/// A hidraw node.
	Node(PathBuf),
	/// A simulated device.
	Simulated(sim::Curve),
}

/// A device that can be opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Port {
	/// What it is.
	pub kind: Kind,
	/// Where it is.
	pub place: Place,
}

impl Port {
	/// Opens the device and asks it what it measures. Blocks: Go!Link needs up to six seconds after it is plugged in,
	/// and a device that was just in use is waited for.
	pub fn open(&self) -> Result<Sensor<Box<dyn Transport>>, Error> {
		let transport: Box<dyn Transport> = match &self.place {
			#[cfg(target_os = "linux")]
			Place::Node(path) => Box::new(hidraw::Node::open(path)?),
			#[cfg(not(target_os = "linux"))]
			Place::Node(_) => return Err(Error::Io(io::ErrorKind::Unsupported.into())),
			Place::Simulated(curve) => Box::new(sim::Device::live(*curve)),
		};
		Sensor::open(self.kind, transport)
	}
}

/// The devices that are plugged in now. Opens none of them.
pub fn devices() -> Vec<Port> {
	#[cfg(target_os = "linux")]
	return hidraw::devices(std::path::Path::new("/sys/class/hidraw"));
	#[cfg(not(target_os = "linux"))]
	Vec::new()
}

/// Why a sensor gives no readings.
#[derive(Debug)]
pub enum Error {
	/// The device was unplugged, or the system refused it.
	Io(io::Error),
	/// The device stopped answering.
	Silent,
	/// The device refused a command: the command, then its status.
	Refused(u8, u8),
	/// No sensor is plugged into the Go!Link, or one that cannot say what it is.
	NoSensor,
	/// The sensor's memory does not hold together.
	Memory,
	/// Another sensor was plugged into the Go!Link.
	Changed,
	/// Another program, or another part of this one, holds the device.
	Busy,
	/// No time above 0 between two readings.
	Interval,
}

impl From<io::Error> for Error {
	fn from(e: io::Error) -> Self {
		Self::Io(e)
	}
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => {
				f.write_str("This user may not open the sensor. The udev rule of nspire-driver allows it.")
			}
			Self::Io(_) => f.write_str("The sensor was disconnected."),
			Self::Silent => f.write_str("The sensor stopped answering."),
			Self::Refused(_, 0x3A) => f.write_str("The sensor needs new batteries."),
			Self::Refused(command, status) => {
				write!(f, "The sensor refused a command ({command:02X}, status {status:02X}).")
			}
			Self::NoSensor => f.write_str("The Go!Link finds no sensor that says what it is."),
			Self::Memory => f.write_str("The description stored in the sensor is damaged."),
			Self::Changed => f.write_str("Another sensor was plugged in."),
			Self::Busy => f.write_str("Another program uses the sensor."),
			Self::Interval => f.write_str("The time between two readings must be greater than 0."),
		}
	}
}

impl std::error::Error for Error {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::Io(e) => Some(e),
			_ => None,
		}
	}
}
