//! TI's built-in units and physical constants (`_m`, `_km`, `_°C`, `_c`, …).
//!
//! Names are case-sensitive (`_mm` is millimetres, `_Mm` the muon mass) and written here without the
//! underscore. The constants and their values are TI's table (reference guide p. 262, NIST 2018); its PDF text
//! lost the Greek letters of `_ε0`, `_μ0`, `_μb`, `_σ` and `_φ0`, restored here. Of the units, the guide itself
//! confirms `_m`, `_ft`, `_km`, `_hr`, `_s`, `_kg`, `_mol`, `_J`, `_N`, `_A`, `_F`, `_W`, `_Wb`, `_coul`, `_bar`
//! and the four temperatures; the rest of the catalogue follows TI's unit names from the TI-89 family, which
//! TI-Nspire inherited **\[inferred\]**: check it against the Unit Conversions list of TI's software.

use std::fmt;

/// Exponents of the SI base dimensions: metre, kilogram, second, ampere, kelvin, mole, candela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Dimension(pub [i8; 7]);

const fn dim(m: i8, kg: i8, s: i8, a: i8, k: i8, mol: i8, cd: i8) -> Dimension {
	Dimension([m, kg, s, a, k, mol, cd])
}

impl Dimension {
	/// Dimensionless.
	pub const NONE: Dimension = dim(0, 0, 0, 0, 0, 0, 0);

	/// The dimension of an integer power.
	pub fn powi(self, n: i8) -> Dimension {
		Dimension(self.0.map(|e| e * n))
	}
}

impl std::ops::Mul for Dimension {
	type Output = Dimension;

	/// The dimension of a product.
	#[allow(clippy::suspicious_arithmetic_impl)] // exponents add when quantities multiply
	fn mul(self, other: Dimension) -> Dimension {
		let mut d = self.0;
		for (a, b) in d.iter_mut().zip(other.0) {
			*a += b;
		}
		Dimension(d)
	}
}

impl std::ops::Div for Dimension {
	type Output = Dimension;

	/// The dimension of a quotient.
	fn div(self, other: Dimension) -> Dimension {
		self * other.powi(-1)
	}
}

/// A built-in unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
	/// Name without the underscore, e.g. `km`.
	pub name: &'static str,
	/// Category in the Unit Conversions list.
	pub category: &'static str,
	/// Plain-English name.
	pub description: &'static str,
	/// Size in SI base units: 1 of this unit = `factor` SI units.
	pub factor: f64,
	/// Zero point in kelvin for the temperature scales (`tmpCnv`); 0 for every other unit.
	pub offset: f64,
	/// Physical dimension.
	pub dimension: Dimension,
}

/// A built-in physical constant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalConstant {
	/// Name without the underscore, e.g. `c`.
	pub name: &'static str,
	/// Plain-English name.
	pub description: &'static str,
	/// TI's value with units, in linear text (`299792458*_m/_s`).
	pub value: &'static str,
	/// The value in SI base units.
	pub si: f64,
	/// Physical dimension.
	pub dimension: Dimension,
}

const LENGTH: Dimension = dim(1, 0, 0, 0, 0, 0, 0);
const AREA: Dimension = dim(2, 0, 0, 0, 0, 0, 0);
const VOLUME: Dimension = dim(3, 0, 0, 0, 0, 0, 0);
const TIME: Dimension = dim(0, 0, 1, 0, 0, 0, 0);
const VELOCITY: Dimension = dim(1, 0, -1, 0, 0, 0, 0);
const TEMPERATURE: Dimension = dim(0, 0, 0, 0, 1, 0, 0);
const MASS: Dimension = dim(0, 1, 0, 0, 0, 0, 0);
const FORCE: Dimension = dim(1, 1, -2, 0, 0, 0, 0);
const ENERGY: Dimension = dim(2, 1, -2, 0, 0, 0, 0);
const POWER: Dimension = dim(2, 1, -3, 0, 0, 0, 0);
const PRESSURE: Dimension = dim(-1, 1, -2, 0, 0, 0, 0);
const FREQUENCY: Dimension = dim(0, 0, -1, 0, 0, 0, 0);
const CURRENT: Dimension = dim(0, 0, 0, 1, 0, 0, 0);
const CHARGE: Dimension = dim(0, 0, 1, 1, 0, 0, 0);
const POTENTIAL: Dimension = dim(2, 1, -3, -1, 0, 0, 0);
const RESISTANCE: Dimension = dim(2, 1, -3, -2, 0, 0, 0);
const CAPACITANCE: Dimension = dim(-2, -1, 4, 2, 0, 0, 0);
const FLUX_DENSITY: Dimension = dim(0, 1, -2, -1, 0, 0, 0);
const FLUX: Dimension = dim(2, 1, -2, -1, 0, 0, 0);
const INDUCTANCE: Dimension = dim(2, 1, -2, -2, 0, 0, 0);

