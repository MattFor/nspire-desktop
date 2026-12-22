//! The lists of values TI's Python editor offers for some snippet fields.

/// A field's character, what stands before each inserted value, and the choices, `|` between them. A choice that
/// inserts something other than its label has it after a tab **\[TI\]** (phoenix.dll's table of field lists).
const CHOICES: &[(char, &str, &str)] = &[
	('\u{E014}', "", "degrees|radians|gradians\tgrads"),
	('\u{E015}', "", "grid units\tunits|m|revs"),
	('\u{E016}', "", "grid units/s\tunits/s|m/s|revs/s"),
	('\u{E017}', "", "units/s|m/s|revs/s"),
	('\u{E018}', "", "IN 1|IN 2|IN 3"),
	('\u{E019}', "", "OUT 1|OUT 2|OUT 3"),
	('\u{E01A}', "", "BB 1|BB 2|BB 3|BB 4|BB 5|BB 6|BB 7|BB 8|BB 9|BB 10"),
	('\u{E01C}', "", "o|+|x|."),
	('\u{E01D}', "", "off|on|axes|window"),
	('\u{E01E}', "", "thin|medium|thick"),
	('\u{E01F}', "", "solid|dotted|dashed"),
	(
		'\u{E027}',
		"",
		"temperature|lightlevel|pressure (old)\tpressure|pressure2 (new)\tpressure2|pH|force10 (+-10N)\tforce10|force50 (+-50N)\tforce50|accelerometer (lowG)\taccelerometer|generic",
	),
	('\u{E02B}', "", "left|center|right"),
	('\u{E051}', "", "left|center|right"),
	('\u{E052}', "", "left|center|right"),
	('\u{E055}', "", "default|arrow"),
	('\u{E056}', "", "solid|dotted|dashed"),
	('\u{E05E}', "", "thin|medium|thick"),
	('\u{E061}', "", "IN 1|IN 2|IN 3|BB 5|BB 6|BB 7"),
	(
		'\u{E062}',
		"",
		"IN 1|IN 2|IN 3|BB 1|BB 2|BB 3|BB 4|BB 5|BB 6|BB 7|BB 8|BB 9|BB 10",
	),
	(
		'\u{E063}',
		"",
		"OUT 1|OUT 2|OUT 3|BB 1|BB 2|BB 3|BB 4|BB 5|BB 6|BB 7|BB 8|BB 9|BB 10",
	),
	('\u{E071}', "", "cw|ccw"),
	('\u{E072}', "", "cw|ccw"),
	('\u{E07E}', "", "IN 1|IN 2"),
	(
		'\u{E083}',
		"",
		"pin0|pin1|pin2|pin3|pin4|pin5|pin6|pin7|pin8|pin9|pin10|pin11|pin12|pin13|pin14|pin15|pin16",
	),
	('\u{E085}', "", "0|1|2|3|4|5|6|7|8|9"),
	('\u{E086}', "", "0|1|2|3|4"),
	('\u{E087}', "", "0|1|2|3|4"),
	(
		'\u{E088}',
		"music.",
		"DADADADUM|ENTERTAINER|PRELUDE|ODE|NYAN|RINGTONE|FUNK|BLUES|BIRTHDAY|WEDDING|FUNERAL|PUNCHLINE|PYTHON|BADDY|CHASE|BA_DING|WAWAWAWAA|JUMP_UP|JUMP_DOWN|POWER_UP|POWER_DOWN",
	),
	(
		'\u{E089}',
		"",
		"quarter note = 4 ticks\t4|half note = 8 ticks\t8|whole note = 16 ticks\t16|eighth note = 2 ticks\t2",
	),
	(
		'\u{E08B}',
		"Sound.",
		"GIGGLE|HAPPY|HELLO|MYSTERIOUS|SAD|SLIDE|SOARING|SPRING|TWINKLE|YAWN",
	),
	('\u{E08C}', "SoundEvent.", "QUIET|LOUD"),
	('\u{E08D}', "", "shake|face up|face down|up|down|left|right|3g|6g|8g"),
	('\u{E08E}', "", "0 (Low)\t0|1 (High)\t1"),
	('\u{E090}', "", "red|green|blue|yellow|cyan|magenta|black|gray|white"),
	('\u{E09A}', "", "show|hide"),
	(
		'\u{E0A0}',
		"Image.",
		"HAPPY|SAD|HEART|HEART_SMALL|CONFUSED|ANGRY|ASLEEP|SURPRISED|SILLY|FABULOUS|MEH|SMILE|YES|NO|MUSIC_CROTCHET|MUSIC_QUAVER|MUSIC_QUAVERS|TI_LOGO|TRIANGLE|TRIANGLE_LEFT|CHESSBOARD|DIAMOND|DIAMOND_SMALL|SQUARE|SQUARE_SMALL|RABBIT|COW|PITCHFORK|XMAS|PACMAN|TARGET|TSHIRT|ROLLERSKATE|DUCK|HOUSE|TORTOISE|BUTTERFLY|STICKFIGURE|GHOST|SWORD|GIRAFFE|SKULL|UMBRELLA|SNAKE|CLOCK12|CLOCK11|CLOCK10|CLOCK9|CLOCK8|CLOCK7|CLOCK6|CLOCK5|CLOCK4|CLOCK3|CLOCK2|CLOCK1|ARROW_N|ARROW_NE|ARROW_E|ARROW_SE|ARROW_S|ARROW_SW|ARROW_W|ARROW_NW",
	),
	(
		'\u{E0A1}',
		"",
		"C|D|E|F|G|A|B|R (Rest)\tR|Cb|Db|Eb|Fb|Gb|Ab|Bb|C#|D#|E#|F#|G#|A#|B#",
	),
	('\u{E0A2}', "", "0|1|2|3|4|5|6|7|8"),
	('\u{E0A5}', "", "one|two|three|top"),
	('\u{E0AA}', "", "temperature|pressure|light|force|other\t\"\""),
	(
		'\u{E0AC}',
		"",
		"red|green|blue|yellow|cyan|magenta|orange|gray|white|off",
	),
	(
		'\u{E0AD}',
		"",
		"Horse|Cat|Dog|Dinosaur|Lion|Goat|Crocodile|Elephant|Beeps|Lasers|Train Whistle|Gobble|Buzz|Ay Yai Yai|Squeak|Hi|Huh|Uh Oh|Okay|Sigh|Tada|Wee|Bye|Fire Siren|Truck Horn|Car Engine|Car Tire Squeal|Helicopter|Jet Plane|Boat",
	),
	('\u{E0AE}', "", "all|left|right|front"),
	(
		'\u{E0AF}',
		"",
		"on|off|happy|upside_down_happy|brow|alternate_left|alternate_right",
	),
	('\u{E0B0}', "", "front|behind|left|right"),
	('\u{E0B2}', "", "grid units/s|m/s"),
	('\u{E0B3}', "", "grid units|m"),
	('\u{E0B6}', "", "degrees|radians"),
];

