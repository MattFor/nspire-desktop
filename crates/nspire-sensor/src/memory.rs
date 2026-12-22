//! What a sensor says about itself: Vernier's 128 byte record, and the defaults of sensors that only have a
//! resistor to name them.

/// How volts become a value. `x` is the voltage, `a`, `b`, `c` are the coefficients of a [`Page`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Equation {
	/// a + b·x
	Linear,
	/// a + b·x + c·x²
	Quadratic,
	/// a·bˣ
	ModifiedPower,
	/// A thermistor under 15 kΩ at 5 V: T = 1 / (a + b·ln R + c·ln³ R)
	SteinhartHart,
}

/// One calibration of a sensor. Most have one for every unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
	/// Coefficients a, b, c.
	pub k: [f64; 3],
	/// The unit, as °C or m.
	pub unit: String,
}

/// What a sensor is and how to read it.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
	/// Vernier's number of the sensor type.
	pub number: u8,
	/// Its name.
	pub name: String,
	/// The name on an axis.
	pub short: String,
	/// The shortest useful time between two readings, in seconds.
	pub fastest: f64,
	/// The usual time between two readings, in seconds.
	pub typical: f64,
	/// Seconds until the readings can be trusted.
	pub warm_up: u16,
	/// It gives ±10 V, not 0 to 5 V.
	pub ten_volts: bool,
	/// How volts become a value.
	pub equation: Equation,
	/// The usual lowest and highest value.
	pub range: (f64, f64),
	/// Its calibrations, never empty.
	pub pages: Vec<Page>,
	/// The calibration in use.
	pub active: usize,
}

/// Size of the record.
pub(crate) const SIZE: usize = 128;