const fn u(
	name: &'static str,
	category: &'static str,
	description: &'static str,
	factor: f64,
	dimension: Dimension,
) -> Unit {
	Unit {
		name,
		category,
		description,
		factor,
		offset: 0.0,
		dimension,
	}
}

/// TI's units, grouped by category in the order of the Unit Conversions list.
pub const UNITS: &[Unit] = &[
	u("m", "Length", "metre", 1.0, LENGTH),
	u("cm", "Length", "centimetre", 0.01, LENGTH),
	u("mm", "Length", "millimetre", 0.001, LENGTH),
	u("km", "Length", "kilometre", 1000.0, LENGTH),
	u("µm", "Length", "micrometre", 1e-6, LENGTH),
	u("nm", "Length", "nanometre", 1e-9, LENGTH),
	u("Å", "Length", "ångström", 1e-10, LENGTH),
	u("fermi", "Length", "fermi", 1e-15, LENGTH),
	u("in", "Length", "inch", 0.0254, LENGTH),
	u("ft", "Length", "foot", 0.3048, LENGTH),
	u("yd", "Length", "yard", 0.9144, LENGTH),
	u("mi", "Length", "mile", 1609.344, LENGTH),
	u("mil", "Length", "mil", 2.54e-5, LENGTH),
	u("rod", "Length", "rod", 5.0292, LENGTH),
	u("fath", "Length", "fathom", 1.8288, LENGTH),
	u("Nmi", "Length", "nautical mile", 1852.0, LENGTH),
	u("ltyr", "Length", "light year", 9.460_730_472_580_8e15, LENGTH),
	u("pc", "Length", "parsec", 3.085_677_581_491_367e16, LENGTH),
	u("au", "Length", "astronomical unit", 1.495_978_707e11, LENGTH),
	u("acre", "Area", "acre", 4_046.856_422_4, AREA),
	u("ha", "Area", "hectare", 1e4, AREA),
	u("l", "Volume", "litre", 1e-3, VOLUME),
	u("ml", "Volume", "millilitre", 1e-6, VOLUME),
	u("gal", "Volume", "US gallon", 3.785_411_784e-3, VOLUME),
	u("qt", "Volume", "US quart", 9.463_529_46e-4, VOLUME),
	u("pt", "Volume", "US pint", 4.731_764_73e-4, VOLUME),
	u("cup", "Volume", "US cup", 2.365_882_365e-4, VOLUME),
	u("floz", "Volume", "US fluid ounce", 2.957_352_956_25e-5, VOLUME),
	u("tbsp", "Volume", "tablespoon", 1.478_676_478_125e-5, VOLUME),
	u("tsp", "Volume", "teaspoon", 4.928_921_593_75e-6, VOLUME),
	u("galUK", "Volume", "imperial gallon", 4.546_09e-3, VOLUME),
	u("s", "Time", "second", 1.0, TIME),
	u("ms", "Time", "millisecond", 1e-3, TIME),
	u("µs", "Time", "microsecond", 1e-6, TIME),
	u("ns", "Time", "nanosecond", 1e-9, TIME),
	u("min", "Time", "minute", 60.0, TIME),
	u("hr", "Time", "hour", 3600.0, TIME),
	u("day", "Time", "day", 86400.0, TIME),
	u("wk", "Time", "week", 604_800.0, TIME),
	u("yr", "Time", "year", 31_556_925.974_7, TIME),
	u("knot", "Velocity", "knot", 1852.0 / 3600.0, VELOCITY),
	u("kph", "Velocity", "kilometre per hour", 1000.0 / 3600.0, VELOCITY),
	u("mph", "Velocity", "mile per hour", 1609.344 / 3600.0, VELOCITY),
	Unit {
		name: "°C",
		category: "Temperature",
		description: "degree Celsius",
		factor: 1.0,
		offset: 273.15,
		dimension: TEMPERATURE,
	},
	Unit {
		name: "°F",
		category: "Temperature",
		description: "degree Fahrenheit",
		factor: 5.0 / 9.0,
		offset: 459.67 * 5.0 / 9.0,
		dimension: TEMPERATURE,
	},
	u("°K", "Temperature", "kelvin", 1.0, TEMPERATURE),
	u("°R", "Temperature", "degree Rankine", 5.0 / 9.0, TEMPERATURE),
	u("cd", "Luminous intensity", "candela", 1.0, dim(0, 0, 0, 0, 0, 0, 1)),
	u("mol", "Amount of substance", "mole", 1.0, dim(0, 0, 0, 0, 0, 1, 0)),
	u("kg", "Mass", "kilogram", 1.0, MASS),
	u("gm", "Mass", "gram", 1e-3, MASS),
	u("mg", "Mass", "milligram", 1e-6, MASS),
	u("lb", "Mass", "pound", 0.453_592_37, MASS),
	u("oz", "Mass", "ounce", 0.028_349_523_125, MASS),
	u("ton", "Mass", "short ton", 907.184_74, MASS),
	u("mton", "Mass", "metric ton", 1000.0, MASS),
	u("slug", "Mass", "slug", 14.593_902_937_206, MASS),
	u("N", "Force", "newton", 1.0, FORCE),
	u("dyne", "Force", "dyne", 1e-5, FORCE),
	u("kgf", "Force", "kilogram-force", 9.806_65, FORCE),
	u("lbf", "Force", "pound-force", 4.448_221_615_260_5, FORCE),
	u("tonf", "Force", "ton-force", 8_896.443_230_521, FORCE),
	u("J", "Energy", "joule", 1.0, ENERGY),
	u("erg", "Energy", "erg", 1e-7, ENERGY),
	u("cal", "Energy", "calorie", 4.184, ENERGY),
	u("kcal", "Energy", "kilocalorie", 4184.0, ENERGY),
	u("Btu", "Energy", "British thermal unit", 1_055.055_852_62, ENERGY),
	u("eV", "Energy", "electronvolt", 1.602_176_634e-19, ENERGY),
	u("ftlb", "Energy", "foot-pound", 1.355_817_948_331_4, ENERGY),
	u("kWh", "Energy", "kilowatt-hour", 3.6e6, ENERGY),
	u("W", "Power", "watt", 1.0, POWER),
	u("kW", "Power", "kilowatt", 1000.0, POWER),
	u("hp", "Power", "horsepower", 745.699_871_582_27, POWER),
	u("Pa", "Pressure", "pascal", 1.0, PRESSURE),
	u("kPa", "Pressure", "kilopascal", 1000.0, PRESSURE),
	u("bar", "Pressure", "bar", 1e5, PRESSURE),
	u("atm", "Pressure", "standard atmosphere", 101_325.0, PRESSURE),
	u("torr", "Pressure", "torr", 101_325.0 / 760.0, PRESSURE),
	u("mmHg", "Pressure", "millimetre of mercury", 133.322_387_415, PRESSURE),
	u("inHg", "Pressure", "inch of mercury", 3_386.388_640_341, PRESSURE),
	u("mmH2O", "Pressure", "millimetre of water", 9.806_65, PRESSURE),
	u("inH2O", "Pressure", "inch of water", 249.088_91, PRESSURE),
	u(
		"psi",
		"Pressure",
		"pound per square inch",
		6_894.757_293_168_4,
		PRESSURE,
	),
	u("St", "Kinematic viscosity", "stokes", 1e-4, dim(2, 0, -1, 0, 0, 0, 0)),
	u("P", "Dynamic viscosity", "poise", 0.1, dim(-1, 1, -1, 0, 0, 0, 0)),
	u("Hz", "Frequency", "hertz", 1.0, FREQUENCY),
	u("kHz", "Frequency", "kilohertz", 1e3, FREQUENCY),
	u("MHz", "Frequency", "megahertz", 1e6, FREQUENCY),
	u("GHz", "Frequency", "gigahertz", 1e9, FREQUENCY),
	u("A", "Electric current", "ampere", 1.0, CURRENT),
	u("mA", "Electric current", "milliampere", 1e-3, CURRENT),
	u("µA", "Electric current", "microampere", 1e-6, CURRENT),
	u("coul", "Charge", "coulomb", 1.0, CHARGE),
	u("V", "Potential", "volt", 1.0, POTENTIAL),
	u("mV", "Potential", "millivolt", 1e-3, POTENTIAL),
	u("kV", "Potential", "kilovolt", 1e3, POTENTIAL),
	u("Ω", "Resistance", "ohm", 1.0, RESISTANCE),
	u("kΩ", "Resistance", "kilo-ohm", 1e3, RESISTANCE),
	u("MΩ", "Resistance", "megaohm", 1e6, RESISTANCE),
	u("F", "Capacitance", "farad", 1.0, CAPACITANCE),
	u("pF", "Capacitance", "picofarad", 1e-12, CAPACITANCE),
	u("nF", "Capacitance", "nanofarad", 1e-9, CAPACITANCE),
	u("µF", "Capacitance", "microfarad", 1e-6, CAPACITANCE),
	u(
		"Oe",
		"Magnetic field strength",
		"oersted",
		1000.0 / (4.0 * std::f64::consts::PI),
		dim(-1, 0, 0, 1, 0, 0, 0),
	),
	u("T", "Magnetic flux density", "tesla", 1.0, FLUX_DENSITY),
	u("Gs", "Magnetic flux density", "gauss", 1e-4, FLUX_DENSITY),
	u("Wb", "Magnetic flux", "weber", 1.0, FLUX),
	u("henry", "Inductance", "henry", 1.0, INDUCTANCE),
];

