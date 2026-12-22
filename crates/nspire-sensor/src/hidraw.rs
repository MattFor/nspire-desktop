//! Linux: the kernel's `usbhid` driver gives every sensor a `/dev/hidrawN` node.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::{Error, Kind, Place, Port, Report, Transport, VENDOR};

/// The sensors among the nodes that sysfs lists under `class`.
pub fn devices(class: &Path) -> Vec<Port> {
	let mut found: Vec<Port> = fs::read_dir(class)
		.into_iter()
		.flatten()
		.flatten()
		.filter_map(|e| {
			let about = fs::read_to_string(e.path().join("device/uevent")).ok()?;
			Some(Port {
				kind: kind(&about)?,
				place: Place::Node(Path::new("/dev").join(e.file_name())),
			})
		})
		.collect();
	found.sort_by_key(|p| format!("{:?}", p.place));
	found
}

/// The device a `HID_ID=0003:000008F7:00000002` line names: bus, vendor, product.
fn kind(uevent: &str) -> Option<Kind> {
	let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
	let mut parts = id.split(':').map(|p| u32::from_str_radix(p, 16).ok());
	let (_, vendor, product) = (parts.next()??, parts.next()??, parts.next()??);
	if vendor != u32::from(VENDOR) {
		return None;
	}
	Kind::of(u16::try_from(product).ok()?)
}

/// An open node.
pub struct Node(File);

/// How long a node in use is waited for: the reader before may still be opening a Go!Link.
const PATIENCE: Duration = Duration::from_secs(10);

impl Node {
	pub fn open(path: &Path) -> Result<Self, Error> {
		let file = OpenOptions::new().read(true).write(true).open(path)?;
		lock(&file, PATIENCE)?;
		Ok(Self(file))
	}
}

/// Takes the node for this reader alone: the commands of two would end each other's runs.
fn lock(file: &File, patience: Duration) -> Result<(), Error> {
	let end = Instant::now() + patience;
	loop {
		match file.try_lock() {
			Ok(()) => return Ok(()),
			Err(TryLockError::WouldBlock) if Instant::now() < end => sleep(Duration::from_millis(50)),
			Err(TryLockError::WouldBlock) => return Err(Error::Busy),
			Err(TryLockError::Error(e)) => return Err(e.into()),
		}
	}
}

impl Transport for Node {
	fn send(&mut self, command: Report) -> io::Result<()> {
		// hidraw wants the report's number first; 0 stands for a device without numbers.
		let mut numbered = [0; 9];
		numbered[1..].copy_from_slice(&command);
		match self.0.write(&numbered)? {
			8.. => Ok(()),
			_ => Err(io::ErrorKind::WriteZero.into()),
		}
	}

	fn receive(&mut self, timeout: Duration) -> io::Result<Option<Report>> {
		let wait = Timespec::try_from(timeout).ok();
		let mut fds = [PollFd::new(&self.0, PollFlags::IN)];
		match poll(&mut fds, wait.as_ref()) {
			// The caller asks again after a signal.
			Ok(0) | Err(rustix::io::Errno::INTR) => return Ok(None),
			other => other?,
		};
		if !fds[0].revents().contains(PollFlags::IN) {
			return Err(io::ErrorKind::NotConnected.into());
		}
		let mut report = [0; 8];
		match self.0.read(&mut report)? {
			0 => Err(io::ErrorKind::NotConnected.into()),
			// The rest of a short report is zero, and its reader refuses it.
			_ => Ok(Some(report)),
		}
	}
}

#[cfg(test)]
mod tests {
	use std::os::fd::OwnedFd;
	use std::os::unix::net::UnixStream;

	use super::*;
	use crate::Sensor;
	use crate::sim::{Curve, Device};

	#[test]
	fn finds_the_sensors_among_the_hid_devices() {
		let uevent = |id: &str| format!("DRIVER=hid-generic\nHID_ID={id}\nHID_NAME=Some Device\n");
		assert_eq!(kind(&uevent("0003:000008F7:00000002")), Some(Kind::Temp));
		assert_eq!(kind(&uevent("0003:000008F7:00000004")), Some(Kind::Motion));
		for other in ["0003:000008F7:00000008", "0003:00000451:0000E022", "0003", "x:y:z"] {
			assert_eq!(kind(&uevent(other)), None, "{other}");
		}
	}

	/// A plain file stands for the node.
	#[test]
	fn one_reader_holds_a_node() {
		let path = std::env::temp_dir().join(format!("nspire-sensor-node-{}", std::process::id()));
		File::create(&path).expect("file");
		let first = Node::open(&path).expect("first");
		let second = File::open(&path).expect("second");
		assert!(matches!(lock(&second, Duration::from_millis(60)), Err(Error::Busy)));
		let closes = std::thread::spawn(move || {
			sleep(Duration::from_millis(80));
			drop(first);
		});
		lock(&second, Duration::from_secs(20)).expect("free again");
		closes.join().expect("thread");
		fs::remove_file(&path).expect("clean up");
	}

	/// A socket stands for the node; it ends when the device is unplugged.
	#[test]
	fn a_node_carries_the_reports_of_a_device() {
		let (ours, mut theirs) = UnixStream::pair().expect("sockets");
		let device = std::thread::spawn(move || {
			let mut device = Device::new(Curve::Cooling);
			let mut sent = 0;
			theirs
				.set_read_timeout(Some(Duration::from_millis(1)))
				.expect("timeout");
			while sent < 10 {
				let mut command = [0xFF; 16];
				if let Ok(n) = theirs.read(&mut command) {
					assert_eq!((n, command[0]), (9, 0), "a report number, then 8 bytes");
					device
						.send(command[1..9].try_into().expect("8 bytes"))
						.expect("command");
				}
				while let Ok(Some(r)) = device.receive(Duration::from_millis(100)) {
					sent += usize::from(r[0] == 1);
					theirs.write_all(&r).expect("report");
					if sent == 10 {
						break;
					}
				}
			}
		});
		let node = Node(File::from(OwnedFd::from(ours)));
		let mut sensor = Sensor::open(Kind::Temp, node).expect("open");
		sensor.start(0.5).expect("start");
		let mut got = 0;
		let end = loop {
			match sensor.next(Duration::from_millis(500)) {
				Ok(r) => got += u32::from(r.is_some()),
				Err(e) => break e,
			}
		};
		assert_eq!(got, 10);
		assert!(matches!(end, crate::Error::Io(_)), "{end:?}");
		device.join().expect("device");
	}
}
