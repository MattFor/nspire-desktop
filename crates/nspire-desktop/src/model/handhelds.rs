//! The connected handhelds as the app tracks them: hotplug events applied to a list, the poll diff used when
//! the daemon is not running, and the labels the handheld pane shows.

use nspire_link::DeviceInfo;
use nspired::{DeviceEvent, DeviceState, DeviceSummary};

/// One connected handheld.
#[derive(Clone, Debug)]
pub struct Handheld {
	/// What the daemon or USB enumeration says.
	pub summary: DeviceSummary,
	/// Device information, once the handheld has been opened.
	pub info: Option<DeviceInfo>,
	/// Why it cannot be used (opening failed, permission fix), if so.
	pub problem: Option<String>,
}

impl Handheld {
	/// USB port, the key of the list.
	pub fn port(&self) -> &str {
		&self.summary.port
	}

	/// Name from the device information, else the summary's.
	pub fn name(&self) -> &str {
		self.info.as_ref().map_or(&self.summary.name, |i| &i.name)
	}

	/// The calculator ID, when known.
	pub fn id(&self) -> Option<&str> {
		self.info.as_ref().map(|i| i.id.as_str()).or(self.summary.id.as_deref())
	}
}

/// Whether the app should open a handheld in this state.
pub fn openable(state: DeviceState) -> bool {
	matches!(
		state,
		DeviceState::Ready | DeviceState::Opening | DeviceState::Available
	)
}

/// The text a handheld in an unusable state shows instead of its files.
pub fn state_problem(s: &DeviceSummary) -> Option<String> {
	let fallback = |m: &str| s.message.clone().unwrap_or_else(|| m.to_owned());
	match s.state {
		DeviceState::Ready | DeviceState::Opening | DeviceState::Available => None,
		DeviceState::PermissionDenied => Some(s.message.clone().unwrap_or_else(|| nspired::permission_fix(&s.port))),
		DeviceState::Leased => Some("The handheld is in use by TI's software (through the Wine bridge).".to_owned()),
		DeviceState::Busy => Some(fallback("The handheld is in use by another program.")),
		DeviceState::Failed => Some(fallback("The handheld could not be opened.")),
	}
}

/// What applying an event changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
	/// A new handheld at this index.
	Added(usize),
	/// The handheld at this index changed.
	Updated(usize),
	/// The handheld on this port left.
	Removed(String),
	/// Nothing.
	None,
}

/// Apply a hotplug event. `Added` for a known port counts as `Changed` (a watch restarts with `Added` events).
pub fn apply(list: &mut Vec<Handheld>, ev: DeviceEvent) -> Change {
	let pos = list.iter().position(|h| h.summary.port == ev.device().port);
	match (ev, pos) {
		(DeviceEvent::Added(s) | DeviceEvent::Changed(s), Some(i)) => {
			let h = &mut list[i];
			if h.summary == s {
				return Change::None;
			}
			if s.id.is_some() && h.summary.id.is_some() && s.id != h.summary.id {
				// Another calculator on the same port.
				h.info = None;
			}
			h.problem = state_problem(&s);
			h.summary = s;
			Change::Updated(i)
		}
		(DeviceEvent::Added(s) | DeviceEvent::Changed(s), None) => {
			list.push(Handheld {
				problem: state_problem(&s),
				summary: s,
				info: None,
			});
			Change::Added(list.len() - 1)
		}
		(DeviceEvent::Removed(s), Some(i)) => {
			list.remove(i);
			Change::Removed(s.port)
		}
		(DeviceEvent::Removed(_), None) => Change::None,
	}
}

/// The events that turn the poll result `old` into `new`, by port.
pub fn diff(old: &[DeviceSummary], new: &[DeviceSummary]) -> Vec<DeviceEvent> {
	let mut out: Vec<DeviceEvent> = old
		.iter()
		.filter(|o| !new.iter().any(|n| n.port == o.port))
		.map(|o| DeviceEvent::Removed(o.clone()))
		.collect();
	for n in new {
		match old.iter().find(|o| o.port == n.port) {
			None => out.push(DeviceEvent::Added(n.clone())),
			Some(o) if o != n => out.push(DeviceEvent::Changed(n.clone())),
			Some(_) => {}
		}
	}
	out
}