const fn c(
	name: &'static str,
	description: &'static str,
	value: &'static str,
	si: f64,
	dimension: Dimension,
) -> PhysicalConstant {
	PhysicalConstant {
		name,
		description,
		value,
		si,
		dimension,
	}
}

/// TI's physical constants (reference guide p. 262).
pub const CONSTANTS: &[PhysicalConstant] = &[
	c("c", "Speed of light", "299792458*_m/_s", 299_792_458.0, VELOCITY),
	c(
		"Cc",
		"Coulomb constant",
		"8987551792.261*_m/_F",
		8_987_551_792.261,
		dim(3, 1, -4, -2, 0, 0, 0),
	),
	c(
		"Fc",
		"Faraday constant",
		"96485.33212*_coul/_mol",
		96_485.332_12,
		dim(0, 0, 1, 1, 0, -1, 0),
	),
	c(
		"g",
		"Acceleration of gravity",
		"9.80665*_m/_s^2",
		9.806_65,
		dim(1, 0, -2, 0, 0, 0, 0),
	),
	c(
		"Gc",
		"Gravitational constant",
		"6.6743E-11*_m^3/_kg/_s^2",
		6.6743e-11,
		dim(3, -1, -2, 0, 0, 0, 0),
	),
	c(
		"h",
		"Planck's constant",
		"6.62607015E-34*_J*_s",
		6.626_070_15e-34,
		dim(2, 1, -1, 0, 0, 0, 0),
	),
	c(
		"k",
		"Boltzmann's constant",
		"1.380649E-23*_J/_°K",
		1.380_649e-23,
		dim(2, 1, -2, 0, -1, 0, 0),
	),
	c(
		"μ0",
		"Permeability of a vacuum",
		"1.25663706127E-6*_N/_A^2",
		1.256_637_061_27e-6,
		dim(1, 1, -2, -2, 0, 0, 0),
	),
	c(
		"μb",
		"Bohr magneton",
		"9.274009994E-24*_J*_m^2/_Wb",
		9.274_009_994e-24,
		dim(2, 0, 0, 1, 0, 0, 0),
	),
	c(
		"Me",
		"Electron rest mass",
		"9.10938371390E-31*_kg",
		9.109_383_713_9e-31,
		MASS,
	),
	c("Mm", "Muon mass", "1.883531627E-28*_kg", 1.883_531_627e-28, MASS),
	c(
		"Mn",
		"Neutron rest mass",
		"1.67492750058E-27*_kg",
		1.674_927_500_58e-27,
		MASS,
	),
	c(
		"Mp",
		"Proton rest mass",
		"1.67262192595E-27*_kg",
		1.672_621_925_95e-27,
		MASS,
	),
	c(
		"Na",
		"Avogadro's number",
		"6.02214076E23/_mol",
		6.022_140_76e23,
		dim(0, 0, 0, 0, 0, -1, 0),
	),
	c(
		"q",
		"Electron charge",
		"1.602176634E-19*_coul",
		1.602_176_634e-19,
		CHARGE,
	),
	c(
		"R",
		"Pressure constant for water potential",
		"0.0831*_l*_bar/_mol/_°K",
		8.31,
		dim(2, 1, -2, 0, -1, -1, 0),
	),
	c(
		"Rb",
		"Bohr radius",
		"5.29177210903E-11*_m",
		5.291_772_109_03e-11,
		LENGTH,
	),
	c(
		"Rc",
		"Molar gas constant",
		"8.314462618*_J/_mol/_°K",
		8.314_462_618,
		dim(2, 1, -2, 0, -1, -1, 0),
	),
	c(
		"Rdb",
		"Rydberg constant",
		"10973731.568160/_m",
		10_973_731.568_16,
		dim(-1, 0, 0, 0, 0, 0, 0),
	),
	c(
		"Re",
		"Electron radius",
		"2.8179403262E-15*_m",
		2.817_940_326_2e-15,
		LENGTH,
	),
	c("u", "Atomic mass", "1.66053906893E-27*_kg", 1.660_539_068_93e-27, MASS),
	c(
		"Vm",
		"Molar volume",
		"2.241396954E-2*_m^3/_mol",
		2.241_396_954e-2,
		dim(3, 0, 0, 0, 0, -1, 0),
	),
	c(
		"ε0",
		"Permittivity of a vacuum",
		"8.8541878188E-12*_F/_m",
		8.854_187_818_8e-12,
		dim(-3, -1, 4, 2, 0, 0, 0),
	),
	c(
		"σ",
		"Stefan-Boltzmann constant",
		"5.670367E-8*_W/_m^2/_°K^4",
		5.670_367e-8,
		dim(0, 1, -3, 0, -4, 0, 0),
	),
	c(
		"φ0",
		"Magnetic flux quantum",
		"2.067833831E-15*_Wb",
		2.067_833_831e-15,
		FLUX,
	),
];

