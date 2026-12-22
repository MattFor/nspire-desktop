//! TI's built-in units and physical constants (`_m`, `_km`, `_°C`, `_c`, …).
//!
//! The names and sizes are those of TI's software 6.3 (Catalog, Units), written here without the underscore. TI
//! compares them without case (`_KM` is `_km`), and reads both micro signs (U+00B5, U+03BC) and both ohms alike.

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
	/// The size as an exact expression, where `factor` is not a short decimal (Exact mode); else empty.
	pub exact: &'static str,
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
const CONDUCTANCE: Dimension = dim(-2, -1, 3, 2, 0, 0, 0);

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
		exact: "",
		offset: 0.0,
		dimension,
	}
}

/// A unit whose size is `exact`.
const fn x(unit: Unit, exact: &'static str) -> Unit {
	Unit { exact, ..unit }
}

/// TI's units, grouped by category in the order of the Unit Conversions list.
pub const UNITS: &[Unit] = &[
	u("m", "Length", "metre", 1.0, LENGTH),
	u("cm", "Length", "centimetre", 0.01, LENGTH),
	u("mm", "Length", "millimetre", 0.001, LENGTH),
	u("km", "Length", "kilometre", 1000.0, LENGTH),
	u("µm", "Length", "micrometre", 1e-6, LENGTH),
	u("nm", "Length", "nanometre", 1e-9, LENGTH),
	u("dm", "Length", "decimetre", 0.1, LENGTH),
	u("Å", "Length", "ångström", 1e-10, LENGTH),
	u("Ang", "Length", "ångström", 1e-10, LENGTH),
	u("fm", "Length", "fermi", 1e-15, LENGTH),
	u("in", "Length", "inch", 0.0254, LENGTH),
	u("ft", "Length", "foot", 0.3048, LENGTH),
	u("yd", "Length", "yard", 0.9144, LENGTH),
	u("mi", "Length", "mile", 1609.344, LENGTH),
	u("mil", "Length", "mil", 2.54e-5, LENGTH),
	u("rod", "Length", "rod", 5.0292, LENGTH),
	u("fath", "Length", "fathom", 1.8288, LENGTH),
	u("Nmi", "Length", "nautical mile", 1852.0, LENGTH),
	u("ltyr", "Length", "light year", 9.460_730_472_580_8e15, LENGTH),
	u("pc", "Length", "parsec", 3.085_678e16, LENGTH),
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
	u("flozUK", "Volume", "imperial fluid ounce", 2.841_306_25e-5, VOLUME),
	u("s", "Time", "second", 1.0, TIME),
	u("ms", "Time", "millisecond", 1e-3, TIME),
	u("µs", "Time", "microsecond", 1e-6, TIME),
	u("ns", "Time", "nanosecond", 1e-9, TIME),
	u("min", "Time", "minute", 60.0, TIME),
	u("hr", "Time", "hour", 3600.0, TIME),
	u("day", "Time", "day", 86400.0, TIME),
	u("week", "Time", "week", 604_800.0, TIME),
	u("yr", "Time", "year", 31_556_925.974_7, TIME),
	x(u("knot", "Velocity", "knot", 1852.0 / 3600.0, VELOCITY), "463/900"),
	x(
		u("kph", "Velocity", "kilometre per hour", 1000.0 / 3600.0, VELOCITY),
		"5/18",
	),
	u("mph", "Velocity", "mile per hour", 0.44704, VELOCITY),
	Unit {
		name: "°C",
		category: "Temperature",
		description: "degree Celsius",
		factor: 1.0,
		exact: "",
		offset: 273.15,
		dimension: TEMPERATURE,
	},
	Unit {
		name: "°F",
		category: "Temperature",
		description: "degree Fahrenheit",
		factor: 5.0 / 9.0,
		exact: "5/9",
		offset: 459.67 * 5.0 / 9.0,
		dimension: TEMPERATURE,
	},
	u("°K", "Temperature", "kelvin", 1.0, TEMPERATURE),
	x(u("°R", "Temperature", "degree Rankine", 5.0 / 9.0, TEMPERATURE), "5/9"),
	u("cd", "Luminous intensity", "candela", 1.0, dim(0, 0, 0, 0, 0, 0, 1)),
	u("mol", "Amount of substance", "mole", 1.0, dim(0, 0, 0, 0, 0, 1, 0)),
	u("kg", "Mass", "kilogram", 1.0, MASS),
	u("gm", "Mass", "gram", 1e-3, MASS),
	u("mg", "Mass", "milligram", 1e-6, MASS),
	u("lb", "Mass", "pound", 0.453_592_37, MASS),
	u("oz", "Mass", "ounce", 0.028_349_523_125, MASS),
	u("ton", "Mass", "short ton", 907.184_74, MASS),
	u("mton", "Mass", "metric ton", 1000.0, MASS),
	u("tonne", "Mass", "metric ton", 1000.0, MASS),
	u("tonUK", "Mass", "long ton", 1016.047, MASS),
	u("amu", "Mass", "atomic mass unit", 1.660_539_066_6e-27, MASS),
	x(
		u("slug", "Mass", "slug", 4.448_221_615_260_5 / 0.3048, MASS),
		"4.4482216152605/0.3048",
	),
	u("N", "Force", "newton", 1.0, FORCE),
	u("dyne", "Force", "dyne", 1e-5, FORCE),
	u("kgf", "Force", "kilogram-force", 9.806_65, FORCE),
	u("lbf", "Force", "pound-force", 4.448_221_615_260_5, FORCE),
	u("tonf", "Force", "ton-force", 8_896.443_230_521, FORCE),
	u("J", "Energy", "joule", 1.0, ENERGY),
	u("erg", "Energy", "erg", 1e-7, ENERGY),
	u("kJ", "Energy", "kilojoule", 1000.0, ENERGY),
	u("cal", "Energy", "calorie", 4.1868, ENERGY),
	u("kcal", "Energy", "kilocalorie", 4186.8, ENERGY),
	u("latm", "Energy", "litre-atmosphere", 101.325, ENERGY),
	u("Btu", "Energy", "British thermal unit", 1_055.055_852_62, ENERGY),
	u("eV", "Energy", "electronvolt", 1.602_176_634e-19, ENERGY),
	x(
		u("ftlb", "Energy", "foot-pound", 1.355_817_948_331_400_4, ENERGY),
		"0.3048*4.4482216152605",
	),
	u("kWh", "Energy", "kilowatt-hour", 3.6e6, ENERGY),
	u("W", "Power", "watt", 1.0, POWER),
	u("kW", "Power", "kilowatt", 1000.0, POWER),
	x(
		u("hp", "Power", "horsepower", 745.699_871_582_270_2, POWER),
		"550*0.3048*4.4482216152605",
	),
	u("PS", "Power", "metric horsepower", 735.498_75, POWER),
	u("Pa", "Pressure", "pascal", 1.0, PRESSURE),
	u("kPa", "Pressure", "kilopascal", 1000.0, PRESSURE),
	u("bar", "Pressure", "bar", 1e5, PRESSURE),
	u("atm", "Pressure", "standard atmosphere", 101_325.0, PRESSURE),
	u("mbar", "Pressure", "millibar", 100.0, PRESSURE),
	x(u("torr", "Pressure", "torr", 101_325.0 / 760.0, PRESSURE), "20265/152"),
	u("mmHg", "Pressure", "millimetre of mercury", 133.322_36, PRESSURE),
	x(
		u(
			"inHg",
			"Pressure",
			"inch of mercury",
			101_325.0 * 25.4 / 760.0,
			PRESSURE,
		),
		"514731/152",
	),
	u("mmH2O", "Pressure", "millimetre of water", 9.806_65, PRESSURE),
	u("inH2O", "Pressure", "inch of water", 249.088_91, PRESSURE),
	x(
		u(
			"psi",
			"Pressure",
			"pound per square inch",
			4.448_221_615_260_5 / 0.000_645_16,
			PRESSURE,
		),
		"4.4482216152605/0.00064516",
	),
	u("St", "Kinematic viscosity", "stokes", 1e-4, dim(2, 0, -1, 0, 0, 0, 0)),
	u("P", "Dynamic viscosity", "poise", 0.1, dim(-1, 1, -1, 0, 0, 0, 0)),
	u("Hz", "Frequency", "hertz", 1.0, FREQUENCY),
	u("kHz", "Frequency", "kilohertz", 1e3, FREQUENCY),
	u("MHz", "Frequency", "megahertz", 1e6, FREQUENCY),
	u("GHz", "Frequency", "gigahertz", 1e9, FREQUENCY),
	u("A", "Electric current", "ampere", 1.0, CURRENT),
	u("kA", "Electric current", "kiloampere", 1e3, CURRENT),
	u("mA", "Electric current", "milliampere", 1e-3, CURRENT),
	u("µA", "Electric current", "microampere", 1e-6, CURRENT),
	u("coul", "Charge", "coulomb", 1.0, CHARGE),
	u("V", "Potential", "volt", 1.0, POTENTIAL),
	u("volt", "Potential", "volt", 1.0, POTENTIAL),
	u("mV", "Potential", "millivolt", 1e-3, POTENTIAL),
	u("kV", "Potential", "kilovolt", 1e3, POTENTIAL),
	// U+2126, as TI writes it.
	u("\u{2126}", "Resistance", "ohm", 1.0, RESISTANCE),
	u("ohm", "Resistance", "ohm", 1.0, RESISTANCE),
	u("k\u{2126}", "Resistance", "kilo-ohm", 1e3, RESISTANCE),
	u("M\u{2126}", "Resistance", "megaohm", 1e6, RESISTANCE),
	u("siemens", "Conductance", "siemens", 1.0, CONDUCTANCE),
	u("mho", "Conductance", "mho", 1.0, CONDUCTANCE),
	u("mmho", "Conductance", "millimho", 1e-3, CONDUCTANCE),
	u("µmho", "Conductance", "micromho", 1e-6, CONDUCTANCE),
	u("F", "Capacitance", "farad", 1.0, CAPACITANCE),
	u("pF", "Capacitance", "picofarad", 1e-12, CAPACITANCE),
	u("nF", "Capacitance", "nanofarad", 1e-9, CAPACITANCE),
	u("µF", "Capacitance", "microfarad", 1e-6, CAPACITANCE),
	x(
		u(
			"Oe",
			"Magnetic field strength",
			"oersted",
			1000.0 / (4.0 * std::f64::consts::PI),
			dim(-1, 0, 0, 1, 0, 0, 0),
		),
		"250/π",
	),
	u("T", "Magnetic flux density", "tesla", 1.0, FLUX_DENSITY),
	u("Gs", "Magnetic flux density", "gauss", 1e-4, FLUX_DENSITY),
	u("Wb", "Magnetic flux", "weber", 1.0, FLUX),
	u("henry", "Inductance", "henry", 1.0, INDUCTANCE),
	u("mH", "Inductance", "millihenry", 1e-3, INDUCTANCE),
	u("µH", "Inductance", "microhenry", 1e-6, INDUCTANCE),
	u("nH", "Inductance", "nanohenry", 1e-9, INDUCTANCE),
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

/// TI's physical constants: the values of its software, which differ from the reference guide (p. 262) in the last
/// digits. `_R` is in the guide only.
pub const CONSTANTS: &[PhysicalConstant] = &[
	c("c", "Speed of light", "299792458*_m/_s", 299_792_458.0, VELOCITY),
	c(
		"Cc",
		"Coulomb constant",
		"8987551787.3682*_m/_F",
		8_987_551_787.368_2,
		dim(3, 1, -4, -2, 0, 0, 0),
	),
	c(
		"Fc",
		"Faraday constant",
		"96485.33212331*_coul/_mol",
		96_485.332_123_31,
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
		"1.25663706212E-6*_N/_A^2",
		1.256_637_062_12e-6,
		dim(1, 1, -2, -2, 0, 0, 0),
	),
	c(
		"μb",
		"Bohr magneton",
		"9.2740100783E-24*_A*_m^2",
		9.274_010_078_3e-24,
		dim(2, 0, 0, 1, 0, 0, 0),
	),
	c(
		"Me",
		"Electron rest mass",
		"9.1093837015E-31*_kg",
		9.109_383_701_5e-31,
		MASS,
	),
	c("Mμ", "Muon mass", "1.883531627E-28*_kg", 1.883_531_627e-28, MASS),
	c(
		"Mn",
		"Neutron rest mass",
		"1.67492749804E-27*_kg",
		1.674_927_498_04e-27,
		MASS,
	),
	c(
		"Mp",
		"Proton rest mass",
		"1.67262192369E-27*_kg",
		1.672_621_923_69e-27,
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
		"8.3144626181532*_J/_mol/_°K",
		8.314_462_618_153_2,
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
	c("u", "Atomic mass", "1.6605390666E-27*_kg", 1.660_539_066_6e-27, MASS),
	c(
		"Vm",
		"Molar volume",
		"2.2413969545014E-2*_m^3/_mol",
		2.241_396_954_501_4e-2,
		dim(3, 0, 0, 0, 0, -1, 0),
	),
	c(
		"ε0",
		"Permittivity of a vacuum",
		"8.8541878128E-12*_F/_m",
		8.854_187_812_8e-12,
		dim(-3, -1, 4, 2, 0, 0, 0),
	),
	c(
		"σ",
		"Stefan-Boltzmann constant",
		"5.6703744191844E-8*_W/_m^2/_°K^4",
		5.670_374_419_184_4e-8,
		dim(0, 1, -3, 0, -4, 0, 0),
	),
	c(
		"φ0",
		"Magnetic flux quantum",
		"2.0678338484619E-15*_Wb",
		2.067_833_848_461_9e-15,
		FLUX,
	),
];

fn bare(name: &str) -> &str {
	name.strip_prefix('_').unwrap_or(name)
}

/// The form of a unit's name to compare: small letters, and the Greek letter for the micro sign.
pub fn unit_key(name: &str) -> String {
	bare(name).to_lowercase().replace('µ', "μ")
}

/// The unit with this name (`"km"` or `"_km"`), without case.
pub fn unit(name: &str) -> Option<&'static Unit> {
	let n = unit_key(name);
	UNITS.iter().find(|u| unit_key(u.name) == n)
}

/// The physical constant with this name (`"c"` or `"_c"`), without case.
pub fn constant(name: &str) -> Option<&'static PhysicalConstant> {
	let n = unit_key(name);
	CONSTANTS.iter().find(|c| unit_key(c.name) == n)
}

