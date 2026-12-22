//! Simulated devices. They answer the commands of a real one with the same bytes, so the code that reads a sensor
//! runs unchanged. [`Faults`] makes them misbehave.

use std::collections::VecDeque;
use std::io;
use std::ops::Range;
use std::time::{Duration, Instant};

use crate::device::{FLASH_SIGNATURE, command, header};
use crate::memory::SIZE;
use crate::{Kind, Place, Port, Report, Transport};

/// What a simulated sensor sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
	/// A Go!Temp in a cup of hot water that cools from 82 °C to 22 °C.
	Cooling,
	/// A Go!Motion under a weight on a spring: 0.3 m around 1 m, once every two seconds.
	Swing,
	/// A Go!Link with a gas pressure sensor on a syringe that is pressed slowly.
	Syringe,
}

impl Curve {
	/// The device it belongs to.
	pub fn kind(self) -> Kind {
		match self {
			Self::Cooling => Kind::Temp,
			Self::Swing => Kind::Motion,
			Self::Syringe => Kind::Link,
		}
	}

	/// The true value after `t` seconds, in °C, m or kPa.
	pub fn at(self, t: f64) -> f64 {
		let turn = std::f64::consts::TAU * t;
		match self {
			Self::Cooling => 22.0 + 60.0 * (-t / 90.0).exp(),
			Self::Swing => 1.0 + 0.3 * (turn / 2.0).sin(),
			Self::Syringe => 101.3 + 40.0 * (1.0 - (turn / 20.0).cos()),
		}
	}

	/// The device's raw number for a value.
	fn raw(self, value: f64) -> i32 {
		let volts = match self {
			Self::Swing => return (value * 1e6).round() as i32,
			Self::Cooling => (value - f64::from(COOLING.0)) / f64::from(COOLING.1),
			Self::Syringe => (value - f64::from(SYRINGE.0)) / f64::from(SYRINGE.1),
		};
		((volts - 2.5) * 32768.0 / 2.5).round().clamp(-32768.0, 32767.0) as i32
	}
}

/// Offset and slope of the two analog sensors, in °C and kPa for a volt.
const COOLING: (f32, f32) = (-256.0005, 102.4);
const SYRINGE: (f32, f32) = (0.0, 51.71);

/// The simulated sensors a list names: `temperature`, `motion` and `pressure`, with commas between them.
pub fn devices(list: &str) -> Result<Vec<Port>, String> {
	let one = |name: &str| {
		let curve = match name.trim() {
			"temperature" => Curve::Cooling,
			"motion" => Curve::Swing,
			"pressure" => Curve::Syringe,
			other => return Err(format!("no simulated sensor is named {other:?}")),
		};
		Ok(Port {
			kind: curve.kind(),
			place: Place::Simulated(curve),
		})
	};
	list.split(',').filter(|n| !n.trim().is_empty()).map(one).collect()
}

/// What goes wrong with a simulated device. Readings count from the start of the run.
#[derive(Debug, Clone, Default)]
pub struct Faults {
	/// It is unplugged after this many readings.
	pub unplugged_after: Option<u64>,
	/// It says nothing after this many readings.
	pub silent_after: Option<u64>,
	/// These readings never arrive.
	pub lost: Range<u64>,
	/// These readings hold a number the sensor cannot have measured.
	pub impossible: Range<u64>,
	/// A report of nonsense follows every report with readings.
	pub noise: bool,
	/// Its memory has a wrong checksum.
	pub damaged_memory: bool,
	/// It answers this many resets with "still starting".
	pub starting: u32,
	/// Nothing is plugged into the Go!Link.
	pub empty: bool,
}

/// A simulated device.
pub struct Device {
	curve: Curve,
	/// What goes wrong.
	pub faults: Faults,
	/// The moment of the start for a device in real time; without it the clock below runs as fast as it is read.
	real: Option<Instant>,
	now: f64,
	period: f64,
	/// When the run began, and its readings so far.
	run: Option<(f64, u64)>,
	out: VecDeque<Report>,
}

impl Device {
	/// A device whose time passes only while somebody waits for it, and then at once.
	pub fn new(curve: Curve) -> Self {
		Self {
			curve,
			faults: Faults::default(),
			real: None,
			now: 0.0,
			period: 0.5,
			run: None,
			out: VecDeque::new(),
		}
	}

