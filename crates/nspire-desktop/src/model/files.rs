//! Files on the computer: whether two paths name one file, and writes that never leave a cut-off file. A write goes
//! to a new file in the same folder that takes the target's place once it is complete, so a full disk, an error or a
//! crash leaves the file that was there.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// `path` with its links resolved; as given when it does not exist.
pub fn real(path: &Path) -> PathBuf {
	fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Whether `a` and `b` name one file or folder, through links too.
pub fn same(a: &Path, b: &Path) -> bool {
	match (fs::metadata(a), fs::metadata(b)) {
		(Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
		_ => a == b,
	}
}

/// The file a write to `path` replaces: `path`, or what its link names, also when that file does not exist yet.
fn followed(path: &Path) -> io::Result<PathBuf> {
	let mut p = path.to_owned();
	for _ in 0..40 {
		match fs::read_link(&p) {
			Ok(to) => p = p.parent().unwrap_or(Path::new("")).join(to),
			Err(_) => return Ok(p),
		}
	}
	Err(io::Error::other("too many links"))
}

/// A new file in `dir`. A mount of a handheld keeps files of this name (GIO's) in memory and refuses other names.
fn beside(dir: &Path, mode: u32) -> io::Result<(PathBuf, File)> {
	let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
	let mut n = now.as_nanos() ^ u128::from(std::process::id());
	loop {
		let tail: String = (0..6)
			.filter_map(|i| char::from_digit((n / 36u128.pow(i) % 36) as u32, 36))
			.collect();
		let path = dir.join(format!(".goutputstream-{tail}"));
		match OpenOptions::new().write(true).create_new(true).mode(mode).open(&path) {
			Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
			r => return r.map(|f| (path, f)),
		}
	}
}

/// Puts what `fill` writes in the place of the file `path`, or of the file its link names. A file that is there
/// keeps its permissions, and stays as it is when anything fails.
fn replace(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
	let path = followed(path)?;
	let old = match fs::metadata(&path) {
		Ok(m) if !m.is_file() => return Err(ErrorKind::InvalidInput.into()),
		Ok(m) => {
			// A rename does not ask whether the file it replaces may be written.
			OpenOptions::new().write(true).open(&path)?;
			Some(m)
		}
		Err(e) if e.kind() == ErrorKind::NotFound => None,
		Err(e) => return Err(e),
	};
	let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
	let (temporary, mut file) = beside(
		dir.unwrap_or(Path::new(".")),
		old.as_ref().map_or(0o666, |m| m.mode() & 0o777),
	)?;
	let done = fill(&mut file).and_then(|()| {
		if let Some(old) = &old {
			// Not every file system has owners and permissions.
			let _ = std::os::unix::fs::fchown(&file, None, Some(old.gid()));
			let _ = file.set_permissions(old.permissions());
			file.sync_all()?;
		}
		fs::rename(&temporary, &path)
	});
	if done.is_err() {
		let _ = fs::remove_file(&temporary);
	}
	done
}

/// Writes `bytes` to the file `path`.
///
/// # Errors
/// The file could not be written, or a file there is write-protected; the file that was there is unchanged.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
	replace(path, |f| {
		f.write_all(bytes)?;
		f.sync_all()
	})
}

/// Renames `from` to `to` in one folder.
///
/// # Errors
/// [`ErrorKind::AlreadyExists`] when another file or link is named `to`: rename(2) would replace it. On a file system
/// that ignores case, `a` and `A` name one file, which gets the new name.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
	let id = |p: &Path| fs::symlink_metadata(p).map(|m| (m.dev(), m.ino()));
	if let Ok(there) = id(to)
		&& there != id(from)?
	{
		return Err(ErrorKind::AlreadyExists.into());
	}
	fs::rename(from, to)
}

/// What a file held when it was last read or written here.
#[derive(Debug, Clone)]
pub struct Seen {
	stamp: Option<(SystemTime, u64)>,
	hash: u64,
}

fn hash(bytes: &[u8]) -> u64 {
	use std::hash::{DefaultHasher, Hasher};
	let mut h = DefaultHasher::new();
	h.write(bytes);
	h.finish()
}

impl Seen {
	/// A file with `meta`, taken before it was read, that held `bytes`.
	pub fn new(meta: &fs::Metadata, bytes: &[u8]) -> Seen {
		Seen {
			stamp: meta.modified().ok().map(|t| (t, meta.len())),
			hash: hash(bytes),
		}
	}

	/// Whether the file at `path` holds something else now. It is read only when its time or size is another one.
	pub fn changed(&self, path: &Path) -> bool {
		let Ok(meta) = fs::metadata(path) else { return false };
		let stamp = meta.modified().ok().map(|t| (t, meta.len()));
		stamp != self.stamp && fs::read(path).map_or(true, |b| hash(&b) != self.hash)
	}
}

/// Whether `path` is a file that may not be written.
pub fn write_protected(path: &Path) -> bool {
	path.is_file() && OpenOptions::new().write(true).open(path).is_err()
}

/// Copies the file `from` to `to`; nothing happens when both name one file.
///
/// # Errors
/// As [`write`], or `from` could not be read.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
	if same(from, to) {
		return Ok(());
	}
	let meta = fs::metadata(from)?;
	if !meta.is_file() {
		return Err(ErrorKind::InvalidInput.into());
	}
	let mut source = File::open(from)?;
	replace(to, |f| {
		// First, so that nobody else reads the contents of a private file meanwhile.
		let _ = f.set_permissions(meta.permissions());
		io::copy(&mut source, f).map(drop)
	})
}

#[cfg(test)]
mod tests {
	use std::os::unix::fs::{PermissionsExt, symlink};