/// The SI size and dimension of a unit or constant name, as an evaluator needs it.
pub fn quantity(name: &str) -> Option<(f64, Dimension)> {
	unit(name)
		.map(|u| (u.factor, u.dimension))
		.or_else(|| constant(name).map(|c| (c.si, c.dimension)))
}

/// Names of the SI base units, in the order of [`Dimension`]'s exponents.
pub const BASE_UNITS: [&str; 7] = ["m", "kg", "s", "A", "°K", "mol", "cd"];

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{BinaryOp, MathNode, Number};

	#[test]
	fn names_are_unique_and_without_case() {
		let units = UNITS.iter().map(|u| u.name);
		let names: Vec<String> = units.chain(CONSTANTS.iter().map(|c| c.name)).map(unit_key).collect();
		for (i, a) in names.iter().enumerate() {
			assert!(!names[i + 1..].contains(a), "two are named {a}");
		}
		for (name, same) in [
			("_Mm", "mm"),
			("KM", "km"),
			("\u{3bc}m", "\u{b5}m"),
			("\u{3a9}", "\u{2126}"),
			("\u{212b}", "Å"),
		] {
			assert_eq!(unit(name).map(|u| u.name), Some(same), "{name}");
		}
		assert_eq!(constant("Mμ").map(|c| c.description), Some("Muon mass"));
		assert!(unit("furlong").is_none());
	}

	/// The exact sizes agree with the rounded ones, in the 14 digits of a result.
	#[test]
	fn exact_sizes() {
		let approximate = crate::format::DisplaySettings {
			calculation: crate::format::CalculationMode::Approximate,
			..Default::default()
		};
		for u in UNITS.iter().filter(|u| !u.exact.is_empty()) {
			let node = crate::parse(u.exact).expect("valid");
			let v = crate::eval::evaluate(&node, &crate::eval::NoEnvironment, &approximate).expect("a number");
			let crate::eval::Value::Number(v) = v else {
				panic!("{}", u.name)
			};
			assert!((v.to_f64() / u.factor - 1.0).abs() < 1e-13, "{}", u.name);
		}
	}

	/// The SI value and dimension of a constant's text (`9.80665*_m/_s^2`).
	fn unit_value(node: &MathNode) -> Option<(f64, Dimension)> {
		match node {
			MathNode::Number(Number::Float(d)) => Some((d.to_f64(), Dimension::NONE)),
			MathNode::Number(Number::Integer(v)) => Some((v.to_string().parse().ok()?, Dimension::NONE)),
			MathNode::Unit(name) => quantity(name),
			MathNode::Binary { op, lhs, rhs } => {
				let ((a, da), (b, db)) = (unit_value(lhs)?, unit_value(rhs)?);
				match op {
					BinaryOp::Mul => Some((a * b, da * db)),
					BinaryOp::Div => Some((a / b, da / db)),
					BinaryOp::Pow => Some((a.powf(b), da.powi(b as i8))),
					_ => None,
				}
			}
			_ => None,
		}
	}

	#[test]
	fn constants_are_consistent_with_their_units() {
		// Every constant's text parses, and its units multiply out to the stated dimension and SI value.
		for k in CONSTANTS {
			let node = crate::parse(k.value).unwrap_or_else(|e| panic!("{}: {e}", k.name));
			let (value, d) = unit_value(&node).unwrap_or_else(|| panic!("{} has unknown units", k.name));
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
	fn dimensions() {
		assert_eq!(LENGTH * LENGTH, AREA);
		assert_eq!(ENERGY / TIME, POWER);
		assert_eq!(LENGTH.powi(3), VOLUME);
		assert_eq!(Dimension::NONE / TIME, FREQUENCY);
	}
}