fn bare(name: &str) -> &str {
	name.strip_prefix('_').unwrap_or(name)
}

/// The unit with this name (`"km"` or `"_km"`, case-sensitive).
pub fn unit(name: &str) -> Option<&'static Unit> {
	let n = bare(name);
	UNITS.iter().find(|u| u.name == n)
}

/// The physical constant with this name (`"c"` or `"_c"`, case-sensitive).
pub fn constant(name: &str) -> Option<&'static PhysicalConstant> {
	let n = bare(name);
	CONSTANTS.iter().find(|c| c.name == n)
}

/// The SI size and dimension of a unit or constant name, as an evaluator needs it.
pub fn quantity(name: &str) -> Option<(f64, Dimension)> {
	unit(name)
		.map(|u| (u.factor, u.dimension))
		.or_else(|| constant(name).map(|c| (c.si, c.dimension)))
}

/// Names of the SI base units, in the order of [`Dimension`]'s exponents.
pub const BASE_UNITS: [&str; 7] = ["m", "kg", "s", "A", "°K", "mol", "cd"];

/// The unit a result of this dimension shows in (SI unit system): the first unit of the dimension with size 1 and
/// no zero offset (`_m`, `_J`, `_°K`); `None` when there is none and the result is written in [`BASE_UNITS`].
pub fn si_unit(d: Dimension) -> Option<&'static Unit> {
	UNITS
		.iter()
		.find(|u| u.dimension == d && u.factor == 1.0 && u.offset == 0.0)
}

