//! GIF and TIFF files of a picture.

use std::collections::{BTreeMap, HashMap};

type Rgb = [u8; 3];

/// The at most 256 colours of a GIF of `pixels`: the colours themselves, or (a picture has more) the averages of
/// the groups that a median cut makes. With each colour of the picture, the place it has in the palette.
fn palette(pixels: &[Rgb]) -> (Vec<Rgb>, HashMap<Rgb, u8>) {
	let mut counts: BTreeMap<Rgb, u64> = BTreeMap::new();
	for p in pixels {
		*counts.entry(*p).or_default() += 1;
	}
	let mut boxes: Vec<Vec<(Rgb, u64)>> = if counts.len() <= 256 {
		counts.into_iter().map(|c| vec![c]).collect()
	} else {
		vec![counts.into_iter().collect()]
	};
	// The channel a box is widest in, and how wide.
	let widest = |b: &[(Rgb, u64)]| {
		(0..3)
			.map(|ch| {
				let values = || b.iter().map(|(c, _)| c[ch]);
				(values().max().unwrap_or(0) - values().min().unwrap_or(0), ch)
			})
			.max()
			.unwrap_or((0, 0))
	};
	while boxes.len() < 256 {
		let Some(at) = (0..boxes.len())
			.filter(|&i| boxes[i].len() > 1)
			.max_by_key(|&i| u64::from(widest(&boxes[i]).0) * boxes[i].iter().map(|c| c.1).sum::<u64>())
		else {
			break;
		};
		let ch = widest(&boxes[at]).1;
		let b = &mut boxes[at];
		b.sort_unstable_by_key(|(c, _)| c[ch]);
		let half = b.iter().map(|c| c.1).sum::<u64>() / 2;
		let mut seen = 0;
		let cut = b.iter().position(|c| {
			seen += c.1;
			seen > half
		});
		let upper = b.split_off(cut.unwrap_or(1).clamp(1, b.len() - 1));
		boxes.push(upper);
	}
	let mut place = HashMap::new();
	let mut colours = Vec::new();
	for (i, b) in boxes.iter().enumerate() {
		let total = b.iter().map(|c| c.1).sum::<u64>().max(1);
		colours.push([0, 1, 2].map(|ch| {
			let sum: u64 = b.iter().map(|(c, n)| u64::from(c[ch]) * n).sum();
			u8::try_from((sum + total / 2) / total).unwrap_or(u8::MAX)
		}));
		place.extend(b.iter().map(|(c, _)| (*c, u8::try_from(i).unwrap_or(u8::MAX))));
	}
	(colours, place)
}

/// GIF's variable-width LZW of `data`, whose values are below `1 << bits`.
fn lzw(data: &[u8], bits: u32) -> Vec<u8> {
	let (clear, end) = (1u16 << bits, (1u16 << bits) + 1);
	let mut out = Vec::new();
	let (mut hold, mut held) = (0u32, 0u32);
	let mut put = |code: u16, width: u32| {
		hold |= u32::from(code) << held;
		held += width;
		while held >= 8 {
			out.push(hold as u8);
			hold >>= 8;
			held -= 8;
		}
		(hold, held)
	};
	let mut table: HashMap<(u16, u8), u16> = HashMap::new();
	let (mut next, mut width) = (end + 1, bits + 1);
	put(clear, width);
	let mut prefix: Option<u16> = None;
	for &v in data {
		let Some(p) = prefix else {
			prefix = Some(u16::from(v));
			continue;
		};
		if let Some(&code) = table.get(&(p, v)) {
			prefix = Some(code);
			continue;
		}
		put(p, width);
		if next == 4096 {
			put(clear, width);
			table.clear();
			(next, width) = (end + 1, bits + 1);
		} else {
			table.insert((p, v), next);
			// The reader's table is one entry behind this one.
			if next == 1 << width {
				width += 1;
			}
			next += 1;
		}
		prefix = Some(u16::from(v));
	}
	if let Some(p) = prefix {
		put(p, width);
	}
	let (last, left) = put(end, width);
	if left > 0 {
		out.push(last as u8);
	}
	out
}

/// `rgb` (3 bytes a pixel, from the top left) as a GIF of up to 256 colours.
pub fn gif(width: u16, height: u16, rgb: &[u8]) -> Vec<u8> {
	let pixels = rgb.as_chunks::<3>().0;
	let (mut colours, place) = palette(pixels);
	let bits = (1..8).find(|b| colours.len() <= 1 << b).unwrap_or(8);
	colours.resize(1 << bits, [0; 3]);
	let mut out = b"GIF89a".to_vec();
	out.extend(width.to_le_bytes());
	out.extend(height.to_le_bytes());
	// A global colour table of 2^bits entries, 8 bits a channel; background 0; square pixels.
	out.extend([0xF0 | (bits as u8 - 1), 0, 0]);
	out.extend(colours.as_flattened());
	out.extend([0x2C, 0, 0, 0, 0]);
	out.extend(width.to_le_bytes());
	out.extend(height.to_le_bytes());
	// LZW needs 2 bits or more.
	let bits = bits.max(2);
	out.extend([0, bits as u8]);
	let data: Vec<u8> = pixels.iter().map(|p| place[p]).collect();
	for block in lzw(&data, bits).chunks(255) {
		out.push(block.len() as u8);
		out.extend(block);
	}
	out.extend([0, 0x3B]);
	out
}

