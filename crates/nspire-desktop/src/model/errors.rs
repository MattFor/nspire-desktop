//! What the user is told when something fails: TI's messages (ui-reference 2.7, 5.3) chosen by operation and
//! error.

use std::io;
use std::path::Path;

use nspire_link::{Error, TransportError};
use nspired::ConnectError;

use super::files;
use super::names::{BAD_CHARS, NAME_EXISTS, PATH_TOO_LONG};
use super::transfer::CANCELED;

/// TI's generic link failure.
pub const COMM_FAILURE: &str =
	"Experienced a problem while communicating with the handheld.  A retry may be successful.";
/// TI's timeout / lost handheld message.
pub const NOT_RESPONDING: &str = "The handheld is not responding.";
/// TI's stale-listing message.
pub const NOT_FOUND: &str =
	"The file or folder was not found.\nPlease perform a \"refresh\" to update your File Browser.";
/// The empty handheld pane.
pub const NO_HANDHELD: &str = "No handheld selected... please connect a handheld";
/// The handheld pane when the connectivity layer failed.
pub const NO_CONNECTIVITY: &str = "Connectivity with TI-Nspire\u{2122} handhelds is unavailable";

/// Save As to a file that is open in another tab.
pub const OPEN_NAME: &str = "Cannot give a document the same name as an open document. Type a different name for the document you want to save.";

/// Save to a write-protected file.
pub fn read_only_file(path: &Path) -> String {
	format!(
		"This file is read only: {}.\nTo save a copy, click OK, and give the document a new name in the Save dialog box.",
		path.file_name().unwrap_or_default().to_string_lossy()
	)
}

/// The message for a document that could not be written to `path`.
pub fn save(path: &Path, e: &io::Error) -> String {
	use io::ErrorKind as K;
	match e.kind() {
		K::StorageFull | K::QuotaExceeded => computer(Op::Copy, e),
		K::PermissionDenied | K::ReadOnlyFilesystem if files::write_protected(path) => read_only_file(path),
		K::PermissionDenied | K::ReadOnlyFilesystem => format!(
			"This document cannot be saved because the folder is read-only:\n{}",
			path.parent().unwrap_or(path).display()
		),
		_ => format!("The document could not be saved.\n{e}"),
	}
}

/// The message for a document that could not be read.
pub fn document(e: &nspire_doc::Error) -> String {
	match e {
		nspire_doc::Error::Tns(nspire_tns::Error::Protected { .. }) => {
			"The document is protected. Nspire Desktop does not open protected documents.".into()
		}
		_ => format!("The document could not be opened.\n{e}"),
	}
}

/// The operation that failed; it picks the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
	/// Listing a folder.
	List,
	/// Computer → handheld.
	Send,
	/// Handheld → computer.
	Receive,
	/// Within a handheld, or computer → computer.
	Copy,
	/// Deleting a file (`false`) or folder (`true`).
	Delete(bool),
	/// Rename.
	Rename,
	/// New Folder.
	MakeDir,
	/// Screen capture.
	Capture,
	/// OS installation; `extra_kb` is how much storage is missing when the handheld is full.
	InstallOs {
		/// KB to free.
		extra_kb: u64,
	},
	/// Reading handheld information.
	Info,
}

fn too_long(why: &str) -> bool {
	why.contains("too long") || why.contains("too large") || why.contains("longer than")
}

