//! Screen captures: TI's captions and file names, the image formats, the black frame and encoding.

use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::glib;
use nspire_link::Screenshot;

use super::imagefile;

/// A calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
	/// Year.
	pub year: i32,
	/// Month, 1-12.
	pub month: u32,
	/// Day of the month.
	pub day: u32,
}

impl Day {
	/// Today, local time.
	pub fn today() -> Day {
		glib::DateTime::now_local().map_or(
			Day {
				year: 1970,
				month: 1,
				day: 1,
			},
			|d| Day {
				year: d.year(),
				month: u32::try_from(d.month()).unwrap_or(1),
				day: u32::try_from(d.day_of_month()).unwrap_or(1),
			},
		)
	}

	fn us(self) -> String {
		format!("{:02}-{:02}-{:04}", self.month, self.day, self.year)
	}
}

/// TI's caption and default file name: `MM-DD-YYYY ImageNNN` (`11-17-2026 Image001`), numbered per session.
pub fn caption(day: Day, n: u32) -> String {
	format!("{} Image{n:03}", day.us())
}

/// Default folder name when several captures are saved: `MM-DD-YYYY Image`.
pub fn folder_name(day: Day) -> String {
	format!("{} Image", day.us())
}

/// The n-th file (1-based) saved into a folder: `<folder name> 001.png`.
pub fn file_in_folder(folder: &str, n: usize, format: Format) -> String {
	format!("{folder} {n:03}.{}", format.extension())
}

/// The capture counter, `3 of 3` (selected position of the total).
pub fn counter(current: Option<usize>, total: usize) -> String {
	format!("{} of {total}", current.map_or(0, |c| c + 1))
}

/// Image formats a capture can be saved as: TI's four. PNG keeps the handheld's flat colours exact, and so do GIF
/// (up to 256 colours) and TIFF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
	/// PNG (default).
	Png,
	/// JPEG.
	Jpeg,
	/// GIF.
	Gif,
	/// TIFF.
	Tiff,
}

impl Format {
	/// Every format, in the order the program offers them.
	pub const ALL: [Format; 4] = [Format::Png, Format::Jpeg, Format::Gif, Format::Tiff];

	/// Its file extensions without the dot; new files get the first.
	pub fn extensions(self) -> &'static [&'static str] {
		match self {
			Format::Png => &["png"],
			Format::Jpeg => &["jpg", "jpeg"],
			Format::Gif => &["gif"],
			Format::Tiff => &["tif", "tiff"],
		}
	}

	/// The extension of new files.
	pub fn extension(self) -> &'static str {
		self.extensions()[0]
	}

	/// What a list of formats calls it: `JPEG (*.jpg, *.jpeg)`.
	pub fn label(self) -> String {
		let ext: Vec<String> = self.extensions().iter().map(|e| format!("*.{e}")).collect();
		format!("{} ({})", self.setting().to_uppercase(), ext.join(", "))
	}

	/// The format of a setting value; an unknown one is PNG.
	pub fn from_setting(s: &str) -> Format {
		Format::ALL
			.into_iter()
			.find(|f| s.eq_ignore_ascii_case(f.setting()))
			.unwrap_or(Format::Png)
	}

	/// The setting value.
	pub fn setting(self) -> &'static str {
		match self {
			Format::Png => "png",
			Format::Jpeg => "jpeg",
			Format::Gif => "gif",
			Format::Tiff => "tiff",
		}
	}
}

/// The file a capture is saved to and its format, from the name chosen in the Save dialog: no extension gets
/// `default`'s; the extension of a format picks it; anything else is TI's error.
pub fn target(path: &Path, default: Format) -> Result<(PathBuf, Format), String> {
	let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()) else {
		let mut p = path.as_os_str().to_owned();
		p.push(format!(".{}", default.extension()));
		return Ok((PathBuf::from(p), default));
	};
	match Format::ALL.into_iter().find(|f| f.extensions().contains(&ext.as_str())) {
		Some(f) => Ok((path.to_owned(), f)),
		None => Err(format!(
			".{ext} is not supported.\nA screen image can only be saved as .png, .jpg, .gif or .tif."
		)),
	}
}

/// Width of the frame [`with_border`] draws: 2 px black, 2 px white, 1 px black.
pub const BORDER: u16 = 5;

/// The capture inside TI's black double-line frame (the Screen Capture window's default; Remove Border turns
/// it off for saving and copying too).
pub fn with_border(s: &Screenshot) -> Screenshot {
	let (w, h) = (usize::from(s.width), usize::from(s.height));
	let b = usize::from(BORDER);
	let (ow, oh) = (w + 2 * b, h + 2 * b);
	let mut rgb = Vec::with_capacity(ow * oh * 3);
	for y in 0..oh {
		for x in 0..ow {
			let d = x.min(y).min(ow - 1 - x).min(oh - 1 - y);
			let px = if d >= b {
				let i = ((y - b) * w + (x - b)) * 3;
				s.rgb.get(i..i + 3).map_or([0, 0, 0], |p| [p[0], p[1], p[2]])
			} else if (2..4).contains(&d) {
				[255, 255, 255]
			} else {
				[0, 0, 0]
			};
			rgb.extend_from_slice(&px);
		}
	}
	Screenshot {
		width: s.width + 2 * BORDER,
		height: s.height + 2 * BORDER,
		rgb,
	}
}

