//! An open sensor: commands, answers and readings.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::memory::{Memory, SIZE};
use crate::{Error, Kind, Report, Transport};

/// Commands of the devices.
pub(crate) mod command {
	pub const READ_OWN_MEMORY: u8 = 0x17;
	pub const START: u8 = 0x18;
	pub const STOP: u8 = 0x19;
	pub const INIT: u8 = 0x1A;
	pub const SET_PERIOD: u8 = 0x1B;
	pub const READ_SENSOR_MEMORY: u8 = 0x27;
	pub const SENSOR_ID: u8 = 0x28;
	pub const SET_INPUT: u8 = 0x29;
}

/// Parts of the first byte of an incoming report.
pub(crate) mod header {
	pub const TYPE: u8 = 0xC0;
	pub const READINGS: u8 = 0x00;
	pub const ANSWER: u8 = 0x40;
	pub const INIT_ANSWER: u8 = 0x80;
	pub const ERROR: u8 = 0x20;
	pub const LAST: u8 = 0x10;
	pub const FIRST: u8 = 0x08;
	pub const LENGTH: u8 = 0x07;
}

/// Second byte of a valid factory calibration of a Go!Link.
pub(crate) const FLASH_SIGNATURE: u8 = 0x9C;

/// How long a device may take to answer. A Go!Link reads the memory of its sensor in about half a second.
const ANSWER: Duration = Duration::from_secs(2);
/// How long a Go!Link may take to start after it is plugged in.
const POWER_UP: Duration = Duration::from_secs(6);
/// The pause before a device that still starts is asked again.
const RETRY: Duration = Duration::from_millis(400);

/// One reading of a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
	/// Its place in the run, from 0: it was taken `index` intervals after the start. A gap is a lost reading.
	pub index: u64,
	/// The voltage of the sensor; metres for a Go!Motion. [`Memory::value`] makes a value of it.
	pub volts: f64,
}

/// A Go!Link's correction of its converter: an offset and a slope for ±10 V, then for 0 to 5 V.
type Correction = [(f64, f64); 2];

/// An open device.
pub struct Sensor<T> {
	transport: T,
	kind: Kind,
	about: Memory,
	correction: Option<Correction>,
	/// The sensor id a Go!Link gave.
	id: u32,
	run: Option<Run>,
	/// Reports that came in while the start waited for its answer.
	early: VecDeque<Report>,
	ready: VecDeque<Reading>,
}

/// Readings on their way.
struct Run {
	/// The counter the next report must have.
	counter: Option<u8>,
	/// The device's readings so far.
	taken: u64,
	/// Every how many readings of the device one counts.
	every: u64,
	/// The time the device needs for a reading.
	interval: Duration,
	/// How long nothing came.
	silent: Duration,
}

impl<T: Transport> Sensor<T> {
	/// Resets the device and reads what it measures.
	pub fn open(kind: Kind, transport: T) -> Result<Self, Error> {
		let mut s = Self {
			transport,
			kind,
			about: Memory::motion(),
			correction: None,
			id: 0,
			run: None,
			early: VecDeque::new(),
			ready: VecDeque::new(),
		};
		// Another program may have left reports behind. If it still measures, `ask` skips the rest.
		for _ in 0..64 {
			if s.transport.receive(Duration::ZERO)?.is_none() {
				break;
			}
		}
		s.reset()?;
		match kind {
			Kind::Motion => {}
			Kind::Temp => {
				let record = s.read_memory(command::READ_OWN_MEMORY)?;
				s.about = Memory::read(&record).ok_or(Error::Memory)?;
			}
			Kind::Link => {
				let flash = s.ask(command::READ_OWN_MEMORY, &[0, 24])?;
				s.correction = correction(&flash);
				s.id = s.sensor_id()?;
				s.about = match s.id {
					0 => return Err(Error::NoSensor),
					1..20 => Memory::of_resistor(s.id as u8).ok_or(Error::NoSensor)?,
					_ => Memory::read(&s.read_memory(command::READ_SENSOR_MEMORY)?).ok_or(Error::Memory)?,
				};
				let input = if s.about.ten_volts { 1 } else { 2 };
				s.ask(command::SET_INPUT, &[input])?;
			}
		}
		Ok(s)
	}

	/// What the sensor is.
	pub fn about(&self) -> &Memory {
		&self.about
	}