/// The message for a handheld error.
pub fn handheld(op: Op, e: &Error) -> String {
	let s = match (op, e) {
		(_, Error::Transport(TransportError::PermissionDenied(fix))) => return fix.clone(),
		(_, Error::Transport(TransportError::Timeout | TransportError::Disconnected)) => NOT_RESPONDING,
		(Op::Capture, _) => "Communication error.  Unable to capture a screen from the handheld.",
		// The driver's words for a cancelled send that the handheld did not answer.
		(Op::Send, Error::Transport(TransportError::Io(m))) if m.starts_with("cancelled during the upload") => {
			UNCONFIRMED
		}
		(Op::Send, Error::Transport(TransportError::Io(m))) if m.starts_with("cancelled while waiting") => CANCELED,
		(Op::InstallOs { extra_kb }, Error::StorageFull) => {
			return format!(
				"The handheld storage space is not large enough for the OS update.\nPlease delete documents to free up an additional {extra_kb}KB."
			);
		}
		(Op::InstallOs { .. }, Error::Busy(_) | Error::CalculatorBusy(_)) => {
			"The handheld is busy and cannot install an operating system at this time."
		}
		(Op::InstallOs { .. }, Error::Refused(why)) if why.contains("downgrade") => {
			"You cannot install a version of the OS that is older than the currently installed version."
		}
		(Op::InstallOs { .. }, Error::Refused(why)) if why.contains("type") => {
			"Wrong handheld type for the OS being sent."
		}
		// The driver's "install OS: battery too low" (the handheld's code 08); not TI's wording.
		(Op::InstallOs { .. }, Error::Refused(why)) if why.contains("battery") => {
			"The handheld's battery is too low to install the OS. Charge the handheld and try again."
		}
		(Op::InstallOs { .. }, Error::Refused(_)) => {
			"The operating system file is corrupt or invalid.\nPlease go to education.ti.com to get a new OS file."
		}
		(_, Error::Busy(_)) => "The handheld is in use by another program. Try again when it is free.",
		// The handheld's own answer: the request reached it.
		(_, Error::CalculatorBusy(_)) => "The handheld is busy. Try again when it is free.",
		// The driver's reason, such as a document name that ends Press-to-Test (a daemon older than NotAllowed
		// sends that as Refused).
		(Op::Send | Op::Copy, Error::NotAllowed(why) | Error::Refused(why)) => {
			return format!("The file could not be transferred.\n{why}");
		}
		(_, Error::NotAllowed(why)) => return why.clone(),
		(Op::List, Error::NotFound(_)) => {
			"The folder was not found.\nPlease perform a \"refresh\" to update your File Browser."
		}
		(Op::Send, Error::NotFound(_)) => {
			"The file could not be transferred.\nThe destination folder no longer exists on the handheld."
		}
		(Op::Receive, Error::NotFound(_)) => {
			"The file could not be transferred because the file no longer exists on the handheld."
		}
		(Op::Copy, Error::NotFound(_)) => {
			"The file could not be copied because the source file no longer exists.\nRefresh the file browser."
		}
		(Op::Rename, Error::NotFound(_)) => {
			"The file or folder could not be renamed.  Make sure that the file or folder still exists."
		}
		(_, Error::NotFound(_)) => NOT_FOUND,
		(Op::Rename | Op::MakeDir, Error::AlreadyExists(_)) => NAME_EXISTS,
		(Op::Rename, Error::StorageFull) => {
			"The file or folder cannot be renamed because the handheld storage space is full."
		}
		(_, Error::StorageFull) => "The transfer cannot be completed because the handheld storage space is full.",
		(Op::Rename, Error::InvalidPath(why)) if too_long(why) => PATH_TOO_LONG,
		(Op::Rename, Error::InvalidPath(_)) => BAD_CHARS,
		(Op::MakeDir, _) => "The folder could not be created.",
		(Op::Send | Op::Copy, Error::InvalidPath(why)) if too_long(why) => {
			"The transfer cannot be completed because the handheld destination file path is too long. "
		}
		(Op::Send | Op::Copy, Error::InvalidPath(_)) => {
			"The file could not be transferred.  The file name is invalid on the destination."
		}
		(Op::Delete(true), _) => "The folder could not be deleted.",
		(Op::Delete(false), _) => "The file could not be deleted.\nMake sure the file is not write protected.",
		_ => COMM_FAILURE,
	};
	s.to_owned()
}

