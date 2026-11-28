//! Safety checks before an OS image goes to a handheld, and the offline "Check for OS Update".

use std::path::{Path, PathBuf};

use nspire_link::{Battery, DeviceInfo, Version};

use super::format;

/// TI's wrong-model message.
pub const WRONG_TYPE: &str = "Wrong handheld type for the OS being sent.";
/// TI's corrupt-image message.
pub const CORRUPT: &str =
	"The operating system file is corrupt or invalid.\nPlease go to education.ti.com to get a new OS file.";
/// TI's low-battery message.
pub const BATTERY_LOW: &str = "The handheld battery is low so an operating system cannot be installed at this time.";
/// TI's confirmation before the install (without "/Lab Cradle").
pub const CONFIRM: &str = "You are about to upgrade your handheld operating system.\nAny unsaved data will be lost.\nDo you want to continue?";
/// TI's message once the image is on the handheld.
pub const DONE: &str = "The OS file has been successfully transferred to the handheld.\nThe handheld will take a few moments to install the OS and restart.\nIf you wish, you can disconnect the handheld from the computer now.";
/// Bytes of an image the offline update check reads: enough for a CX II image's leading `manifest.txt`.
pub const HEAD_LEN: u64 = 64 * 1024;

/// The version an image (or its first [`HEAD_LEN`] bytes) names, in any of TI's layouts.
pub fn image_version(head: &[u8]) -> Option<Version> {
	nspire_update::image_info(head).map(|i| i.version)
}

/// What the checks found about an image that may be installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// Newer than the installed OS.
	Install(Version),
	/// Older than the installed OS: handhelds refuse it; ask before trying.
	Downgrade(Version),
	/// The installed version: ask before reinstalling.
	Same(Version),
}

/// Check the OS image `image` named `file_name` for `info`'s handheld. `Err` is TI's message.
pub fn check(info: &DeviceInfo, file_name: &str, image: &[u8]) -> Result<Verdict, &'static str> {
	let version = match nspire_update::check_image(image, file_name, info) {
		Ok(v) => v,
		// TI calls a file with no readable OS header corrupt; "wrong type" only when a header names another model.
		Err(nspire_update::Error::WrongImage(_)) if nspire_update::image_info(image).is_some() => {
			return Err(WRONG_TYPE);
		}
		Err(_) => return Err(CORRUPT),
	};
	if info.battery == Battery::Low && !info.charging {
		return Err(BATTERY_LOW);
	}
	Ok(match version {
		v if v < info.os_version => Verdict::Downgrade(v),
		v if v == info.os_version => Verdict::Same(v),
		v => Verdict::Install(v),
	})
}

/// The question for a downgrade or reinstall (our own wording; TI refuses downgrades outright).
pub fn question(verdict: Verdict, info: &DeviceInfo) -> Option<String> {
	let current = format::version(info.os_version);
	match verdict {
		Verdict::Install(_) => None,
		Verdict::Downgrade(v) => Some(format!(
			"This OS file ({}) is older than the OS on the handheld ({current}).\nHandhelds normally refuse to install an older OS.\nDo you want to try anyway?",
			format::version(v)
		)),
		Verdict::Same(_) => Some(format!(
			"OS {current} is already installed on the handheld.\nDo you want to install it again?"
		)),
	}
}

/// KB to free when an image does not fit (TI's storage message).
pub fn missing_kb(image_len: u64, info: &DeviceInfo) -> u64 {
	format::kb(image_len.saturating_sub(info.free_storage))
}

/// The newest image for `info` among `(path, header)` pairs from the downloads folder, if it is newer than the
/// installed OS.
pub fn pick_update(info: &DeviceInfo, images: &[(PathBuf, Vec<u8>)]) -> Option<(PathBuf, Version)> {
	images
		.iter()
		.filter(|(p, _)| is_image_for(info, p))
		.filter_map(|(p, head)| image_version(head).map(|v| (p, v)))
		.filter(|(_, v)| *v > info.os_version)
		.max_by_key(|(_, v)| *v)
		.map(|(p, v)| (p.clone(), v))
}

/// Whether a file name has this handheld's OS extension (for listing the downloads folder).
pub fn is_image_for(info: &DeviceInfo, path: &Path) -> bool {
	let want = info.os_extension.trim_start_matches('.');
	path.extension()
		.is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(want))
}

#[cfg(test)]
pub(crate) mod tests {
	use nspire_link::Family;

	use super::*;

	pub(crate) fn v(major: u8, minor: u8, patch: u8, build: u16) -> Version {
		Version {
			major,
			minor,
			patch,
			build,
		}
	}

	pub(crate) fn info() -> DeviceInfo {
		DeviceInfo {
			name: "Calc".into(),
			id: "1004AB00".into(),
			hardware_type: 0x1C,
			model: "TI-Nspire CX II-T CAS".into(),
			cas: true,
			os_version: v(6, 2, 0, 333),
			boot1_version: v(4, 0, 0, 0),
			boot2_version: v(5, 0, 0, 0),
			free_storage: 90_000_000,
			total_storage: 100_000_000,
			free_ram: 1,
			total_ram: 2,
			battery: Battery::Ok,
			charging: false,
			lcd_width: 320,
			lcd_height: 240,
			lcd_bpp: 16,
			os_extension: ".tct2".into(),
			file_extension: ".tns".into(),
			run_level: 2,
			family: Family::CxII,
			extended_records: Vec::new(),
		}
	}