impl Memory {
	/// Reads the record. `None` when it does not hold together.
	pub fn read(b: &[u8; SIZE]) -> Option<Self> {
		if b.iter().all(|x| *x == b[0]) || !sealed(b) {
			return None;
		}
		let real = |at: usize| f64::from(f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]));
		let highest = usize::from(b[68]);
		let active = usize::from(b[69]);
		if highest > 2 || active > highest {
			return None;
		}
		let equation = match b[58] {
			1 => Some(Equation::Linear),
			2 => Some(Equation::Quadratic),
			4 => Some(Equation::ModifiedPower),
			12 => Some(Equation::SteinhartHart),
			_ => None,
		};
		let pages = (0..=highest).map(|i| 70 + 19 * i).map(|at| Page {
			k: [real(at), real(at + 4), real(at + 8)],
			unit: unit(&text(&b[at + 12..at + 19])),
		});
		let mut memory = Self {
			number: b[1],
			name: text(&b[8..28]),
			short: text(&b[28..40]),
			fastest: real(44),
			typical: real(48),
			warm_up: u16::from_le_bytes([b[54], b[55]]),
			ten_volts: b[57] == 2,
			equation: Equation::Linear,
			range: (real(59), real(63)),
			pages: pages.collect(),
			active,
		};
		match equation {
			Some(e) => memory.equation = e,
			// The volts are right in any case; a value in the sensor's unit would not be.
			None => {
				memory.pages = vec![Page {
					k: [0.0, 1.0, 0.0],
					unit: "V".into(),
				}];
				memory.active = 0;
				memory.range = if memory.ten_volts { (-10.0, 10.0) } else { (0.0, 5.0) };
			}
		}
		let usable = memory.pages.iter().all(|p| p.k.iter().all(|k| k.is_finite()))
			&& [memory.fastest, memory.typical, memory.range.0, memory.range.1]
				.iter()
				.all(|v| v.is_finite())
			&& !memory.name.is_empty();
		usable.then_some(memory)
	}

	/// A sensor that only has a resistor to name it.
	pub(crate) fn of_resistor(number: u8) -> Option<Self> {
		let row = RESISTORS.iter().find(|r| r.number == number)?;
		Some(Self {
			number,
			name: row.name.into(),
			short: row.short.into(),
			fastest: row.time.0,
			typical: row.time.1,
			warm_up: row.warm_up,
			ten_volts: matches!(number, 2 | 11),
			equation: if number == 10 {
				Equation::SteinhartHart
			} else {
				Equation::Linear
			},
			range: row.range,
			pages: row
				.pages
				.iter()
				.map(|&(k, unit)| Page { k, unit: unit.into() })
				.collect(),
			active: 0,
		})
	}

	/// Go!Motion, which has no record. It answers in metres.
	pub(crate) fn motion() -> Self {
		let page = |b, unit: &str| Page {
			k: [0.0, b, 0.0],
			unit: unit.into(),
		};
		Self {
			number: 69,
			name: "Position".into(),
			short: "Pos".into(),
			fastest: 0.02,
			typical: 0.1,
			warm_up: 0,
			ten_volts: false,
			equation: Equation::Linear,
			range: (0.0, 2.0),
			pages: vec![page(1.0, "m"), page(3.280_839_9, "ft")],
			active: 0,
		}
	}

	/// How a value in the unit of the first page becomes one in the unit of `page`: a factor, and what is added then.
	pub fn unit(&self, page: usize) -> (f64, f64) {
		// The pages of some thermometers are not quite the same line in both units.
		match (
			self.pages[0].unit.as_str(),
			self.pages.get(page).map(|p| p.unit.as_str()),
		) {
			("°C", Some("°F")) => return (1.8, 32.0),
			("°C", Some("K")) => return (1.0, 273.15),
			_ => {}
		}
		let ends = |p: usize| (self.value(p, 1.0), self.value(p, 2.0));
		let ((a, b), (c, d)) = (ends(0), ends(page));
		let factor = (d - c) / (b - a);
		let zero = c - factor * a;
		if page == 0 || !(factor.is_normal() && zero.is_finite()) {
			return (1.0, 0.0);
		}
		(factor, zero)
	}

	/// The value of `x` volts in the unit of `page`, with the coefficients `k` for the unit of the first page.
	pub fn calibrated(&self, k: [f64; 3], page: usize, x: f64) -> f64 {
		let (factor, zero) = self.unit(page);
		let first = Page {
			k,
			unit: self.pages[0].unit.clone(),
		};
		factor * self.of_page(&first, x) + zero
	}

	/// The value of `x` volts (metres of a Go!Motion) with calibration `page`.
	pub fn value(&self, page: usize, x: f64) -> f64 {
		self.of_page(&self.pages[page.min(self.pages.len() - 1)], x)
	}

	fn of_page(&self, page: &Page, x: f64) -> f64 {
		let Page { k: [a, b, c], unit } = page;
		match self.equation {
			Equation::Linear => a + b * x,
			Equation::Quadratic => a + b * x + c * x * x,
			Equation::ModifiedPower => a * b.powf(x),
			Equation::SteinhartHart => {
				let x = x.clamp(0.005, 4.995);
				let r = (x * 15_000.0 / (5.0 - x)).ln();
				let celsius = 1.0 / (a + b * r + c * r.powi(3)) - 273.15;
				if unit == "°F" {
					celsius * 9.0 / 5.0 + 32.0
				} else {
					celsius
				}
			}
		}
	}
}

/// The last byte is the XOR of the others. Vernier shipped sensors with that byte inverted or its bits in reverse
/// order, and some with a wrong one but a sound date of making.
fn sealed(b: &[u8; SIZE]) -> bool {
	let sum = b[..SIZE - 1].iter().fold(0, |s, x| s ^ x);
	let two_digits = |x: u8| (x >> 4 < 10 && x & 15 < 10).then_some((x >> 4) * 10 + (x & 15));
	let dated = two_digits(b[5]).is_some_and(|year| (1..80).contains(&year))
		&& two_digits(b[6]).is_some_and(|week| (1..=53).contains(&week));
	[sum, !sum, sum.reverse_bits()].contains(&b[SIZE - 1]) || dated
}

/// The text up to its first zero byte.
fn text(b: &[u8]) -> String {
	let end = b.iter().position(|x| *x == 0).unwrap_or(b.len());
	let shown = b[..end].iter().filter(|x| (32..127).contains(*x));
	shown.map(|&x| char::from(x)).collect::<String>().trim().to_owned()
}

/// A unit as TI writes it: the record says `(C)`.
fn unit(s: &str) -> String {
	match s.trim_start_matches('(').trim_end_matches(')') {
		"C" => "°C".into(),
		"F" => "°F".into(),
		s => s.replace("^2", "²"),
	}
}

