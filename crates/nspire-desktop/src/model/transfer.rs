//! Copy, paste and drag and drop between the panes: where files live, what a drop does, the per-file plan of a
//! transfer and the replace prompt.

use std::path::PathBuf;

use super::files;
use super::listing::{Kind, kind_of};
use super::names;

/// TI's message when files other than documents go to a handheld.
pub const UNSUPPORTED_SKIPPED: &str =
	"An unsupported file was encountered.\nOnly TI-Nspire\u{2122} (.tns) files may be sent to a connected handheld.";
/// TI's message when an OS image is sent together with other files.
pub const OS_ALONE: &str = "An operating system file must be sent independently.";
/// TI's message after Cancel.
pub const CANCELED: &str = "Operation was canceled.";

/// A file or folder, on the computer or on a handheld (by its USB port).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
	/// A computer path.
	Computer(PathBuf),
	/// A handheld path such as `/School/a.tns`.
	Handheld {
		/// USB port of the handheld.
		port: String,
		/// Absolute handheld path.
		path: String,
	},
}

impl Place {
	/// The place `name` inside this folder.
	pub fn child(&self, name: &str) -> Place {
		match self {
			Place::Computer(p) => Place::Computer(p.join(name)),
			Place::Handheld { port, path } => Place::Handheld {
				port: port.clone(),
				path: names::join(path, name),
			},
		}
	}

	/// The folder holding this place (`None` at a root).
	pub fn parent(&self) -> Option<Place> {
		match self {
			Place::Computer(p) => p.parent().map(|p| Place::Computer(p.to_owned())),
			Place::Handheld { port, path } => names::parent(path).map(|p| Place::Handheld {
				port: port.clone(),
				path: p.to_owned(),
			}),
		}
	}

	/// Last path component.
	pub fn name(&self) -> String {
		match self {
			Place::Computer(p) => p
				.file_name()
				.map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into()),
			Place::Handheld { path, .. } => names::base(path).to_owned(),
		}
	}

	/// Whether `folder` holds this place, through links to folders too.
	pub fn is_in(&self, folder: &Place) -> bool {
		match (self.parent(), folder) {
			(Some(Place::Computer(a)), Place::Computer(b)) => files::same(&a, b),
			(a, b) => a.as_ref() == Some(b),
		}
	}

	/// Whether this place is `other` or lies inside it, through links to folders too.
	pub fn is_within(&self, other: &Place) -> bool {
		match (self, other) {
			(Place::Computer(a), Place::Computer(b)) => files::real(a).starts_with(files::real(b)),
			(Place::Handheld { port: pa, path: a }, Place::Handheld { port: pb, path: b }) => {
				pa == pb && (a == b || b == "/" || a.starts_with(&format!("{b}/")))
			}
			_ => false,
		}
	}

	/// On a handheld.
	pub fn on_handheld(&self) -> bool {
		matches!(self, Place::Handheld { .. })
	}
}

/// A dragged or copied item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
	/// Where it is.
	pub place: Place,
	/// Whether it is a folder.
	pub is_dir: bool,
}

/// What dropping (or pasting) items onto a folder does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drop {
	/// Copy them there.
	Transfer,
	/// A single OS image dropped on a handheld: the Install OS flow.
	InstallOs(PathBuf),
	/// Refused with this message.
	Refuse(&'static str),
	/// Nothing happens (dropped where they already are, or a folder into itself).
	Ignore,
}

/// Decide a drop of `items` onto the folder `target`. Pastes into the same folder are not drops: they make
/// copies (see [`copy_name`](super::names::copy_name)).
pub fn decide_drop(items: &[Item], target: &Place) -> Drop {
	if items.is_empty() {
		return Drop::Ignore;
	}
	if target.on_handheld() {
		let os: Vec<&Item> = items
			.iter()
			.filter(|i| !i.is_dir && !i.place.on_handheld() && kind_of(&i.place.name()) == Kind::OsImage)
			.collect();
		match (os.as_slice(), items.len()) {
			([], _) => {}
			([one], 1) => {
				if let Place::Computer(p) = &one.place {
					return Drop::InstallOs(p.clone());
				}
			}
			_ => return Drop::Refuse(OS_ALONE),
		}
	}
	if items.iter().all(|i| i.place.is_in(target)) {
		return Drop::Ignore;
	}
	if items.iter().any(|i| i.is_dir && target.is_within(&i.place)) {
		return Drop::Ignore;
	}
	Drop::Transfer
}