	use super::*;

	fn names(dir: &Path) -> Vec<String> {
		let mut n: Vec<String> = fs::read_dir(dir)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		n.sort();
		n
	}

	fn mode(path: &Path) -> u32 {
		fs::metadata(path).unwrap().mode() & 0o777
	}

	#[test]
	fn a_write_replaces_the_whole_file_and_keeps_its_mode() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("a.tns");
		write(&file, b"first, longer").unwrap();
		fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
		write(&file, b"second").unwrap();
		assert_eq!(fs::read(&file).unwrap(), b"second");
		assert_eq!(mode(&file), 0o640);
		assert_eq!(names(dir.path()), ["a.tns"]);
	}

	#[test]
	fn a_failed_write_leaves_the_old_file() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("a.tns");
		fs::write(&file, b"old").unwrap();
		let full = replace(&file, |f| {
			f.write_all(b"half")?;
			Err(ErrorKind::StorageFull.into())
		});
		assert_eq!(full.unwrap_err().kind(), ErrorKind::StorageFull);
		assert_eq!(fs::read(&file).unwrap(), b"old");
		assert_eq!(names(dir.path()), ["a.tns"]);
	}

	#[test]
	fn a_write_goes_through_links() {
		let dir = tempfile::tempdir().unwrap();
		let at = |n: &str| dir.path().join(n);
		fs::create_dir(at("real")).unwrap();
		symlink("real/a.tns", at("one.tns")).unwrap();
		symlink("one.tns", at("two.tns")).unwrap();
		// The link names a file that does not exist yet, then one that does.
		for text in [&b"new"[..], b"again"] {
			write(&at("two.tns"), text).unwrap();
			assert_eq!(fs::read(at("real/a.tns")).unwrap(), text);
		}
		assert!(fs::symlink_metadata(at("one.tns")).unwrap().is_symlink());
		assert!(fs::symlink_metadata(at("two.tns")).unwrap().is_symlink());
		symlink("loop.tns", at("loop.tns")).unwrap();
		assert!(write(&at("loop.tns"), b"x").is_err());
	}

	#[test]
	fn only_a_file_that_may_be_written_is_replaced() {
		let dir = tempfile::tempdir().unwrap();
		assert_eq!(write(dir.path(), b"x").unwrap_err().kind(), ErrorKind::InvalidInput);
		let file = dir.path().join("a.tns");
		fs::write(&file, b"old").unwrap();
		fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
		if OpenOptions::new().write(true).open(&file).is_ok() {
			return; // root writes every file
		}
		assert!(write_protected(&file) && !write_protected(dir.path()));
		assert_eq!(write(&file, b"x").unwrap_err().kind(), ErrorKind::PermissionDenied);
		assert_eq!(fs::read(&file).unwrap(), b"old");
	}

	#[test]
	fn a_rename_replaces_nothing() {
		let dir = tempfile::tempdir().unwrap();
		let at = |n: &str| dir.path().join(n);
		fs::write(at("a.tns"), b"small").unwrap();
		fs::write(at("A.tns"), b"large").unwrap();
		symlink("A.tns", at("link.tns")).unwrap();
		symlink("gone.tns", at("dangling.tns")).unwrap();
		for to in ["A.tns", "link.tns", "dangling.tns"] {
			assert_eq!(
				rename(&at("a.tns"), &at(to)).unwrap_err().kind(),
				ErrorKind::AlreadyExists
			);
		}
		assert!(rename(&at("link.tns"), &at("A.tns")).is_err());
		assert_eq!(fs::read(at("A.tns")).unwrap(), b"large");
		rename(&at("a.tns"), &at("B.tns")).unwrap();
		assert_eq!(names(dir.path()), ["A.tns", "B.tns", "dangling.tns", "link.tns"]);
	}

	#[test]
	fn a_change_by_another_program_is_seen() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("a.tns");
		fs::write(&file, b"one").unwrap();
		let seen = Seen::new(&fs::metadata(&file).unwrap(), b"one");
		assert!(!seen.changed(&file));
		// Written again with the same contents, then with others of the same size.
		let later = SystemTime::now() + std::time::Duration::from_secs(5);
		File::open(&file).unwrap().set_modified(later).unwrap();
		assert!(!seen.changed(&file));
		fs::write(&file, b"two").unwrap();
		File::open(&file).unwrap().set_modified(later).unwrap();
		assert!(seen.changed(&file));
		fs::remove_file(&file).unwrap();
		assert!(!seen.changed(&file));
	}

	#[test]
	fn a_copy_onto_itself_keeps_the_file() {
		let dir = tempfile::tempdir().unwrap();
		let at = |n: &str| dir.path().join(n);
		fs::create_dir(at("real")).unwrap();
		symlink("real", at("link")).unwrap();
		fs::write(at("real/a.tns"), b"text").unwrap();
		fs::hard_link(at("real/a.tns"), at("hard.tns")).unwrap();
		for to in ["real/a.tns", "link/a.tns", "hard.tns"] {
			copy(&at("real/a.tns"), &at(to)).unwrap();
			assert_eq!(fs::read(at("real/a.tns")).unwrap(), b"text", "{to}");
		}
		fs::set_permissions(at("real/a.tns"), fs::Permissions::from_mode(0o600)).unwrap();
		copy(&at("link/a.tns"), &at("b.tns")).unwrap();
		assert_eq!(fs::read(at("b.tns")).unwrap(), b"text");
		assert_eq!(mode(&at("b.tns")), 0o600);
		assert!(copy(&at("real"), &at("c.tns")).is_err());
		assert!(!at("c.tns").exists());
	}
}