/// The message for a computer-side error (`op` as seen from the computer: `Receive` writes, `Send` reads).
pub fn computer(op: Op, e: &io::Error) -> String {
	use io::ErrorKind as K;
	// ENAMETOOLONG, EINVAL, EILSEQ: names the computer's filesystem refuses.
	let bad_name = matches!(e.raw_os_error(), Some(36 | 22 | 84));
	let s = match (op, e.kind()) {
		(_, K::StorageFull | K::QuotaExceeded) => {
			"The destination location is full. Please choose a different location."
		}
		(Op::Receive, _) if bad_name => {
			"The transfer cannot be completed.  The computer does not support\none or more characters in the name or the file path is too long."
		}
		(Op::Receive | Op::Send, _) => {
			"The transfer cannot be completed because the computer file or folder could not be accessed."
		}
		(Op::Rename | Op::MakeDir, K::AlreadyExists) => NAME_EXISTS,
		(Op::Rename, _) => {
			"The file or folder could not be renamed.\nMake sure that it exists and that the new name is unique,\ncontains valid characters and is not too long."
		}
		(Op::MakeDir, _) => "The folder could not be created.",
		(Op::Delete(true), _) => "The folder could not be deleted.",
		(Op::Delete(false), _) => "The file could not be deleted.\nMake sure the file is not write protected.",
		(Op::List, _) => "This drive or folder is not accessible through this application. ",
		_ => {
			"The file could not be copied to the specified location.\nMake sure the file exists, is readable, and the destination file path is not too long."
		}
	};
	s.to_owned()
}

/// A cancelled send of which the handheld said nothing for 2 s.
pub const UNCONFIRMED: &str = "Operation was canceled, but the handheld did not confirm the file.\nCheck the file on \
	the handheld before you delete other copies of it.";