/// Why a conversion failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
	/// No unit has this name.
	Unknown(String),
	/// The units measure different things (TI: "Inconsistent units").
	Incompatible,
}

impl fmt::Display for UnitError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			UnitError::Unknown(n) => write!(f, "unknown unit _{}", bare(n)),
			UnitError::Incompatible => f.write_str("Inconsistent units"),
		}
	}
}

impl std::error::Error for UnitError {}

fn lookup(name: &str) -> Result<&'static Unit, UnitError> {
	unit(name).ok_or_else(|| UnitError::Unknown(name.to_owned()))
}

/// `value_from▶_to` for single units: temperatures convert as differences, as TI's `▶` does (use
/// [`convert_temperature`] for `tmpCnv`).
pub fn convert(value: f64, from: &str, to: &str) -> Result<f64, UnitError> {
	let (a, b) = (lookup(from)?, lookup(to)?);
	if a.dimension != b.dimension {
		return Err(UnitError::Incompatible);
	}
	Ok(value * a.factor / b.factor)
}

/// `tmpCnv` (`delta` false: a temperature reading, zero points apply) and `ΔtmpCnv` (`delta` true: a
/// temperature difference).
pub fn convert_temperature(value: f64, from: &str, to: &str, delta: bool) -> Result<f64, UnitError> {
	let (a, b) = (lookup(from)?, lookup(to)?);
	if a.dimension != TEMPERATURE || b.dimension != TEMPERATURE {
		return Err(UnitError::Incompatible);
	}
	if delta {
		return Ok(value * a.factor / b.factor);
	}
	let kelvin = value * a.factor + a.offset;
	Ok((kelvin - b.offset) / b.factor)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn close(a: f64, b: f64) -> bool {
		(a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
	}

	#[test]
	fn names_are_unique_and_case_sensitive() {
		for (i, a) in UNITS.iter().enumerate() {
			assert!(
				UNITS[i + 1..].iter().all(|b| b.name != a.name),
				"duplicate unit {}",
				a.name
			);
		}
		for (i, a) in CONSTANTS.iter().enumerate() {
			assert!(
				CONSTANTS[i + 1..].iter().all(|b| b.name != a.name),
				"duplicate constant {}",
				a.name
			);
		}
		assert_eq!(unit("_mm").map(|u| u.description), Some("millimetre"));
		assert_eq!(constant("Mm").map(|c| c.description), Some("Muon mass"));
		assert!(unit("MM").is_none());
	}

	#[test]
	fn conversions_match_ti() {
		// 3*_m▶_ft = 9.84252*_ft (reference guide).
		assert!(close(
			convert(3.0, "_m", "_ft").expect("same dimension"),
			9.842_519_685_039_37
		));
		// convert(12_m,_ft) = 39.3700787402_ft.
		assert!(close(
			convert(12.0, "m", "ft").expect("same dimension"),
			39.370_078_740_157_48
		));
		assert!(close(convert(1.0, "km", "m").expect("same dimension"), 1000.0));
		assert_eq!(convert(1.0, "m", "s"), Err(UnitError::Incompatible));
		assert!(matches!(convert(1.0, "m", "furlong"), Err(UnitError::Unknown(_))));
	}

	#[test]
	fn temperatures_match_ti() {
		// tmpCnv and ΔtmpCnv examples of the reference guide.
		let t = |v, a, b, d| convert_temperature(v, a, b, d).expect("temperatures");
		assert!(close(t(100.0, "°C", "°F", false), 212.0));
		assert!(close(t(32.0, "°F", "°C", false), 0.0));
		assert!(close(t(0.0, "°C", "°K", false), 273.15));
		assert!(close(t(0.0, "°F", "°R", false), 459.67));
		assert!(close(t(100.0, "°C", "°F", true), 180.0));
		assert!(close(t(180.0, "°F", "°C", true), 100.0));
		assert!(close(t(100.0, "°C", "°K", true), 100.0));
		assert!(close(t(100.0, "°F", "°R", true), 100.0));
		assert!(close(t(1.0, "°C", "°F", true), 1.8));
		assert_eq!(convert_temperature(1.0, "m", "°C", false), Err(UnitError::Incompatible));
	}

	#[test]
	fn constants_are_consistent_with_their_units() {
		// Every constant's text parses, and its units multiply out to the stated dimension and SI value.
		for k in CONSTANTS {
			let node = crate::parse(k.value).unwrap_or_else(|e| panic!("{}: {e}", k.name));
			let (value, d) = crate::eval::unit_value(&node).unwrap_or_else(|| panic!("{} has unknown units", k.name));
			assert_eq!(d, k.dimension, "{}", k.name);
			let tolerance = if k.name == "R" { 1e-3 } else { 1e-9 };
			assert!(
				(value - k.si).abs() <= tolerance * k.si.abs(),
				"{}: {value} vs {}",
				k.name,
				k.si
			);
		}
		assert_eq!(quantity("c").map(|q| q.1), Some(VELOCITY));
		assert_eq!(quantity("ft").map(|q| q.0), Some(0.3048));
	}

	#[test]
	fn results_show_in_si_units() {
		let name = |d| si_unit(d).map(|u| u.name);
		assert_eq!(name(LENGTH), Some("m"));
		assert_eq!(name(ENERGY), Some("J"));
		assert_eq!(name(TEMPERATURE), Some("°K"));
		assert_eq!(name(FREQUENCY), Some("Hz"));
		assert_eq!(name(VELOCITY), None);
		assert_eq!(name(VOLUME), None);
		assert!(BASE_UNITS.iter().all(|b| unit(b).is_some_and(|u| u.factor == 1.0)));
	}

	#[test]
	fn dimensions() {
		assert_eq!(LENGTH * LENGTH, AREA);
		assert_eq!(ENERGY / TIME, POWER);
		assert_eq!(LENGTH.powi(3), VOLUME);
		assert_eq!(Dimension::NONE / TIME, FREQUENCY);
	}
}