/// Row labels: the handheld's name, with the last four characters of its ID when names repeat (TI's
/// `TI-Nspire™ CAS (...0189)`), or its port when the ID is unknown.
pub fn labels(list: &[Handheld]) -> Vec<String> {
	list.iter()
		.map(|h| {
			if list.iter().filter(|o| o.name() == h.name()).count() < 2 {
				return h.name().to_owned();
			}
			let tag = h.id().map_or_else(
				|| h.port().to_owned(),
				|id| {
					format!(
						"...{}",
						id.chars()
							.skip(id.chars().count().saturating_sub(4))
							.collect::<String>()
					)
				},
			);
			format!("{} ({tag})", h.name())
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn s(port: &str, name: &str, id: Option<&str>, state: DeviceState) -> DeviceSummary {
		DeviceSummary {
			id: id.map(Into::into),
			port: port.into(),
			name: name.into(),
			model: None,
			os_version: None,
			state,
			message: None,
			mount: None,
			product_id: 0xE022,
		}
	}

	#[test]
	fn events() {
		let mut list = Vec::new();
		let a = s("usb:1-1", "A", Some("1004AB0189"), DeviceState::Opening);
		assert_eq!(apply(&mut list, DeviceEvent::Added(a.clone())), Change::Added(0));
		assert_eq!(apply(&mut list, DeviceEvent::Added(a.clone())), Change::None);
		let ready = DeviceSummary {
			state: DeviceState::Ready,
			..a.clone()
		};
		assert_eq!(apply(&mut list, DeviceEvent::Changed(ready)), Change::Updated(0));
		assert_eq!(list[0].summary.state, DeviceState::Ready);
		let denied = s("usb:1-2", "B", None, DeviceState::PermissionDenied);
		assert_eq!(apply(&mut list, DeviceEvent::Added(denied.clone())), Change::Added(1));
		assert!(list[1].problem.as_deref().unwrap().contains("udev"));
		assert_eq!(
			apply(&mut list, DeviceEvent::Removed(a)),
			Change::Removed("usb:1-1".into())
		);
		assert_eq!(list.len(), 1);
		assert_eq!(
			apply(
				&mut list,
				DeviceEvent::Removed(s("usb:9-9", "", None, DeviceState::Ready))
			),
			Change::None
		);
	}

	#[test]
	fn polling_diff() {
		let a = s("usb:1-1", "A", None, DeviceState::Available);
		let b = s("usb:1-2", "B", None, DeviceState::Available);
		let b2 = s("usb:1-2", "B", None, DeviceState::PermissionDenied);
		assert_eq!(diff(&[], std::slice::from_ref(&a)), [DeviceEvent::Added(a.clone())]);
		assert_eq!(diff(std::slice::from_ref(&a), std::slice::from_ref(&a)), []);
		assert_eq!(
			diff(&[a.clone(), b], std::slice::from_ref(&b2)),
			[DeviceEvent::Removed(a), DeviceEvent::Changed(b2)]
		);
	}

	#[test]
	fn row_labels() {
		let h = |port: &str, name: &str, id: Option<&str>| Handheld {
			summary: s(port, name, id, DeviceState::Ready),
			info: None,
			problem: None,
		};
		assert_eq!(labels(&[h("usb:1-1", "CX II", Some("1004AB0189"))]), ["CX II"]);
		let two = [
			h("usb:1-1", "CX II", Some("1004AB0189")),
			h("usb:1-2", "CX II", None),
			h("usb:1-3", "Other", None),
		];
		assert_eq!(labels(&two), ["CX II (...0189)", "CX II (usb:1-2)", "Other"]);
	}

	#[test]
	fn problems() {
		assert_eq!(state_problem(&s("p", "A", None, DeviceState::Ready)), None);
		assert!(
			state_problem(&s("usb:3-1", "A", None, DeviceState::PermissionDenied))
				.unwrap()
				.contains("usb:3-1")
		);
		assert!(
			state_problem(&s("p", "A", None, DeviceState::Leased))
				.unwrap()
				.contains("Wine")
		);
		assert!(openable(DeviceState::Available));
		assert!(!openable(DeviceState::Leased));
	}
}