/// The message for a handheld that could not be opened.
pub fn connect(e: &ConnectError) -> String {
	match e {
		ConnectError::PermissionDenied(fix) => fix.clone(),
		ConnectError::Busy(_) => "The handheld is in use by another program. Try again when it is free.".to_owned(),
		ConnectError::Link(e) => handheld(Op::Info, e),
		ConnectError::NoDevice | ConnectError::NotFound { .. } => NOT_RESPONDING.to_owned(),
		e => format!("{COMM_FAILURE}\n({e})"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_busy_handheld_is_named_with_a_retry() {
		let busy = Error::CalculatorBusy("write /a.tns: the calculator is busy".into());
		assert_eq!(
			handheld(Op::Send, &busy),
			"The handheld is busy. Try again when it is free."
		);
		assert_eq!(
			handheld(Op::InstallOs { extra_kb: 0 }, &busy),
			"The handheld is busy and cannot install an operating system at this time."
		);
	}

	#[test]
	fn a_send_that_was_cut_off_is_named() {
		let io = |m: &str| Error::Transport(TransportError::Io(m.into()));
		let cut = io("cancelled during the upload: the calculator did not confirm /a.tns, look at that document there");
		assert_eq!(handheld(Op::Send, &cut), UNCONFIRMED);
		assert_eq!(
			handheld(Op::Send, &io("cancelled while waiting for the calculator")),
			CANCELED
		);
	}

	#[test]
	fn link_errors() {
		let nf = Error::NotFound("/a.tns".into());
		assert_eq!(
			handheld(Op::List, &nf),
			"The folder was not found.\nPlease perform a \"refresh\" to update your File Browser."
		);
		assert!(handheld(Op::Receive, &nf).contains("no longer exists on the handheld"));
		assert!(handheld(Op::Delete(false), &nf).contains("refresh"));
		assert_eq!(handheld(Op::Rename, &Error::AlreadyExists("/a".into())), NAME_EXISTS);
		assert_eq!(handheld(Op::MakeDir, &Error::AlreadyExists("/a".into())), NAME_EXISTS);
		assert_eq!(
			handheld(Op::Send, &Error::StorageFull),
			"The transfer cannot be completed because the handheld storage space is full."
		);
		assert_eq!(
			handheld(Op::InstallOs { extra_kb: 1234 }, &Error::StorageFull),
			"The handheld storage space is not large enough for the OS update.\nPlease delete documents to free up an additional 1234KB."
		);
		let timeout = Error::Transport(TransportError::Timeout);
		assert_eq!(handheld(Op::Send, &timeout), NOT_RESPONDING);
		assert_eq!(
			handheld(Op::Delete(true), &Error::NotEmpty("/d".into())),
			"The folder could not be deleted."
		);
		assert_eq!(
			handheld(Op::Rename, &Error::InvalidPath("x: path too long".into())),
			PATH_TOO_LONG
		);
		assert_eq!(
			handheld(Op::Rename, &Error::InvalidPath("x: forbidden".into())),
			BAD_CHARS
		);
		assert!(handheld(Op::Send, &Error::InvalidPath("x: path too long".into())).contains("too long"));
		assert_eq!(handheld(Op::Info, &Error::Protocol("bad".into())), COMM_FAILURE);
		assert!(handheld(Op::Capture, &Error::Protocol("bad".into())).contains("Unable to capture"));
		let fix = Error::Transport(TransportError::PermissionDenied("install the udev rule".into()));
		assert_eq!(handheld(Op::List, &fix), "install the udev rule");
	}

	#[test]
	fn os_install_errors() {
		let op = Op::InstallOs { extra_kb: 0 };
		let downgrade = Error::Refused("install OS: anti-downgrade protection refuses this OS version".into());
		assert!(handheld(op, &downgrade).starts_with("You cannot install a version of the OS that is older"));
		let wrong = Error::Refused("install OS: OS image type not recognised".into());
		assert_eq!(handheld(op, &wrong), "Wrong handheld type for the OS being sent.");
		let corrupt = Error::Refused("install OS: OS installation failed (image corrupted or unsuitable)".into());
		assert!(handheld(op, &corrupt).starts_with("The operating system file is corrupt or invalid."));
		let battery = Error::Refused("install OS: battery too low".into());
		assert!(handheld(op, &battery).starts_with("The handheld's battery is too low"));
		assert!(handheld(op, &Error::Busy("leased".into())).contains("busy"));
		let exam = "/a.tns: ends Press-to-Test";
		for e in [Error::NotAllowed(exam.into()), Error::Refused(exam.into())] {
			assert_eq!(
				handheld(Op::Send, &e),
				format!("The file could not be transferred.\n{exam}")
			);
		}
		assert_eq!(handheld(Op::Rename, &Error::NotAllowed(exam.into())), exam);
	}

	#[test]
	fn computer_errors() {
		let full = io::Error::from(io::ErrorKind::StorageFull);
		assert_eq!(
			computer(Op::Receive, &full),
			"The destination location is full. Please choose a different location."
		);
		let denied = io::Error::from(io::ErrorKind::PermissionDenied);
		assert!(computer(Op::Receive, &denied).contains("could not be accessed"));
		assert!(computer(Op::Receive, &io::Error::from_raw_os_error(36)).contains("does not support"));
		assert!(computer(Op::Delete(false), &denied).contains("write protected"));
		assert_eq!(
			computer(Op::Rename, &io::Error::from(io::ErrorKind::AlreadyExists)),
			NAME_EXISTS
		);
		assert_eq!(computer(Op::MakeDir, &denied), "The folder could not be created.");
		assert!(computer(Op::Copy, &denied).starts_with("The file could not be copied"));
	}

	#[test]
	fn connect_errors() {
		assert_eq!(connect(&ConnectError::PermissionDenied("fix it".into())), "fix it");
		assert_eq!(connect(&ConnectError::NoDevice), NOT_RESPONDING);
		assert!(connect(&ConnectError::Busy("x".into())).contains("another program"));
		assert!(connect(&ConnectError::Daemon("broken".into())).starts_with(COMM_FAILURE));
	}
}
