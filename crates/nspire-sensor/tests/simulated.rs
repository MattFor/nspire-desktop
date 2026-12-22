//! Every kind of sensor against a simulated device that speaks its bytes.
#![allow(clippy::expect_used, missing_docs)]

use std::sync::mpsc::channel;
use std::time::Duration;

use nspire_sensor::sim::{Curve, Device, Faults, devices};
use nspire_sensor::{Error, Event, Kind, Reading, Sensor, Stream};

const TURN: Duration = Duration::from_millis(100);

fn open(curve: Curve, faults: Faults) -> Result<Sensor<Device>, Error> {
	let mut device = Device::new(curve);
	device.faults = faults;
	Sensor::open(curve.kind(), device)
}

/// Readings until the count is reached or the sensor fails.
fn collect(sensor: &mut Sensor<Device>, count: usize) -> (Vec<Reading>, Option<Error>) {
	let mut got = Vec::new();
	while got.len() < count {
		match sensor.next(TURN) {
			Ok(r) => got.extend(r),
			Err(e) => return (got, Some(e)),
		}
	}
	(got, None)
}

/// Every reading is the curve's value at its time, but for the converter's steps and flicker.
fn follows(curve: Curve, sensor: &Sensor<Device>, got: &[Reading], interval: f64, start: f64, off: f64) {
	for r in got {
		let value = sensor.about().value(0, r.volts);
		let wanted = curve.at(start + r.index as f64 * interval);
		assert!((value - wanted).abs() < off, "{r:?}: {value} for {wanted}");
	}
}

/// A document can hold any number as the interval.
#[test]
fn an_impossible_interval_is_refused() {
	let mut s = open(Curve::Cooling, Faults::default()).expect("open");
	for bad in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
		assert!(matches!(s.start(bad), Err(Error::Interval)), "{bad}");
	}
	for odd in [1e-300, 1e300] {
		s.start(odd).expect("the nearest the device can");
	}
}

#[test]
fn a_go_temp_names_itself_and_follows_the_cooling_cup() {
	let mut s = open(Curve::Cooling, Faults::default()).expect("open");
	let m = s.about().clone();
	assert_eq!(
		(m.number, m.name.as_str(), m.short.as_str()),
		(60, "Temperature", "Temp")
	);
	let units: Vec<_> = m.pages.iter().map(|p| p.unit.as_str()).collect();
	assert_eq!(units, ["°C", "°F", "K"]);
	s.start(1.0).expect("start");
	let (got, end) = collect(&mut s, 600);
	assert!(end.is_none());
	assert!(got.iter().enumerate().all(|(i, r)| r.index == i as u64));
	follows(Curve::Cooling, &s, &got, 1.000_064, 0.0, 0.05);
	let (c, f) = (m.value(0, got[0].volts), m.value(1, got[0].volts));
	assert!((c * 1.8 + 32.0 - f).abs() < 1e-3, "{c} °C is {f} °F");
}

#[test]
fn a_go_motion_follows_the_spring_in_metres_and_feet() {
	let mut s = open(Curve::Swing, Faults::default()).expect("open");
	s.start(0.02).expect("start");
	let (got, _) = collect(&mut s, 200);
	follows(Curve::Swing, &s, &got, 0.02, 0.0, 1e-4);
	assert_eq!(s.about().pages[1].unit, "ft");
	assert!((s.about().value(1, 1.0) - 3.280_84).abs() < 1e-5);
}

#[test]
fn a_go_link_reads_its_sensors_memory_and_packs_fast_readings() {
	let mut s = open(Curve::Syringe, Faults::default()).expect("open");
	assert_eq!(s.about().name, "Gas Pressure");
	s.start(0.005).expect("start");
	let (got, _) = collect(&mut s, 1000);
	assert!(got.iter().enumerate().all(|(i, r)| r.index == i as u64));
	follows(Curve::Syringe, &s, &got, 0.005, 0.0, 0.05);
}