	#[test]
	fn versions() {
		assert_eq!(image_version(b"TI-Nspire.tcc2 6.4.0.74\0rest"), Some(v(6, 4, 0, 74)));
		assert_eq!(image_version(b"TI-Nspire.tno 3.6.0.546 more"), Some(v(3, 6, 0, 546)));
		assert_eq!(image_version(b"TI-Nspire.tcc2\0"), None);
		assert_eq!(image_version(b"TI-Nspire.tcc2 6.4\0"), None);
		assert_eq!(image_version(b"TI-Nspire.tcc2 300.1.1.1\0"), None);
		assert_eq!(image_version(b"garbage"), None);
		assert_eq!(image_version(b""), None);
	}

	#[test]
	fn checks() {
		let i = info();
		assert_eq!(check(&i, "os.tcc2", b"TI-Nspire.tcc2 6.4.0.74\0"), Err(WRONG_TYPE));
		assert_eq!(check(&i, "os.tct2", b"TI-Nspire.tcc2 6.4.0.74\0"), Err(WRONG_TYPE));
		assert_eq!(check(&i, "os.tct2", b"PK\x03\x04"), Err(CORRUPT));
		assert_eq!(check(&i, "os.tct2", b"TI-Nspire\0"), Err(CORRUPT));
		assert_eq!(
			check(&i, "OS.TCT2", b"TI-Nspire.tct2 6.4.0.74\0"),
			Ok(Verdict::Install(v(6, 4, 0, 74)))
		);
		assert_eq!(check(&i, "os.tct2", b"TI-Nspire.tct2 x\0"), Err(CORRUPT));
		// TI's real layouts: a ZIP with manifest.txt (CX II) and a text header plus ZIP (CX).
		let cx2 = nspire_update::fake::cx2(".tct2", v(6, 5, 0, 1), 100);
		assert_eq!(check(&i, "os.tct2", &cx2), Ok(Verdict::Install(v(6, 5, 0, 1))));
		assert_eq!(image_version(&cx2), Some(v(6, 5, 0, 1)));
		let mut broken = cx2.clone();
		let last = broken.len() - 50;
		broken[last] ^= 1;
		assert_eq!(check(&i, "os.tct2", &broken), Err(CORRUPT));
		let cx = nspire_update::fake::classic(".tct2", v(4, 5, 5, 79), 100);
		assert_eq!(check(&i, "os.tct2", &cx), Ok(Verdict::Downgrade(v(4, 5, 5, 79))));
		assert_eq!(
			check(&i, "os.tct2", &nspire_update::fake::cx2(".tcc2", v(6, 5, 0, 1), 9)),
			Err(WRONG_TYPE)
		);
		assert_eq!(
			check(&i, "os.tct2", b"TI-Nspire.tct2 5.0.0.1\0"),
			Ok(Verdict::Downgrade(v(5, 0, 0, 1)))
		);
		assert_eq!(
			check(&i, "os.tct2", b"TI-Nspire.tct2 6.2.0.333\0"),
			Ok(Verdict::Same(v(6, 2, 0, 333)))
		);
		let low = DeviceInfo {
			battery: Battery::Low,
			..info()
		};
		assert_eq!(check(&low, "os.tct2", b"TI-Nspire.tct2 6.4.0.74\0"), Err(BATTERY_LOW));
		let charging = DeviceInfo { charging: true, ..low };
		assert!(check(&charging, "os.tct2", b"TI-Nspire.tct2 6.4.0.74\0").is_ok());
	}

	#[test]
	fn questions() {
		let i = info();
		assert_eq!(question(Verdict::Install(v(6, 5, 0, 1)), &i), None);
		assert!(
			question(Verdict::Downgrade(v(5, 0, 0, 1)), &i)
				.unwrap()
				.contains("(5.0.0.1) is older than the OS on the handheld (6.2.0.333)")
		);
		assert!(
			question(Verdict::Same(v(6, 2, 0, 333)), &i)
				.unwrap()
				.starts_with("OS 6.2.0.333 is already installed")
		);
		assert_eq!(missing_kb(90_000_000 + 2048, &i), 2);
		assert_eq!(missing_kb(10, &i), 0);
	}

	#[test]
	fn update_check() {
		let i = info();
		let img = |name: &str, head: &str| (PathBuf::from(name), head.as_bytes().to_vec());
		assert_eq!(pick_update(&i, &[]), None);
		assert_eq!(pick_update(&i, &[img("a.tcc2", "TI-Nspire.tcc2 9.0.0.0\0")]), None);
		assert_eq!(pick_update(&i, &[img("a.tct2", "TI-Nspire.tct2 6.2.0.333\0")]), None);
		let images = [
			img("a.tct2", "TI-Nspire.tct2 6.3.0.1\0"),
			img("b.tct2", "TI-Nspire.tct2 6.4.0.74\0"),
			img("c.tct2", "TI-Nspire.tct2 5.0.0.0\0"),
		];
		assert_eq!(
			pick_update(&i, &images),
			Some((PathBuf::from("b.tct2"), v(6, 4, 0, 74)))
		);
		assert!(is_image_for(&i, Path::new("/x/os.TCT2")));
		assert!(!is_image_for(&i, Path::new("/x/os.tcc2")));
	}
}