/// Encode a capture.
pub fn encode(s: &Screenshot, format: Format) -> Result<Vec<u8>, String> {
	match format {
		Format::Png => s.to_png().map_err(|e| e.to_string()),
		Format::Jpeg => {
			let pixbuf = Pixbuf::from_bytes(
				&glib::Bytes::from(&s.rgb),
				Colorspace::Rgb,
				false,
				8,
				i32::from(s.width),
				i32::from(s.height),
				i32::from(s.width) * 3,
			);
			pixbuf
				.save_to_bufferv("jpeg", &[("quality", "95")])
				.map_err(|e| e.to_string())
		}
		Format::Gif => Ok(imagefile::gif(s.width, s.height, &s.rgb)),
		Format::Tiff => Ok(imagefile::tiff(s.width, s.height, &s.rgb)),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const DAY: Day = Day {
		year: 2026,
		month: 11,
		day: 17,
	};

	fn shot(w: u16, h: u16) -> Screenshot {
		Screenshot {
			width: w,
			height: h,
			rgb: (0..usize::from(w) * usize::from(h))
				.flat_map(|_| [10, 20, 30])
				.collect(),
		}
	}

	#[test]
	fn names() {
		assert_eq!(caption(DAY, 1), "11-17-2026 Image001");
		assert_eq!(caption(DAY, 42), "11-17-2026 Image042");
		assert_eq!(caption(DAY, 1000), "11-17-2026 Image1000");
		assert_eq!(folder_name(DAY), "11-17-2026 Image");
		assert_eq!(
			file_in_folder("11-17-2026 Image", 1, Format::Png),
			"11-17-2026 Image 001.png"
		);
		assert_eq!(file_in_folder("Lab", 12, Format::Jpeg), "Lab 012.jpg");
		assert_eq!(counter(Some(2), 3), "3 of 3");
		assert_eq!(counter(None, 0), "0 of 0");
	}

	#[test]
	fn targets() {
		let p = Path::new("/x/11-17-2026 Image001");
		assert_eq!(
			target(p, Format::Png),
			Ok((PathBuf::from("/x/11-17-2026 Image001.png"), Format::Png))
		);
		assert_eq!(
			target(p, Format::Jpeg),
			Ok((PathBuf::from("/x/11-17-2026 Image001.jpg"), Format::Jpeg))
		);
		assert_eq!(
			target(Path::new("/x/a.JPEG"), Format::Png),
			Ok((PathBuf::from("/x/a.JPEG"), Format::Jpeg))
		);
		assert_eq!(
			target(Path::new("/x/a.png"), Format::Jpeg),
			Ok((PathBuf::from("/x/a.png"), Format::Png))
		);
		assert_eq!(
			target(Path::new("/x/a.TIF"), Format::Png),
			Ok((PathBuf::from("/x/a.TIF"), Format::Tiff))
		);
		assert_eq!(
			target(Path::new("/x/a.bmp"), Format::Png),
			Err(".bmp is not supported.\nA screen image can only be saved as .png, .jpg, .gif or .tif.".into())
		);
		assert_eq!(Format::from_setting("JPEG"), Format::Jpeg);
		assert_eq!(Format::from_setting("bmp"), Format::Png);
		for f in Format::ALL {
			assert_eq!(Format::from_setting(f.setting()), f);
		}
		assert_eq!(Format::Jpeg.label(), "JPEG (*.jpg, *.jpeg)");
	}

	#[test]
	fn border() {
		let s = shot(4, 3);
		let b = with_border(&s);
		assert_eq!((b.width, b.height), (14, 13));
		assert_eq!(b.rgb.len(), 14 * 13 * 3);
		let px = |x: usize, y: usize| &b.rgb[(y * 14 + x) * 3..(y * 14 + x) * 3 + 3];
		assert_eq!(px(0, 0), [0, 0, 0]);
		assert_eq!(px(1, 6), [0, 0, 0]);
		assert_eq!(px(2, 6), [255, 255, 255]);
		assert_eq!(px(3, 6), [255, 255, 255]);
		assert_eq!(px(4, 6), [0, 0, 0]);
		assert_eq!(px(5, 6), [10, 20, 30]);
		assert_eq!(px(8, 7), [10, 20, 30]);
		assert_eq!(px(13, 12), [0, 0, 0]);
	}

	#[test]
	fn encodes() {
		let s = shot(32, 24);
		let png = encode(&s, Format::Png).unwrap();
		assert_eq!(&png[1..4], b"PNG");
		let jpg = encode(&s, Format::Jpeg).unwrap();
		assert_eq!(&jpg[..3], [0xFF, 0xD8, 0xFF]);
		assert_eq!(&encode(&s, Format::Gif).unwrap()[..6], b"GIF89a");
		assert_eq!(&encode(&s, Format::Tiff).unwrap()[..4], b"II*\0");
	}
}