/// The choices for the snippet field `field`, each its label and the text it inserts; empty for a field to type in.
pub fn of(field: char) -> Vec<(String, String)> {
	let Ok(i) = CHOICES.binary_search_by_key(&field, |c| c.0) else {
		return Vec::new();
	};
	let (_, before, list) = CHOICES[i];
	list.split('|')
		.map(|c| {
			let (label, value) = c.split_once('\t').unwrap_or((c, c));
			(label.to_owned(), format!("{before}{value}"))
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model::pymenu::{EDITOR, SHELL, hint, is_field, snippets};

	#[test]
	fn a_choice_inserts_its_label_or_the_name_python_knows() {
		let values = |c| of(c).into_iter().map(|(_, v)| v).collect::<Vec<_>>();
		assert_eq!(values('\u{E01D}'), ["off", "on", "axes", "window"]);
		assert_eq!(values('\u{E014}'), ["degrees", "radians", "grads"]);
		assert_eq!(values('\u{E015}'), ["units", "m", "revs"]);
		assert_eq!(of('\u{E014}')[2].0, "gradians");
		assert_eq!(of('\u{E08C}')[1], ("LOUD".to_owned(), "SoundEvent.LOUD".to_owned()));
		assert!(of('\u{E002}').is_empty(), "a name is typed");
	}

	#[test]
	fn the_list_is_sorted_and_names_fields_with_a_hint() {
		assert!(CHOICES.is_sorted_by(|a, b| a.0 < b.0));
		let fields = |menu| {
			snippets(menu)
				.into_iter()
				.flat_map(|(_, _, t)| t.chars())
				.filter(|&c| is_field(c))
		};
		let offered = fields(EDITOR).chain(fields(SHELL)).filter(|&c| !of(c).is_empty());
		let offered: std::collections::BTreeSet<char> =
			offered.inspect(|&c| assert!(hint(c).is_some(), "{c:?}")).collect();
		assert!(
			offered.is_superset(&['\u{E01D}', '\u{E056}', '\u{E05E}'].into()),
			"{offered:?}"
		);
	}
}