/// One file or folder found below a copied item. `rel` is relative to the copied item's parent folder, so the
/// first component is the item's own name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walked {
	/// Where it is.
	pub from: Place,
	/// Path relative to the copied item's parent, components joined by `/`.
	pub rel: String,
	/// Whether it is a folder.
	pub is_dir: bool,
	/// Size in bytes (files).
	pub size: u64,
}

/// Replace the first component of a relative path (a same-folder paste copies `a` as `Copy of a`).
pub fn rename_top(rel: &str, top: &str) -> String {
	match rel.split_once('/') {
		Some((_, rest)) => format!("{top}/{rest}"),
		None => top.to_owned(),
	}
}

/// One step of a transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
	/// Create a folder (no error if it exists).
	MakeDir(Place),
	/// Copy one file.
	Copy {
		/// Source.
		from: Place,
		/// Destination.
		to: Place,
		/// Size in bytes.
		size: u64,
	},
}

/// The steps of a transfer into `target`, and whether unsupported files were left out (only documents go to a
/// handheld).
pub fn plan(walked: &[Walked], target: &Place) -> (Vec<Step>, bool) {
	let mut skipped = false;
	let steps = walked
		.iter()
		.filter_map(|w| {
			let to = w.rel.split('/').fold(target.clone(), |p, c| p.child(c));
			if w.is_dir {
				Some(Step::MakeDir(to))
			} else if target.on_handheld() && kind_of(&w.rel) != Kind::Document {
				skipped = true;
				None
			} else {
				Some(Step::Copy {
					from: w.from.clone(),
					to,
					size: w.size,
				})
			}
		})
		.collect();
	(steps, skipped)
}

/// Number of files a plan copies.
pub fn file_count(steps: &[Step]) -> usize {
	steps.iter().filter(|s| matches!(s, Step::Copy { .. })).count()
}

/// A button of the replace prompt (`Yes`, `Yes to All`, `No`, `Cancel`; the Screen Capture window words them
/// `Replace`, `Replace All`, `Skip`, `Cancel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
	/// Replace this file.
	Yes,
	/// Replace this one and every later clash without asking.
	YesToAll,
	/// Keep the existing file.
	No,
	/// Stop.
	Cancel,
}

/// What happens to one clashing file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// Write it.
	Write,
	/// Leave the existing file.
	Skip,
	/// Stop the transfer.
	Stop,
}

/// The replace prompt over a whole transfer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Replace {
	all: bool,
}

impl Replace {
	/// Whether to ask before writing a file that may exist.
	pub fn must_ask(&self, exists: bool) -> bool {
		exists && !self.all
	}

	/// Apply the user's answer.
	pub fn answer(&mut self, a: Answer) -> Verdict {
		match a {
			Answer::Yes => Verdict::Write,
			Answer::YesToAll => {
				self.all = true;
				Verdict::Write
			}
			Answer::No => Verdict::Skip,
			Answer::Cancel => Verdict::Stop,
		}
	}
}

/// TI's replace question.
pub fn replace_question(name: &str) -> String {
	format!("File \"{name}\" is already present.  Do you wish to replace it?")
}

#[cfg(test)]
mod tests {
	use super::*;

	fn hh(path: &str) -> Place {
		Place::Handheld {
			port: "usb:1-1".into(),
			path: path.into(),
		}
	}

	fn pc(path: &str) -> Place {
		Place::Computer(PathBuf::from(path))
	}

	fn item(place: Place, is_dir: bool) -> Item {
		Item { place, is_dir }
	}

	#[test]
	fn places() {
		assert_eq!(hh("/").child("a"), hh("/a"));
		assert_eq!(hh("/a").child("b.tns"), hh("/a/b.tns"));
		assert_eq!(hh("/a/b.tns").parent(), Some(hh("/a")));
		assert_eq!(hh("/").parent(), None);
		assert_eq!(pc("/").parent(), None);
		assert_eq!(hh("/a/b.tns").name(), "b.tns");
		assert!(hh("/a/b").is_within(&hh("/a")));
		assert!(hh("/a").is_within(&hh("/")));
		assert!(!hh("/ab").is_within(&hh("/a")));
		assert!(pc("/x/y").is_within(&pc("/x")));
		assert!(!pc("/x/y").is_within(&hh("/x")));
		let other = Place::Handheld {
			port: "usb:1-2".into(),
			path: "/a/b".into(),
		};
		assert!(!other.is_within(&hh("/a")));
	}

