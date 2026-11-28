//! Number and text formats the Content Explorer, the status bar and the handheld information use.

use nspire_link::{Battery, DeviceInfo, Version};

/// `1234567` → `1,234,567` (TI's English grouping, whatever the locale).
pub fn thousands(n: u64) -> String {
	let digits = n.to_string();
	let mut out = String::with_capacity(digits.len() + digits.len() / 3);
	for (i, c) in digits.chars().enumerate() {
		if i > 0 && (digits.len() - i).is_multiple_of(3) {
			out.push(',');
		}
		out.push(c);
	}
	out
}

/// Kilobytes rounded up, as TI counts them.
pub fn kb(bytes: u64) -> u64 {
	bytes.div_ceil(1024)
}

/// The Size column: `ceil(bytes / 1024)` with a thousands separator and ` KB` (`105543` → `104 KB`).
pub fn size_kb(bytes: u64) -> String {
	format!("{} KB", thousands(kb(bytes)))
}

/// `6.4.0.74`.
pub fn version(v: Version) -> String {
	format!("{}.{}.{}.{}", v.major, v.minor, v.patch, v.build)
}

/// TI's battery words: `Good`, `Low`, `Unknown`, with `(charging)` while it charges.
pub fn battery(b: Battery, charging: bool) -> String {
	let word = match b {
		Battery::Ok => "Good",
		Battery::Low => "Low",
		Battery::Unknown(_) => "Unknown",
	};
	if charging {
		format!("{word} (charging)")
	} else {
		word.to_owned()
	}
}

/// Status bar storage, TI's `{0} of {1} KB`: space used of the capacity.
pub fn storage(info: &DeviceInfo) -> String {
	let used = info.total_storage.saturating_sub(info.free_storage);
	format!("{} of {} KB", thousands(kb(used)), thousands(kb(info.total_storage)))
}

/// Every [`DeviceInfo`] field as `(label, value)` rows: TI's Device Information rows first (ui-reference 4),
/// then the rest.
pub fn info_rows(i: &DeviceInfo) -> Vec<(&'static str, String)> {
	let kb_text = |b: u64| format!("{} KB", thousands(kb(b)));
	vec![
		("Device Type", i.model.clone()),
		("Name", i.name.clone()),
		("Device ID", i.id.clone()),
		("OS Version", version(i.os_version)),
		("Boot1 Version", version(i.boot1_version)),
		("Boot2 Version", version(i.boot2_version)),
		("Storage Capacity", kb_text(i.total_storage)),
		("Space Used", kb_text(i.total_storage.saturating_sub(i.free_storage))),
		("Free Space", kb_text(i.free_storage)),
		("Battery Status", battery(i.battery, i.charging)),
		(
			"Memory (RAM)",
			format!("{} free of {}", kb_text(i.free_ram), kb_text(i.total_ram)),
		),
		(
			"Screen",
			format!("{} \u{d7} {}, {}-bit", i.lcd_width, i.lcd_height, i.lcd_bpp),
		),
		("CAS", if i.cas { "Yes" } else { "No" }.to_owned()),
		("OS File Type", i.os_extension.clone()),
		("Document Type", i.file_extension.clone()),
		("Hardware Type", format!("0x{:02X}", i.hardware_type)),
		("Run Level", i.run_level.to_string()),
		(
			"Connection",
			match i.family {
				nspire_link::Family::CxII => "CX II (NNSE)",
				nspire_link::Family::Classic => "Classic",
			}
			.to_owned(),
		),
	]
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn grouping() {
		assert_eq!(thousands(0), "0");
		assert_eq!(thousands(999), "999");
		assert_eq!(thousands(1000), "1,000");
		assert_eq!(thousands(14_194), "14,194");
		assert_eq!(thousands(1_234_567), "1,234,567");
		assert_eq!(thousands(u64::MAX), "18,446,744,073,709,551,615");
	}

	#[test]
	fn sizes_round_up_like_ti() {
		// Both pairs are from TI's own listings (ui-reference 2.2).
		assert_eq!(size_kb(105_543), "104 KB");
		assert_eq!(size_kb(14_534_018), "14,194 KB");
		assert_eq!(size_kb(0), "0 KB");
		assert_eq!(size_kb(1), "1 KB");
		assert_eq!(size_kb(1024), "1 KB");
		assert_eq!(size_kb(1025), "2 KB");
	}

	#[test]
	fn info_has_every_field() {
		let i = crate::model::osupdate::tests::info();
		let rows = info_rows(&i);
		let get = |k: &str| rows.iter().find(|(l, _)| *l == k).map(|(_, v)| v.clone()).unwrap();
		assert_eq!(rows[0].0, "Device Type");
		assert_eq!(get("Device Type"), "TI-Nspire CX II-T CAS");
		assert_eq!(get("OS Version"), "6.2.0.333");
		assert_eq!(get("Storage Capacity"), "97,657 KB");
		assert_eq!(get("Space Used"), "9,766 KB");
		assert_eq!(get("Free Space"), "87,891 KB");
		assert_eq!(get("Battery Status"), "Good");
		assert_eq!(get("Screen"), "320 \u{d7} 240, 16-bit");
		assert_eq!(get("OS File Type"), ".tct2");
		assert_eq!(get("Connection"), "CX II (NNSE)");
		assert_eq!(storage(&i), "9,766 of 97,657 KB");
	}

	#[test]
	fn words() {
		let v = Version {
			major: 6,
			minor: 4,
			patch: 0,
			build: 74,
		};
		assert_eq!(version(v), "6.4.0.74");
		assert_eq!(battery(Battery::Ok, false), "Good");
		assert_eq!(battery(Battery::Low, true), "Low (charging)");
		assert_eq!(battery(Battery::Unknown(9), false), "Unknown");
	}
}