	/// A device in real time.
	pub fn live(curve: Curve) -> Self {
		Self {
			real: Some(Instant::now()),
			..Self::new(curve)
		}
	}

	/// Lets time pass until `t`.
	fn wait(&mut self, t: f64) {
		if let Some(start) = self.real {
			std::thread::sleep(Duration::from_secs_f64((t - start.elapsed().as_secs_f64()).max(0.0)));
		}
		self.now = self.now.max(t);
	}

	fn answer(&mut self, command: u8, body: &[u8]) {
		let mut all = vec![command];
		all.extend_from_slice(body);
		let last = all.chunks(7).count() - 1;
		for (i, part) in all.chunks(7).enumerate() {
			let kind = if command == command::INIT {
				header::INIT_ANSWER
			} else {
				header::ANSWER
			};
			let mut r = [0; 8];
			r[0] = kind | part.len() as u8;
			r[0] |= if i == 0 { header::FIRST } else { 0 };
			r[0] |= if i == last { header::LAST } else { 0 };
			r[1..=part.len()].copy_from_slice(part);
			self.out.push_back(r);
		}
	}

	fn refuse(&mut self, command: u8, status: u8) {
		self.answer(command, &[status]);
		if let Some(r) = self.out.back_mut() {
			r[0] |= header::ERROR;
		}
	}

	/// The part of the memory a command asks for.
	fn memory(&mut self, command: u8, at: u8, count: u8) {
		let mut bytes = match (self.curve, command) {
			(Curve::Cooling, command::READ_OWN_MEMORY) => temperature_record().to_vec(),
			(Curve::Syringe, command::READ_OWN_MEMORY) => flash(),
			(Curve::Syringe, command::READ_SENSOR_MEMORY) => pressure_record().to_vec(),
			_ => return self.refuse(command, 0x31),
		};
		if self.faults.damaged_memory
			&& let Some(last) = bytes.last_mut()
		{
			*last ^= 0x5A;
		}
		match bytes.get(usize::from(at)..usize::from(at) + usize::from(count)) {
			Some(part) => {
				let part = part.to_vec();
				self.answer(command, &part);
			}
			None => self.refuse(command, 0x36),
		}
	}

	/// The report with the readings from `first` on.
	fn readings(&self, start: f64, first: u64, count: u64) -> Report {
		let mut r = [0; 8];
		r[0] = count as u8;
		r[1] = first as u8;
		for i in 0..count {
			let n = first + i;
			let t = start + n as f64 * self.period;
			let raw = match self.faults.impossible.contains(&n) {
				true if self.curve == Curve::Swing => -1,
				true => i32::from(i16::MIN),
				false => self.curve.raw(self.curve.at(t)) + flicker(n),
			};
			if self.curve == Curve::Swing {
				r[2..6].copy_from_slice(&raw.to_le_bytes());
			} else {
				let at = 2 + 2 * i as usize;
				r[at..at + 2].copy_from_slice(&(raw.clamp(-32768, 32767) as i16).to_le_bytes());
			}
		}
		r
	}
}

impl Transport for Device {
	fn send(&mut self, r: Report) -> io::Result<()> {
		let taken = self.run.map_or(0, |r| r.1);
		if self
			.faults
			.unplugged_after
			.is_some_and(|n| taken >= n && self.run.is_some())
		{
			return Err(io::ErrorKind::NotConnected.into());
		}
		let (tick, least, most) = self.curve.kind().clock();
		match r[0] {
			command::INIT => {
				self.run = None;
				if self.faults.starting > 0 {
					self.faults.starting -= 1;
					self.refuse(r[0], 0x40);
				} else {
					self.answer(r[0], &[0]);
				}
			}
			command::READ_OWN_MEMORY | command::READ_SENSOR_MEMORY => self.memory(r[0], r[1], r[2]),
			command::SENSOR_ID if self.curve == Curve::Syringe => {
				let id = if self.faults.empty { 0 } else { u32::from(PRESSURE) };
				self.answer(r[0], &id.to_le_bytes());
			}
			command::SET_INPUT if self.curve == Curve::Syringe => self.answer(r[0], &[0]),
			command::SET_PERIOD => {
				let ticks = u32::from_le_bytes([r[1], r[2], r[3], r[4]]);
				if self.run.is_some() {
					self.refuse(r[0], 0x34);
				} else if !(least..=most).contains(&ticks) {
					self.refuse(r[0], 0x36);
				} else {
					self.period = f64::from(ticks) * tick;
					self.answer(r[0], &[0]);
				}
			}
			command::START => {
				if let Some(start) = self.real {
					self.now = start.elapsed().as_secs_f64();
				}
				self.run = Some((self.now, 0));
				self.answer(r[0], &[0]);
			}
			command::STOP => {
				self.run = None;
				self.answer(r[0], &[0]);
			}
			other => self.refuse(other, 0x31),
		}
		Ok(())
	}