struct Row {
	number: u8,
	name: &'static str,
	short: &'static str,
	time: (f64, f64),
	warm_up: u16,
	range: (f64, f64),
	pages: &'static [([f64; 3], &'static str)],
}

const fn row(
	number: u8,
	name: &'static str,
	short: &'static str,
	time: (f64, f64),
	warm_up: u16,
	range: (f64, f64),
	pages: &'static [([f64; 3], &'static str)],
) -> Row {
	Row {
		number,
		name,
		short,
		time,
		warm_up,
		range,
		pages,
	}
}

/// The sensors that a resistor names, with Vernier's calibrations.
#[rustfmt::skip]
const RESISTORS: &[Row] = &[
	row(1, "Thermocouple", "Temp", (0.005, 0.5), 0, (-200.0, 1400.0),
		&[([-27.6, 552.6, 0.0], "°C"), ([-17.68, 1026.7, 0.0], "°F"), ([245.573, 552.6, 0.0], "K")]),
	row(2, "Voltage (±10 V)", "Voltage", (0.005, 0.1), 0, (-10.0, 10.0), &[([0.0, 1.0, 0.0], "V")]),
	row(3, "Current Probe", "Current", (0.005, 0.1), 0, (-10.0, 10.0), &[([0.0, 1.0, 0.0], "A")]),
	row(8, "Differential Voltage", "Voltage", (0.005, 0.1), 0, (-6.6, 6.6), &[([6.25, -2.5, 0.0], "V")]),
	row(9, "Current", "Current", (0.005, 0.1), 0, (-0.6, 0.6), &[([0.625, -0.25, 0.0], "A")]),
	row(10, "Stainless Steel Temperature", "Temp", (0.5, 0.5), 0, (-20.0, 125.0),
		&[([1.021_19e-3, 2.224_68e-4, 1.333_42e-7], "°C"), ([1.021_19e-3, 2.224_68e-4, 1.333_42e-7], "°F")]),
	row(11, "Voltage (±30 V)", "Voltage", (0.005, 0.1), 0, (-30.0, 30.0), &[([0.0, 3.0, 0.0], "V")]),
	row(12, "TI Light", "Light", (0.005, 0.05), 0, (0.0, 1.0), &[([0.0006, 0.2, 0.0], "")]),
	row(13, "Heart Rate Monitor", "Signal", (0.01, 0.02), 1, (0.0, 3.0), &[([0.0, 1.0, 0.0], "V")]),
	row(14, "Raw Voltage (0-5 V)", "Voltage", (0.005, 0.1), 0, (0.0, 5.0), &[([0.0, 1.0, 0.0], "V")]),
	row(15, "EKG", "EKG", (0.005, 0.01), 2, (-0.5, 4.0), &[([0.0, 1.0, 0.0], "mV")]),
	row(16, "Extra Long Temperature", "Temp", (0.01, 0.5), 0, (-50.0, 150.0),
		&[([-53.073, 58.341, 0.0], "°C"), ([-63.65, 105.15, 0.0], "°F"), ([220.1, 58.341, 0.0], "K")]),
	row(17, "CO2 Gas", "CO2", (4.0, 4.0), 90, (0.0, 5000.0),
		&[([0.0, 2000.0, 0.0], "ppm"), ([0.0, 2.0, 0.0], "ppt"), ([0.0, 0.2, 0.0], "%")]),
	row(18, "Oxygen Gas", "O2", (1.0, 1.0), 2, (15.0, 25.0),
		&[([0.0, 6.769, 0.0], "%"), ([0.0, 67.69, 0.0], "ppt")]),
];

#[cfg(test)]
mod tests {
	use super::*;

	/// A calibration counts in the unit of the first page; the other units follow it.
	#[test]
	fn a_calibration_shows_in_every_unit() {
		let sensor = |number| Memory::of_resistor(number).unwrap();
		let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
		let hot = |page| sensor(1).calibrated([0.0, 100.0, 0.0], page, 1.0);
		near(hot(0), 100.0);
		near(hot(1), 212.0);
		near(hot(2), 373.15);
		// ppm and ppt
		near(sensor(17).calibrated([100.0, 1000.0, 0.0], 1, 2.0), 2.1);
		assert_eq!(sensor(2).unit(0), (1.0, 0.0));
	}
}