	#[test]
	fn drops() {
		let doc = item(pc("/home/u/a.tns"), false);
		assert_eq!(decide_drop(&[], &hh("/")), Drop::Ignore);
		assert_eq!(decide_drop(std::slice::from_ref(&doc), &hh("/")), Drop::Transfer);
		assert_eq!(decide_drop(std::slice::from_ref(&doc), &pc("/home/u")), Drop::Ignore);
		assert_eq!(decide_drop(std::slice::from_ref(&doc), &pc("/tmp")), Drop::Transfer);
		let os = item(pc("/home/u/TI-Nspire.tcc2"), false);
		assert_eq!(
			decide_drop(std::slice::from_ref(&os), &hh("/")),
			Drop::InstallOs(PathBuf::from("/home/u/TI-Nspire.tcc2"))
		);
		assert_eq!(
			decide_drop(&[os.clone(), doc.clone()], &hh("/")),
			Drop::Refuse(OS_ALONE)
		);
		// An OS image going to the computer is an ordinary file.
		assert_eq!(decide_drop(std::slice::from_ref(&os), &pc("/tmp")), Drop::Transfer);
		let dir = item(hh("/School"), true);
		assert_eq!(
			decide_drop(std::slice::from_ref(&dir), &hh("/School/Sub")),
			Drop::Ignore
		);
		assert_eq!(decide_drop(std::slice::from_ref(&dir), &hh("/School")), Drop::Ignore);
		assert_eq!(decide_drop(std::slice::from_ref(&dir), &pc("/tmp")), Drop::Transfer);
		assert_eq!(
			decide_drop(&[item(hh("/a.tns"), false)], &hh("/School")),
			Drop::Transfer
		);
	}

	/// A folder and a link to it are one folder: a drop of its file or of itself onto the link does nothing.
	#[test]
	fn drops_through_a_link() {
		let dir = tempfile::tempdir().unwrap();
		let at = |n: &str| Place::Computer(dir.path().join(n));
		std::fs::create_dir_all(dir.path().join("real/sub")).unwrap();
		std::fs::write(dir.path().join("real/a.tns"), b"x").unwrap();
		std::os::unix::fs::symlink("real", dir.path().join("link")).unwrap();
		assert_eq!(decide_drop(&[item(at("real/a.tns"), false)], &at("link")), Drop::Ignore);
		assert_eq!(decide_drop(&[item(at("link/a.tns"), false)], &at("real")), Drop::Ignore);
		assert_eq!(decide_drop(&[item(at("real"), true)], &at("link/sub")), Drop::Ignore);
		assert_eq!(
			decide_drop(&[item(at("link/a.tns"), false)], &at("real/sub")),
			Drop::Transfer
		);
	}

	#[test]
	fn plans() {
		let walked = [
			Walked {
				from: pc("/s/dir"),
				rel: "dir".into(),
				is_dir: true,
				size: 0,
			},
			Walked {
				from: pc("/s/dir/a.tns"),
				rel: "dir/a.tns".into(),
				is_dir: false,
				size: 10,
			},
			Walked {
				from: pc("/s/dir/b.png"),
				rel: "dir/b.png".into(),
				is_dir: false,
				size: 5,
			},
		];
		let (steps, skipped) = plan(&walked, &hh("/School"));
		assert!(skipped);
		assert_eq!(
			steps,
			[
				Step::MakeDir(hh("/School/dir")),
				Step::Copy {
					from: pc("/s/dir/a.tns"),
					to: hh("/School/dir/a.tns"),
					size: 10
				}
			]
		);
		assert_eq!(file_count(&steps), 1);
		let (steps, skipped) = plan(&walked, &pc("/t"));
		assert!(!skipped);
		assert_eq!(file_count(&steps), 2);
		assert_eq!(rename_top("dir/a.tns", "Copy of dir"), "Copy of dir/a.tns");
		assert_eq!(rename_top("a.tns", "Copy of a.tns"), "Copy of a.tns");
	}

	#[test]
	fn replace_prompt() {
		let mut r = Replace::default();
		assert!(!r.must_ask(false));
		assert!(r.must_ask(true));
		assert_eq!(r.answer(Answer::No), Verdict::Skip);
		assert!(r.must_ask(true));
		assert_eq!(r.answer(Answer::Yes), Verdict::Write);
		assert!(r.must_ask(true));
		assert_eq!(r.answer(Answer::YesToAll), Verdict::Write);
		assert!(!r.must_ask(true));
		assert_eq!(Replace::default().answer(Answer::Cancel), Verdict::Stop);
		assert_eq!(
			replace_question("a.tns"),
			"File \"a.tns\" is already present.  Do you wish to replace it?"
		);
	}
}
