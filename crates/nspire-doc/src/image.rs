//! TI's images (spec section 7.12): 16-bit RGB565 BMP attachments, decoded to RGBA and encoded back.
//!
//! Two kinds exist. Page images (Notes, Graphs) are Windows BMPs with a 52-byte info header, `BI_BITFIELDS` and
//! bottom-up rows; TI writes the RGB565 masks shifted into the high half (`0xF8000000` …), which this module
//! reads either way. Lua resources use a 40-byte header, compression `0x00010007`, an RGB565 plane without row
//! padding followed by an 8-bit alpha plane **\[inferred\]** from the corpus (alpha bytes are only 0 and 255).

use crate::Error;

/// Largest width or height accepted, against absurd allocations from damaged files.
pub const MAX_SIDE: u32 = 8192;
const FILE_HEADER: usize = 14;
const TI_INFO_HEADER: u32 = 52;
const LUA_COMPRESSION: u32 = 0x0001_0007;
const BI_BITFIELDS: u32 = 3;
/// The mask bytes TI writes after the info header: R, G, B.
const TI_MASKS: [u8; 12] = [0, 0, 0, 0xf8, 0, 0, 0xe0, 0x07, 0, 0, 0x1f, 0];

/// An image as 8-bit RGBA, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// `width × height × 4` bytes: R, G, B, A per pixel.
	pub rgba: Vec<u8>,
}