/// `rgb` (3 bytes a pixel, from the top left) as an uncompressed TIFF.
pub fn tiff(width: u16, height: u16, rgb: &[u8]) -> Vec<u8> {
	const ENTRIES: u16 = 12;
	const SHORT: u16 = 3;
	const LONG: u16 = 4;
	const RATIONAL: u16 = 5;
	// The header, the directory, then the values too long for it, then the pixels.
	let extra = 8 + 2 + u32::from(ENTRIES) * 12 + 4;
	let pixels = extra + 6 + 8 + 8;
	let mut out = b"II*\0\x08\0\0\0".to_vec();
	out.extend(ENTRIES.to_le_bytes());
	for (tag, kind, count, value) in [
		(256u16, SHORT, 1u32, u32::from(width)),
		(257, SHORT, 1, u32::from(height)),
		// Three samples of 8 bits.
		(258, SHORT, 3, extra),
		// No compression, RGB.
		(259, SHORT, 1, 1),
		(262, SHORT, 1, 2),
		// One strip.
		(273, LONG, 1, pixels),
		(277, SHORT, 1, 3),
		(278, SHORT, 1, u32::from(height)),
		(279, LONG, 1, u32::try_from(rgb.len()).unwrap_or(u32::MAX)),
		// 96 dots an inch.
		(282, RATIONAL, 1, extra + 6),
		(283, RATIONAL, 1, extra + 14),
		(296, SHORT, 1, 2),
	] {
		out.extend(tag.to_le_bytes());
		out.extend(kind.to_le_bytes());
		out.extend(count.to_le_bytes());
		out.extend(value.to_le_bytes());
	}
	out.extend([0; 4]);
	out.extend([8u16, 8, 8].iter().flat_map(|v| v.to_le_bytes()));
	out.extend([96u32, 1, 96, 1].iter().flat_map(|v| v.to_le_bytes()));
	out.extend(rgb);
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use gtk::gdk_pixbuf::Pixbuf;
	use gtk::prelude::*;

	/// The pixels GdkPixbuf reads back from a file.
	fn read(file: &[u8]) -> (i32, i32, Vec<u8>) {
		let l = gtk::gdk_pixbuf::PixbufLoader::new();
		l.write(file).unwrap();
		l.close().unwrap();
		let p: Pixbuf = l.pixbuf().unwrap();
		let (w, h, step, n) = (p.width(), p.height(), p.rowstride() as usize, p.n_channels() as usize);
		let bytes = p.read_pixel_bytes();
		let rgb = (0..h as usize)
			.flat_map(|y| (0..w as usize).map(move |x| y * step + x * n))
			.flat_map(|at| bytes[at..at + 3].to_vec())
			.collect();
		(w, h, rgb)
	}

	/// A picture of 320 x 240 with `colours` colours in no simple order.
	fn picture(colours: u32) -> Vec<u8> {
		(0..320u32 * 240)
			.flat_map(|i| {
				let c = (i.wrapping_mul(2_654_435_761) >> 7) % colours;
				[(c * 7) as u8, (c >> 3) as u8, ((c * 31) >> 2) as u8]
			})
			.collect()
	}

	#[test]
	fn a_gif_of_up_to_256_colours_is_exact() {
		for colours in [1, 2, 3, 5, 16, 200, 256] {
			let rgb = picture(colours);
			assert_eq!(read(&gif(320, 240, &rgb)), (320, 240, rgb), "{colours} colours");
		}
		// One row and one pixel; long runs, which fill the code table slowly.
		assert_eq!(read(&gif(1, 1, &[9, 8, 7])), (1, 1, vec![9, 8, 7]));
		let flat = [200u8, 10, 60].repeat(4000);
		assert_eq!(read(&gif(4000, 1, &flat)), (4000, 1, flat));
	}

	#[test]
	fn a_gif_of_more_colours_stays_close() {
		// Every colour of a smooth blend: 5120 colours in 256 places.
		let rgb: Vec<u8> = (0..240u32)
			.flat_map(|y| (0..320u32).flat_map(move |x| [(x * 255 / 319) as u8, (y * 255 / 239) as u8, 128]))
			.collect();
		let (w, h, back) = read(&gif(320, 240, &rgb));
		assert_eq!((w, h), (320, 240));
		let worst = rgb.iter().zip(&back).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
		assert!(worst <= 20, "a channel is off by {worst}");
	}

	#[test]
	fn a_tiff_is_exact() {
		let rgb = picture(5000);
		let file = tiff(320, 240, &rgb);
		assert_eq!(&file[..4], b"II*\0");
		assert_eq!(file.len(), 8 + 2 + 12 * 12 + 4 + 22 + rgb.len());
		// GdkPixbuf reads TIFF only where its loader is installed.
		if Pixbuf::formats().iter().any(|f| f.name().as_deref() == Some("tiff")) {
			assert_eq!(read(&file), (320, 240, rgb));
		}
	}
}