	fn receive(&mut self, timeout: Duration) -> io::Result<Option<Report>> {
		if let Some(r) = self.out.pop_front() {
			return Ok(Some(r));
		}
		if let Some(start) = self.real {
			self.now = start.elapsed().as_secs_f64();
		}
		let end = self.now + timeout.as_secs_f64();
		while let Some((start, taken)) = self.run {
			if self.faults.unplugged_after.is_some_and(|n| taken >= n) {
				return Err(io::ErrorKind::NotConnected.into());
			}
			// A fast Go!Link sends its readings by threes.
			let count = if self.curve == Curve::Syringe && self.period < 0.02 {
				3
			} else {
				1
			};
			let due = start + (taken + count - 1) as f64 * self.period;
			if due > end || self.faults.silent_after.is_some_and(|n| taken >= n) {
				break;
			}
			self.wait(due);
			self.run = Some((start, taken + count));
			if self.faults.lost.contains(&taken) {
				continue;
			}
			if self.faults.noise {
				self.out.push_back([0x3F, 0xFF, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5, 0xA5]);
			}
			return Ok(Some(self.readings(start, taken, count)));
		}
		self.wait(end);
		Ok(None)
	}
}

/// A few counts up or down, as a real converter gives; the same for the same reading.
fn flicker(n: u64) -> i32 {
	(n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 61) as i32 - 3
}

/// The number of the gas pressure sensor.
const PRESSURE: u8 = 24;

fn temperature_record() -> [u8; SIZE] {
	let (a, b) = COOLING;
	let pages = [(a, b, "(C)"), (a * 1.8 + 32.0, b * 1.8, "(F)"), (a + 273.15, b, "(K)")];
	record(60, "Temperature", "Temp", 0.5, 0.5, (0.0, 100.0), &pages)
}

fn pressure_record() -> [u8; SIZE] {
	let pages = [(SYRINGE.0, SYRINGE.1, "(kPa)"), (0.0, SYRINGE.1 / 101.325, "(atm)")];
	record(PRESSURE, "Gas Pressure", "Pressure", 0.002, 0.5, (0.0, 210.0), &pages)
}

fn record(
	number: u8,
	name: &str,
	short: &str,
	fastest: f32,
	typical: f32,
	range: (f32, f32),
	pages: &[(f32, f32, &str)],
) -> [u8; SIZE] {
	let mut b = [0; SIZE];
	let mut put = |at: usize, part: &[u8]| b[at..at + part.len()].copy_from_slice(part);
	put(0, &[1, number]);
	put(8, name.as_bytes());
	put(28, short.as_bytes());
	put(44, &fastest.to_le_bytes());
	put(48, &typical.to_le_bytes());
	put(57, &[14, 1]);
	put(59, &range.0.to_le_bytes());
	put(63, &range.1.to_le_bytes());
	put(68, &[pages.len() as u8 - 1, 0]);
	for (i, (a, slope, unit)) in pages.iter().enumerate() {
		put(70 + 19 * i, &a.to_le_bytes());
		put(74 + 19 * i, &slope.to_le_bytes());
		put(82 + 19 * i, unit.as_bytes());
	}
	b[SIZE - 1] = b[..SIZE - 1].iter().fold(0, |s, x| s ^ x);
	b
}

/// The factory calibration of a Go!Link that needs no correction.
fn flash() -> Vec<u8> {
	let mut b = vec![0, FLASH_SIGNATURE, 0, 0, 0, 0, 0, 0];
	b.extend(1f32.to_be_bytes());
	b.extend(1f32.to_be_bytes());
	b.resize(24, 0);
	b
}