#[test]
fn a_pause_longer_than_the_clock_of_the_device_keeps_every_nth_reading() {
	let mut s = open(Curve::Syringe, Faults::default()).expect("open");
	s.start(200.0).expect("start");
	let (got, _) = collect(&mut s, 5);
	assert_eq!(got.iter().map(|r| r.index).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
	follows(Curve::Syringe, &s, &got, 200.0, 0.0, 0.05);
}

#[test]
fn a_new_run_counts_from_zero() {
	let mut s = open(Curve::Swing, Faults::default()).expect("open");
	for _ in 0..2 {
		s.start(0.1).expect("start");
		assert_eq!(collect(&mut s, 3).0[0].index, 0);
	}
	s.stop().expect("stop");
	assert_eq!(s.next(TURN).expect("quiet"), None);
}

#[test]
fn a_lost_or_impossible_reading_leaves_a_gap_and_moves_no_other() {
	for faults in [
		Faults {
			lost: 3..5,
			..Faults::default()
		},
		Faults {
			impossible: 3..5,
			..Faults::default()
		},
	] {
		for curve in [Curve::Cooling, Curve::Swing] {
			let mut s = open(curve, faults.clone()).expect("open");
			s.start(1.0).expect("start");
			let (got, _) = collect(&mut s, 5);
			assert_eq!(
				got.iter().map(|r| r.index).collect::<Vec<_>>(),
				[0, 1, 2, 5, 6],
				"{curve:?}"
			);
		}
	}
}

#[test]
fn an_unplugged_sensor_ends_the_run_and_keeps_what_came() {
	let mut s = open(
		Curve::Cooling,
		Faults {
			unplugged_after: Some(7),
			..Faults::default()
		},
	)
	.expect("open");
	s.start(1.0).expect("start");
	let (got, end) = collect(&mut s, 100);
	assert_eq!(got.len(), 7);
	assert!(matches!(end, Some(Error::Io(_))), "{end:?}");
}

#[test]
fn a_silent_sensor_is_given_up() {
	let mut s = open(
		Curve::Cooling,
		Faults {
			silent_after: Some(4),
			..Faults::default()
		},
	)
	.expect("open");
	s.start(1.0).expect("start");
	let (got, end) = collect(&mut s, 100);
	assert_eq!(got.len(), 4);
	assert!(matches!(end, Some(Error::Silent)), "{end:?}");
}

#[test]
fn nonsense_on_the_line_is_skipped() {
	let mut s = open(
		Curve::Cooling,
		Faults {
			noise: true,
			..Faults::default()
		},
	)
	.expect("open");
	s.start(1.0).expect("start");
	let (got, end) = collect(&mut s, 50);
	assert!(end.is_none());
	follows(Curve::Cooling, &s, &got, 1.000_064, 0.0, 0.05);
}

#[test]
fn a_damaged_or_missing_description_is_refused() {
	let damaged = Faults {
		damaged_memory: true,
		..Faults::default()
	};
	assert!(matches!(open(Curve::Cooling, damaged.clone()), Err(Error::Memory)));
	assert!(matches!(open(Curve::Syringe, damaged), Err(Error::Memory)));
	let empty = Faults {
		empty: true,
		..Faults::default()
	};
	assert!(matches!(open(Curve::Syringe, empty), Err(Error::NoSensor)));
}

#[test]
fn a_go_link_that_still_starts_is_asked_again() {
	let slow = |starting| Faults {
		starting,
		..Faults::default()
	};
	assert!(open(Curve::Syringe, slow(10)).is_ok());
	assert!(matches!(open(Curve::Syringe, slow(100)), Err(Error::Refused(..))));
}

#[test]
fn a_stream_reads_on_its_own_thread_and_ends_when_it_is_dropped() {
	let ports = devices("motion").expect("ports");
	assert_eq!(ports[0].kind, Kind::Motion);
	let (tell, told) = channel();
	let stream = Stream::new(ports[0].clone(), move |e| {
		// The test may be over first.
		let _ = tell.send(e);
	});
	let next = || told.recv_timeout(Duration::from_secs(10));
	assert!(matches!(next(), Ok(Event::Ready(_))));
	stream.start(1, 0.05);
	assert!(matches!(next(), Ok(Event::Reading(1, Reading { index: 0, .. }))));
	stream.start(2, 0.05);
	let first = loop {
		match next().expect("an event") {
			Event::Reading(2, r) => break r.index,
			Event::Reading(1, _) => {}
			other => panic!("{other:?}"),
		}
	};
	assert_eq!(first, 0);
	drop(stream);
	while next().is_ok() {}
	assert!(told.try_recv().is_err());
	assert!(devices("thermometer").is_err());
}
