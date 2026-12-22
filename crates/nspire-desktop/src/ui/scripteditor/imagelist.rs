//! A list of images for a script: a CSV file with a name and a file on each row **[TI]**.

use std::path::Path;

use nspire_doc::image::Image;

use super::images::{MAX_PIXELS, load, name_error};

/// Bytes of a list, and pixels of all its images.
const MAX_LIST: u64 = 1 << 20;
const MAX_ALL_PIXELS: u64 = 16 * MAX_PIXELS as u64;
/// Lines of a message.
const MAX_LINES: usize = 10;

/// An image of a list, by its name.
pub struct Listed {
	pub name: String,
	pub image: Image,
	/// As a document stores it.
	pub data: Vec<u8>,
}

/// The images of the list at `path`, and what was left out of it: a name that the script has (`held`).
///
/// # Errors
/// One line for each row that is wrong: then none of the images counts.
pub fn read(path: &Path, held: &[(String, String)]) -> Result<(Vec<Listed>, Vec<String>), String> {
	let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
	if size > MAX_LIST {
		return Err("The list is too long.".into());
	}
	let text = std::fs::read(path).map_err(|e| e.to_string())?;
	let rows = rows(&String::from_utf8_lossy(&text))?;
	if rows.is_empty() {
		return Err("The file has no rows. A row is a name, a comma and an image file.".into());
	}
	let folder = path.parent().unwrap_or(Path::new(""));
	let (mut images, mut skipped, mut wrong) = (Vec::<Listed>::new(), Vec::new(), Vec::new());
	let mut names: Vec<(String, String)> = Vec::new();
	let mut pixels = 0;
	for (line, name, file) in rows {
		let mut fault = |why: &str| wrong.push(format!("Line {line}, \"{name}\": {why}"));
		if held.iter().any(|(n, _)| *n == name) {
			skipped.push(format!(
				"Line {line}, \"{name}\": The script has an image of this name."
			));
			continue;
		}
		if let Some(why) = name_error(&name, &names) {
			fault(why);
			continue;
		}
		names.push((name.clone(), String::new()));
		match load(&folder.join(&file)) {
			Err(why) => fault(&why),
			Ok((image, data)) => {
				pixels += u64::from(image.width) * u64::from(image.height);
				if pixels > MAX_ALL_PIXELS {
					return Err("The images of the list are too large together.".into());
				}
				images.push(Listed { name, image, data });
			}
		}
	}
	if wrong.is_empty() {
		Ok((images, skipped))
	} else {
		Err(format!("No image was inserted.\n{}", lines(&wrong)))
	}
}

/// The first of `all`, one a line.
pub fn lines(all: &[String]) -> String {
	let mut text = all[..all.len().min(MAX_LINES)].join("\n");
	if all.len() > MAX_LINES {
		text += &format!("\nand {} more", all.len() - MAX_LINES);
	}
	text
}

/// Line, name and file of each row. A field in quotes can hold commas, line ends and `""`; empty lines do not count.
fn rows(text: &str) -> Result<Vec<(usize, String, String)>, String> {
	#[derive(PartialEq)]
	enum Quotes {
		No,
		Open,
		Closed,
	}
	let mut out = Vec::new();
	let (mut line, mut first) = (1, 1);
	let (mut row, mut field, mut quotes) = (Vec::new(), String::new(), Quotes::No);
	let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
	loop {
		let c = chars.next();
		let fault = |why: &str| Err(format!("Line {line}: {why}"));
		match (c, &quotes) {
			(None, Quotes::Open) => return Err(format!("Line {first}: a quote has no end.")),
			(Some('"'), Quotes::Open) => {
				if chars.next_if_eq(&'"').is_some() {
					field.push('"');
				} else {
					quotes = Quotes::Closed;
				}
			}
			(Some(c), Quotes::Open) => {
				line += usize::from(c == '\n');
				field.push(c);
			}
			(Some('"'), Quotes::No) if field.is_empty() => quotes = Quotes::Open,
			(Some(','), _) => {
				row.push(std::mem::take(&mut field));
				quotes = Quotes::No;
			}
			(Some('\r'), _) if chars.peek() == Some(&'\n') => {}
			(None | Some('\n'), _) => {
				row.push(std::mem::take(&mut field));
				quotes = Quotes::No;
				match &std::mem::take(&mut row)[..] {
					[empty] if empty.trim().is_empty() => {}
					[name, file] => out.push((first, name.trim().to_owned(), file.trim().to_owned())),
					_ => return Err(format!("Line {first}: a row is a name, a comma and an image file.")),
				}
				if c.is_none() {
					return Ok(out);
				}
				line += 1;
				first = line;
			}
			(Some('"'), _) | (_, Quotes::Closed) => return fault("quotes go around a whole field."),
			(Some(c), Quotes::No) => field.push(c),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use gtk::prelude::TextureExt;

	#[test]
	fn rows_of_a_list() {
		let read = |text: &str| {
			rows(text).map(|r| {
				let row = |(line, name, file): (usize, String, String)| format!("{line} {name}={file}");
				r.into_iter().map(row).collect::<Vec<_>>().join("|")
			})
		};
		assert_eq!(
			read("cat,a.png\r\n dog ,/b/c d.png").as_deref(),
			Ok("1 cat=a.png|2 dog=/b/c d.png")
		);
		assert_eq!(
			read("\u{feff}\"a\",\"x, \"\"y\"\"\n.png\"\n\nb,z\n").as_deref(),
			Ok("1 a=x, \"y\"\n.png|4 b=z")
		);
		assert_eq!(read("").as_deref(), Ok(""));
		for (text, why) in [
			("a,b\nc", "Line 2: a row is"),
			("a,b,c", "Line 1: a row is"),
			("a,\"b\nc", "Line 1: a quote has no end."),
			("a,\"b\"c", "Line 1: quotes go around"),
			("a,b\n\na\"b\",c", "Line 3: quotes go around"),
		] {
			assert!(read(text).is_err_and(|e| e.starts_with(why)), "{text}");
		}
	}

	#[test]
	fn one_wrong_row_keeps_all_out() {
		let dir = std::env::temp_dir().join(format!("nspire-imagelist-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		// PNG: not every system has a reader for BMP.
		let pixels = gtk::glib::Bytes::from_static(&[255; 8]);
		let texture = gtk::gdk::MemoryTexture::new(2, 1, gtk::gdk::MemoryFormat::R8g8b8a8, &pixels, 8);
		texture.save_to_png(dir.join("a.png")).unwrap();
		let list = dir.join("list.csv");
		let held = [("cat".to_owned(), String::new())];
		let read = |text: &str| {
			std::fs::write(&list, text).unwrap();
			read(&list, &held).map(|(i, s)| (i.into_iter().map(|i| i.name).collect::<Vec<_>>().join(" "), s.len()))
		};
		assert_eq!(read("cat,none.png\ndog,a.png\nbird,a.png"), Ok(("dog bird".into(), 1)));
		let wrong = read("dog,a.png\ndog,a.png\na b,a.png\nfox,none.png\nowl,list.csv").unwrap_err();
		for part in [
			"Line 2, \"dog\"",
			"Line 3, \"a b\"",
			"Line 4, \"fox\"",
			"Line 5, \"owl\"",
		] {
			assert!(wrong.contains(part), "{wrong}");
		}
		assert!(!wrong.contains("Line 1"), "{wrong}");
		assert!(read("\n").is_err());
		std::fs::remove_dir_all(&dir).unwrap();
	}
}