	/// Starts a run with a reading every `interval` seconds, not faster than the device can. Ends the run before.
	pub fn start(&mut self, interval: f64) -> Result<(), Error> {
		if !(interval.is_finite() && interval > 0.0) {
			return Err(Error::Interval);
		}
		self.stop()?;
		if self.kind == Kind::Link && self.sensor_id()? != self.id {
			return Err(Error::Changed);
		}
		let (tick, least, most) = self.kind.clock();
		let every = (interval / (tick * f64::from(most))).ceil().max(1.0);
		let ticks = (interval / every / tick)
			.round()
			.clamp(f64::from(least), f64::from(most));
		self.ask(command::SET_PERIOD, &(ticks as u32).to_le_bytes())?;
		self.ask(command::START, &[])?;
		self.run = Some(Run {
			counter: None,
			taken: 0,
			every: every as u64,
			interval: Duration::from_secs_f64(ticks * tick),
			silent: Duration::ZERO,
		});
		Ok(())
	}

	/// Ends the run.
	pub fn stop(&mut self) -> Result<(), Error> {
		self.run = None;
		self.early.clear();
		self.ready.clear();
		self.ask(command::STOP, &[]).map(drop)
	}

	/// The next reading of the run, or `None` when none comes within `timeout`.
	pub fn next(&mut self, timeout: Duration) -> Result<Option<Reading>, Error> {
		if let Some(r) = self.ready.pop_front() {
			return Ok(Some(r));
		}
		let report = match self.early.pop_front() {
			Some(r) => Some(r),
			None => self.transport.receive(timeout)?,
		};
		let Some(run) = &mut self.run else { return Ok(None) };
		let Some((counter, raw)) = report.and_then(|r| readings(self.kind, &r)) else {
			run.silent += timeout;
			// A report holds up to three readings.
			let patience = run.interval * 3 + Duration::from_secs(3);
			return if run.silent > patience {
				Err(Error::Silent)
			} else {
				Ok(None)
			};
		};
		run.silent = Duration::ZERO;
		// The counter counts readings, so a jump tells how many are lost.
		run.taken += u64::from(counter.wrapping_sub(run.counter.unwrap_or(counter)));
		run.counter = Some(counter.wrapping_add(raw.len() as u8));
		for r in raw {
			let index = run.taken;
			run.taken += 1;
			if index % run.every != 0 {
				continue;
			}
			let volts = match (self.kind, &self.correction) {
				// No echo came back: nothing is nearer than 0 m or farther than 20 m.
				(Kind::Motion, _) if !(0..=20_000_000).contains(&r) => continue,
				(Kind::Motion, _) => f64::from(r) * 1e-6,
				// The ends of the converter are -256 °C and 256 °C.
				(Kind::Temp, _) if r <= i32::from(i16::MIN) || r >= i32::from(i16::MAX) => continue,
				(_, None) => volts(f64::from(r), self.about.ten_volts),
				(_, Some(c)) => {
					let (offset, slope) = c[usize::from(!self.about.ten_volts)];
					volts(((f64::from(r) + offset) * slope + 0.5).floor(), self.about.ten_volts)
				}
			};
			self.ready.push_back(Reading {
				index: index / run.every,
				volts,
			});
		}
		Ok(self.ready.pop_front())
	}

	fn reset(&mut self) -> Result<(), Error> {
		let parameters: &[u8] = match self.kind {
			Kind::Temp => &[],
			// Say so while the sensor's side still starts.
			Kind::Link => &[1],
			// The host is a computer, not a calculator.
			Kind::Motion => &[2, 0],
		};
		let mut waited = Duration::ZERO;
		loop {
			match self.ask(command::INIT, parameters) {
				Err(Error::Refused(_, 0x30 | 0x40 | 0x41)) if waited < POWER_UP => {
					self.transport.receive(RETRY)?;
					waited += RETRY;
				}
				other => return other.map(drop),
			}
		}
	}

	fn sensor_id(&mut self) -> Result<u32, Error> {
		let id = self.ask(command::SENSOR_ID, &[])?;
		let id = u32::from_le_bytes(id.try_into().map_err(|_| Error::Silent)?);
		Ok(if id > 255 { 0 } else { id })
	}

	fn read_memory(&mut self, from: u8) -> Result<[u8; SIZE], Error> {
		let bytes = self.ask(from, &[0, SIZE as u8])?;
		bytes.try_into().map_err(|_| Error::Memory)
	}