fn bad(msg: &str) -> Error {
	Error::Image(msg.to_owned())
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
	d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
	d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// One channel of a 16-bit pixel through `mask`, scaled to 8 bits.
fn channel(px: u16, mask: u32) -> u8 {
	let mask = if mask > 0xffff { mask >> 16 } else { mask };
	if mask == 0 {
		return 0;
	}
	let shift = mask.trailing_zeros();
	let bits = (mask >> shift).count_ones();
	let v = (u32::from(px) & mask) >> shift;
	let max = (1u32 << bits) - 1;
	((v * 255 + max / 2) / max) as u8
}

fn to_565(r: u8, g: u8, b: u8) -> u16 {
	let scale = |v: u8, max: u32| (u32::from(v) * max + 127) / 255;
	((scale(r, 31) << 11) | (scale(g, 63) << 5) | scale(b, 31)) as u16
}

impl Image {
	/// Decodes one of TI's BMP attachments.
	///
	/// # Errors
	/// [`Error::Image`] for anything but a 16-bit RGB565 BMP of either kind, or truncated data.
	pub fn from_bmp(data: &[u8]) -> Result<Image, Error> {
		if data.get(..2) != Some(b"BM") {
			return Err(bad("not a BMP file"));
		}
		let field = |at: usize| u32_at(data, at).ok_or_else(|| bad("truncated BMP header"));
		let offset = field(10)? as usize;
		let info = field(FILE_HEADER)?;
		let width = field(FILE_HEADER + 4)? as i32;
		let height = field(FILE_HEADER + 8)? as i32;
		let bpp = u16_at(data, FILE_HEADER + 14).ok_or_else(|| bad("truncated BMP header"))?;
		let compression = field(FILE_HEADER + 16)?;
		if bpp != 16 {
			return Err(bad("only 16-bit (RGB565) BMPs are TI images"));
		}
		let (w, h) = (width.unsigned_abs(), height.unsigned_abs());
		if width <= 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
			return Err(bad("unsupported image size"));
		}
		let top_down = height < 0;
		let (masks, row_bytes, alpha) = match compression {
			BI_BITFIELDS => {
				let at = FILE_HEADER + if info >= 52 { 40 } else { info as usize };
				(
					[field(at)?, field(at + 4)?, field(at + 8)?],
					(w as usize * 2).div_ceil(4) * 4,
					false,
				)
			}
			LUA_COMPRESSION => ([0xf800, 0x07e0, 0x001f], w as usize * 2, true),
			0 => ([0x7c00, 0x03e0, 0x001f], (w as usize * 2).div_ceil(4) * 4, false),
			_ => return Err(bad("unsupported BMP compression")),
		};
		let (w, h) = (w as usize, h as usize);
		let plane = row_bytes * h;
		let need = plane + if alpha { w * h } else { 0 };
		let pixels = data
			.get(offset..)
			.filter(|p| p.len() >= need)
			.ok_or_else(|| bad("truncated pixel data"))?;
		let mut rgba = Vec::with_capacity(w * h * 4);
		for y in 0..h {
			let src_row = if top_down { y } else { h - 1 - y };
			for x in 0..w {
				let at = src_row * row_bytes + x * 2;
				let px = u16::from_le_bytes([pixels[at], pixels[at + 1]]);
				let a = if alpha { pixels[plane + src_row * w + x] } else { 255 };
				rgba.extend_from_slice(&[channel(px, masks[0]), channel(px, masks[1]), channel(px, masks[2]), a]);
			}
		}
		Ok(Image {
			width: w as u32,
			height: h as u32,
			rgba,
		})
	}

	/// Encodes as a TI page image: 52-byte info header, `BI_BITFIELDS` with TI's mask bytes, bottom-up rows
	/// padded to 4 bytes. Transparent pixels are blended onto white (page images have no alpha).
	///
	/// # Errors
	/// [`Error::Image`] when the size is zero, beyond [`MAX_SIDE`], or does not match `rgba`.
	pub fn to_bmp(&self) -> Result<Vec<u8>, Error> {
		let (w, h) = (self.width as usize, self.height as usize);
		if w == 0 || h == 0 || self.width > MAX_SIDE || self.height > MAX_SIDE {
			return Err(bad("unsupported image size"));
		}
		if self.rgba.len() != w * h * 4 {
			return Err(bad("pixel data does not match the size"));
		}
		let row_bytes = (w * 2).div_ceil(4) * 4;
		let image_size = row_bytes * h;
		let offset = FILE_HEADER + TI_INFO_HEADER as usize;
		let mut out = Vec::with_capacity(offset + image_size);
		out.extend_from_slice(b"BM");
		out.extend_from_slice(&((offset + image_size) as u32).to_le_bytes());
		out.extend_from_slice(&[0; 4]);
		out.extend_from_slice(&(offset as u32).to_le_bytes());
		out.extend_from_slice(&TI_INFO_HEADER.to_le_bytes());
		out.extend_from_slice(&self.width.to_le_bytes());
		out.extend_from_slice(&self.height.to_le_bytes());
		out.extend_from_slice(&1u16.to_le_bytes());
		out.extend_from_slice(&16u16.to_le_bytes());
		out.extend_from_slice(&BI_BITFIELDS.to_le_bytes());
		out.extend_from_slice(&(image_size as u32).to_le_bytes());
		out.extend_from_slice(&[0; 16]);
		out.extend_from_slice(&TI_MASKS);
		for y in (0..h).rev() {
			for x in 0..w {
				let p = &self.rgba[(y * w + x) * 4..][..4];
				let blend =
					|c: u8| ((u32::from(c) * u32::from(p[3]) + 255 * (255 - u32::from(p[3])) + 127) / 255) as u8;
				out.extend_from_slice(&to_565(blend(p[0]), blend(p[1]), blend(p[2])).to_le_bytes());
			}
			out.resize(out.len() + row_bytes - w * 2, 0);
		}
		Ok(out)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use proptest::prelude::*;

	#[test]
	fn rgb565_survives_a_round_trip() {
		for v in 0..=u16::MAX {
			let (r, g, b) = (channel(v, 0xf800), channel(v, 0x07e0), channel(v, 0x001f));
			assert_eq!(to_565(r, g, b), v);
			assert_eq!(channel(v, 0xf800_0000), r);
		}
	}

	#[test]
	fn encodes_ti_headers() {
		let img = Image {
			width: 3,
			height: 2,
			rgba: vec![
				255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 0, 255, 8, 8, 8, 255,
			],
		};
		let bmp = img.to_bmp().unwrap();
		assert_eq!(bmp.len(), 66 + 8 * 2);
		assert_eq!(&bmp[..2], b"BM");
		assert_eq!(&bmp[54..66], &TI_MASKS);
		// Bottom row first: the transparent pixel became white.
		assert_eq!(&bmp[66..68], &0xffffu16.to_le_bytes());
		let back = Image::from_bmp(&bmp).unwrap();
		assert_eq!(back.width, 3);
		assert_eq!(&back.rgba[..12], &img.rgba[..12]);
		assert_eq!(&back.rgba[12..16], &[255, 255, 255, 255]);
	}

	#[test]
	fn decodes_lua_resources() {
		let (w, h) = (3u32, 2u32);
		let mut bmp = b"BM".to_vec();
		bmp.extend_from_slice(&[0; 8]);
		bmp.extend_from_slice(&54u32.to_le_bytes());
		bmp.extend_from_slice(&40u32.to_le_bytes());
		bmp.extend_from_slice(&w.to_le_bytes());
		bmp.extend_from_slice(&h.to_le_bytes());
		bmp.extend_from_slice(&1u16.to_le_bytes());
		bmp.extend_from_slice(&16u16.to_le_bytes());
		bmp.extend_from_slice(&LUA_COMPRESSION.to_le_bytes());
		bmp.extend_from_slice(&[0; 20]);
		bmp.extend((0..6u16).flat_map(|i| (i * 0x0821).to_le_bytes()));
		bmp.extend_from_slice(&[0, 255, 0, 255, 255, 255]);
		let img = Image::from_bmp(&bmp).unwrap();
		// The last stored row is the top one.
		assert_eq!(&img.rgba[3..4], &[255]);
		assert_eq!(img.rgba[4 * 3 + 3], 0);
		assert!(Image::from_bmp(&bmp[..bmp.len() - 1]).is_err());
	}

	proptest! {
		#[test]
		fn garbage_never_panics(data in proptest::collection::vec(any::<u8>(), 0..200)) {
			let mut d = b"BM".to_vec();
			d.extend(data);
			let _ = Image::from_bmp(&d);
		}

		#[test]
		fn opaque_images_round_trip(w in 1u32..9, h in 1u32..9, seed in any::<u64>()) {
			let mut x = seed | 1;
			let rgba: Vec<u8> = (0..w * h).flat_map(|_| {
				x ^= x << 13; x ^= x >> 7; x ^= x << 17;
				let v = x as u16;
				[channel(v, 0xf800), channel(v, 0x07e0), channel(v, 0x001f), 255]
			}).collect();
			let img = Image { width: w, height: h, rgba };
			prop_assert_eq!(Image::from_bmp(&img.to_bmp().unwrap()).unwrap(), img);
		}
	}
}