	/// Sends a command and collects its answer.
	fn ask(&mut self, command: u8, parameters: &[u8]) -> Result<Vec<u8>, Error> {
		let mut report = [0; 8];
		report[0] = command;
		report[1..=parameters.len()].copy_from_slice(parameters);
		self.transport.send(report)?;
		let end = Instant::now() + ANSWER;
		let mut answer: Option<Vec<u8>> = None;
		// A device that floods the line must not hold this up either.
		for _ in 0..4096 {
			let left = end.saturating_duration_since(Instant::now());
			let Some(r) = self.transport.receive(left)? else {
				return Err(Error::Silent);
			};
			match r[0] & header::TYPE {
				header::ANSWER | header::INIT_ANSWER => {}
				header::READINGS if command == command::START => {
					self.early.push_back(r);
					continue;
				}
				_ => continue,
			}
			let mut body = &r[1..=usize::from(r[0] & header::LENGTH)];
			if r[0] & header::FIRST != 0 {
				// The answer to a command that was given up may still come.
				if body.first() != Some(&command) {
					answer = None;
					continue;
				}
				body = &body[1..];
				answer = Some(Vec::new());
			}
			let Some(all) = &mut answer else { continue };
			all.extend_from_slice(body);
			if r[0] & header::ERROR != 0 {
				return Err(Error::Refused(command, all.first().copied().unwrap_or(0)));
			}
			if r[0] & header::LAST != 0 {
				return Ok(answer.unwrap_or_default());
			}
		}
		Err(Error::Silent)
	}
}

/// The counter and the raw values of a report with readings.
fn readings(kind: Kind, r: &Report) -> Option<(u8, Vec<i32>)> {
	if r[0] & header::TYPE != header::READINGS {
		return None;
	}
	let raw = match (kind, r[0]) {
		(Kind::Motion, 1) => vec![i32::from_le_bytes([r[2], r[3], r[4], r[5]])],
		(Kind::Temp | Kind::Link, n @ 1..=3) => r[2..2 + 2 * usize::from(n)]
			.chunks(2)
			.map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])))
			.collect(),
		_ => return None,
	};
	Some((r[1], raw))
}

fn volts(raw: f64, ten_volts: bool) -> f64 {
	if ten_volts {
		raw * 10.0 / 32768.0
	} else {
		raw * 2.5 / 32768.0 + 2.5
	}
}

fn correction(flash: &[u8]) -> Option<Correction> {
	if flash.len() < 16 || flash[1] != FLASH_SIGNATURE {
		return None;
	}
	let offset = |at: usize| f64::from(i16::from_be_bytes([flash[at], flash[at + 1]]));
	let slope = |at: usize| {
		f64::from(f32::from_be_bytes([
			flash[at],
			flash[at + 1],
			flash[at + 2],
			flash[at + 3],
		]))
	};
	let c = [(offset(4), slope(8)), (offset(6), slope(12))];
	// Converters are off by a few percent at most.
	c.iter().all(|(_, s)| (0.5..2.0).contains(s)).then_some(c)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::memory::Page;

	#[test]
	fn readings_agree_with_a_recording_of_ti() {
		// Two neighbouring cells of the Go!Temp run in TI's Getting Started document, and the calibration beside them.
		let mut m = Memory::motion();
		m.pages = vec![Page {
			k: [-256.000_488_281, 102.400_001_526, 0.0],
			unit: "°C".into(),
		}];
		for (raw, cell) in [([0x80, 0x24], 163.399_129_927), ([0x20, 0x24], 162.049_129_906)] {
			let (_, values) = readings(Kind::Temp, &[1, 0, raw[0], raw[1], 0, 0, 0, 0]).expect("readings");
			let fahrenheit = m.value(0, volts(f64::from(values[0]), false)) * 9.0 / 5.0 + 32.0;
			assert!((fahrenheit - cell).abs() < 1e-7, "{fahrenheit} for {cell}");
		}
	}

	#[test]
	fn a_damaged_report_holds_no_readings() {
		for first in [0, 4, 0x3F, 0x5A, 0xC1] {
			assert_eq!(readings(Kind::Link, &[first, 0, 1, 2, 3, 4, 5, 6]), None, "{first:02X}");
		}
		assert_eq!(readings(Kind::Motion, &[2, 0, 1, 2, 3, 4, 5, 6]), None);
	}

	#[test]
	fn a_factory_calibration_corrects_the_converter() {
		let mut flash = vec![0, FLASH_SIGNATURE, 0, 0];
		flash.extend(10i16.to_be_bytes());
		flash.extend((-20i16).to_be_bytes());
		flash.extend(1.5f32.to_be_bytes());
		flash.extend(0.5f32.to_be_bytes());
		assert_eq!(correction(&flash), Some([(10.0, 1.5), (-20.0, 0.5)]));
		flash[1] = 0xFF;
		assert_eq!(correction(&flash), None);
	}
}
