//! The Program Editor's application menu: labels, order, separators and the text each item inserts as TI's software
//! has them.

use super::calcmenu::Item::{self, Action, Insert, Separator, Sub};

/// `setMode` items of the Mode menu: label, mode number, and the settings in TI's order.
macro_rules! mode {
	($label:literal, $n:literal, [$($s:literal => $v:literal),* $(,)?]) => {
		Sub($label, &[$(Insert($s, concat!("setMode(", $n, ",", $v, ")"))),*])
	};
}

/// The Program Editor's menu, in TI's order.
pub const MENU: &[Item] = &[
	Sub(
		"Actions",
		&[
			Action("New...", "insert-program"),
			Action("Open...", "program-open"),
			Action("Import...", "program-import"),
			Action("View...", "program-view"),
			Separator,
			Action("Create Copy...", "program-copy"),
			Action("Rename...", "program-rename"),
			Action("Change Library Access...", "program-access"),
			Separator,
			Action("Comment/Uncomment (Ctrl+T)", "program-comment"),
			Action("Find... (Ctrl+F)", "program-find"),
			Action("Find and Replace... (Ctrl+H)", "program-replace"),
			Action("Go to Line... (Ctrl+G)", "program-line"),
			Separator,
			Action("Go Back", "program-back"),
			Separator,
			Action("Close", "program-close"),
		],
	),
	Sub(
		"Check Syntax & Store",
		&[
			Action("Check Syntax & Store (Ctrl+B)", "program-store"),
			Action("Check Syntax", "program-check"),
			Action("Run (Ctrl+R)", "program-run"),
		],
	),
	Sub(
		"Define Variables",
		&[
			Insert("Local", "Local ▮"),
			Insert("Define", "Define ▮"),
			Insert("Delete Variable", "DelVar ▮"),
			Insert("Func...EndFunc", "Func\n▮\nEndFunc"),
			Insert("Prgm...EndPrgm", "Prgm\n▮\nEndPrgm"),
			Sub(
				"Lock",
				&[
					Insert("Lock Variable", "Lock ▮"),
					Insert("Unlock Variable", "unLock ▮"),
					Insert("Get Lock Info", "getLockInfo(▮)"),
				],
			),
		],
	),
	Sub(
		"Control",
		&[
			Insert("If", "If ▮"),
			Insert("If...Then...EndIf", "If ▮ Then\n\nEndIf"),
			Insert("If...Then...Else...EndIf", "If ▮ Then\n\nElse\n\nEndIf"),
			Insert("ElseIf...Then", "ElseIf ▮ Then\n"),
			Insert("For...EndFor", "For ▮,,\n\nEndFor"),
			Insert("While...EndWhile", "While ▮\n\nEndWhile"),
			Insert("Loop...EndLoop", "Loop\n▮\nEndLoop"),
			Insert("Try...Else...EndTry", "Try\n▮\nElse\n\nEndTry"),
			Insert("ClrErr", "ClrErr"),
			Insert("PassErr", "PassErr"),
			Insert("errCode", "errCode"),
			Insert("warnCodes", "warnCodes(▮)"),
			Insert("Wait", "Wait ▮"),
		],
	),
	Sub(
		"Transfers",
		&[
			Insert("Return", "Return ▮"),
			Insert("Cycle", "Cycle"),
			Insert("Exit", "Exit"),
			Insert("Lbl", "Lbl ▮"),
			Insert("GoTo Lbl", "Goto ▮"),
			Insert("Stop", "Stop"),
		],
	),
	Sub(
		"I/O",
		&[
			Insert("Disp", "Disp ▮"),
			Insert("DispAt", "DispAt ▮"),
			Insert("Request", "Request ▮"),
			Insert("RequestStr", "RequestStr ▮"),
			Insert("Text", "Text ▮"),
			Insert("getKey", "getKey(▮)"),
			Separator,
			Insert("Get", "Get ▮"),
			Insert("GetStr", "GetStr ▮"),
			Insert("Send", "Send ▮"),
			Separator,
			Insert("RefreshProbeVars", "RefreshProbeVars"),
		],
	),
	Sub(
		"Mode",
		&[
			mode!("Display Digits", 1, [
				"Float" => 1, "Float1" => 2, "Float2" => 3, "Float3" => 4, "Float4" => 5, "Float5" => 6,
				"Float6" => 7, "Float7" => 8, "Float8" => 9, "Float9" => 10, "Float10" => 11, "Float11" => 12,
				"Float12" => 13, "Fix0" => 14, "Fix1" => 15, "Fix2" => 16, "Fix3" => 17, "Fix4" => 18,
				"Fix5" => 19, "Fix6" => 20, "Fix7" => 21, "Fix8" => 22, "Fix9" => 23, "Fix10" => 24,
				"Fix11" => 25, "Fix12" => 26,
			]),
			mode!("Angle", 2, ["Radian" => 1, "Degree" => 2, "Gradian" => 3]),
			mode!("Exponential Format", 3, ["Normal" => 1, "Scientific" => 2, "Engineering" => 3]),
			mode!("Real or Complex", 4, ["Real" => 1, "Rectangular" => 2, "Polar" => 3]),
			mode!("Auto or Approx", 5, ["Auto" => 1, "Approximate" => 2, "Exact" => 3]),
			mode!("Vector Format", 6, ["Rectangular" => 1, "Cylindrical" => 2, "Spherical" => 3]),
			mode!("Base", 7, ["Decimal" => 1, "Hex" => 2, "Binary" => 3]),
			mode!("Unit System", 8, ["SI" => 1, "Eng/US" => 2]),
			Insert("Get Mode", "getMode(▮)"),
			Insert("Get Language Info", "getLangInfo()"),
			Insert("Get Platform Info", "getPlatform()"),
		],
	),
	HUB,
	DRAW,
];

/// Items that insert `Send "HEAD ITEM "` with the caret before the closing quote.
macro_rules! send {
	($head:literal, $($item:literal),* $(,)?) => {
		&[$(Insert($item, concat!("Send \"", $head, " ", $item, " ▮\""))),*]
	};
}

/// [`send!`], then the item for `Send "HEAD "` alone.
macro_rules! sends {
	($head:literal, $($item:literal),* $(,)?) => {
		&[
			$(Insert($item, concat!("Send \"", $head, " ", $item, " ▮\"")),)*
			Insert(concat!("Send \"", $head), concat!("Send \"", $head, " ▮\"")),
		]
	};
}

/// Items that insert their own word between spaces: the settings and ports of a `Send` string.
macro_rules! words {
	($($item:literal),* $(,)?) => {
		&[$(Insert($item, concat!(" ", $item, " "))),*]
	};
}

/// The commands of the TI-Innovator Hub and the Rover. The app never has one: a program with them runs as it does in
/// TI's software without one.
const HUB: Item = Sub(
	"Hub",
	&[
		Sub(
			"Send \"SET",
			sends!(
				"SET",
				"LIGHT",
				"COLOR",
				"SOUND",
				"LED",
				"RGB",
				"SPEAKER",
				"POWER",
				"SERVO.CONTINUOUS",
				"ANALOG.OUT",
				"VIB.MOTOR",
				"COLOR.RED",
				"COLOR.GREEN",
				"COLOR.BLUE",
				"BUZZER",
				"RELAY",
				"SERVO",
				"SQUAREWAVE",
				"DIGITAL.OUT",
				"AVERAGING",
				"BBPORT"
			),
		),
		Sub(
			"Send \"READ",
			sends!(
				"READ",
				"BRIGHTNESS",
				"DHT",
				"RANGER",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"MOISTURE",
				"MAGNETIC",
				"VERNIER",
				"ANALOG.IN",
				"DIGITAL.IN",
				"SWITCH",
				"BUTTON",
				"MOTION",
				"POTENTIOMETER",
				"THERMISTOR",
				"AVERAGING",
				"RGB",
				"LOUDNESS",
				"BBPORT"
			),
		),
		Sub(
			"Settings",
			words!(
				"ON",
				"OFF",
				"TO",
				"TIME",
				"BLINK",
				"TEMPERATURE",
				"HUMIDITY",
				"CW",
				"CCW",
				"NAMED",
				"PULLDOWN",
				"INPUT",
				"PH",
				"FORCE10",
				"FORCE50",
				"PRESSURE",
				"PRESSURE2",
				"TEMPO",
				"PATTERN",
				"AND",
				"RATE"
			),
		),
		Insert("Wait", "Wait "),
		Insert("Get", "Get "),
		Insert("eval(", "eval(▮)"),
		Sub(
			"Rover (RV)",
			&[
				Sub(
					"Drive RV",
					send!(
						"RV", "FORWARD", "BACKWARD", "LEFT", "RIGHT", "STOP", "RESUME", "STAY", "TO XY", "TO POLAR",
						"TO ANGLE"
					),
				),
				Sub(
					"Read RV Sensors",
					&[
						Insert("RV.RANGER", "Send \"READ RV.RANGER▮\""),
						Insert("RV.COLORINPUT", "Send \"READ RV.COLORINPUT▮\""),
						Insert("RV.COLORINPUT.RED", "Send \"READ RV.COLORINPUT.RED▮\""),
						Insert("RV.COLORINPUT.GREEN", "Send \"READ RV.COLORINPUT.GREEN▮\""),
						Insert("RV.COLORINPUT.BLUE", "Send \"READ RV.COLORINPUT.BLUE▮\""),
						Insert("RV.COLORINPUT.GRAY", "Send \"READ RV.COLORINPUT.GRAY▮\""),
					],
				),
				Sub(
					"RV Settings",
					words!(
						"SPEED", "TIME", "DISTANCE", "UNITS/S", "M/S", "REVS/S", "UNITS", "M", "REVS", "DEGREES",
						"RADIANS", "GRADS", "XYLINE", "LEFT", "RIGHT", "BRAKE", "COAST", "CW", "CCW"
					),
				),
				Sub(
					"Read RV Path",
					&[
						Insert("RV.WAYPOINT.XYTHDRN", "Send \"READ RV.WAYPOINT.XYTHDRN▮\""),
						Insert("RV.WAYPOINT.PREV", "Send \"READ RV.WAYPOINT.PREV▮\""),
						Insert("RV.WAYPOINT.CMDNUM", "Send \"READ RV.WAYPOINT.CMDNUM▮\""),
						Insert("RV.PATHLIST.X", "Send \"READ RV.PATHLIST.X▮\""),
						Insert("RV.PATHLIST.Y", "Send \"READ RV.PATHLIST.Y▮\""),
						Insert("RV.PATHLIST.TIME", "Send \"READ RV.PATHLIST.TIME▮\""),
						Insert("RV.PATHLIST.HEADING", "Send \"READ RV.PATHLIST.HEADING▮\""),
						Insert("RV.PATHLIST.DISTANCE", "Send \"READ RV.PATHLIST.DISTANCE▮\""),
						Insert("RV.PATHLIST.REVS", "Send \"READ RV.PATHLIST.REVS▮\""),
						Insert("RV.PATHLIST.CMDNUM", "Send \"READ RV.PATHLIST.CMDNUM▮\""),
						Insert("RV.WAYPOINT.X", "Send \"READ RV.WAYPOINT.X▮\""),
						Insert("RV.WAYPOINT.Y", "Send \"READ RV.WAYPOINT.Y▮\""),
						Insert("RV.WAYPOINT.TIME", "Send \"READ RV.WAYPOINT.TIME▮\""),
						Insert("RV.WAYPOINT.HEADING", "Send \"READ RV.WAYPOINT.HEADING▮\""),
						Insert("RV.WAYPOINT.DISTANCE", "Send \"READ RV.WAYPOINT.DISTANCE▮\""),
						Insert("RV.WAYPOINT.REVS", "Send \"READ RV.WAYPOINT.REVS▮\""),
					],
				),
				Sub(
					"RV Color",
					send!("SET", "RV.COLOR", "RV.COLOR.RED", "RV.COLOR.GREEN", "RV.COLOR.BLUE"),
				),
				Sub(
					"RV Setup",
					send!(
						"SET",
						"RV.POSITION",
						"RV.GYRO",
						"RV.GRID.ORIGIN",
						"RV.GRID.M/UNIT",
						"RV.PATH CLEAR",
						"RV MARK"
					),
				),
				Sub(
					"RV Control",
					&[
						Insert("SET RV.MOTORS", "Send \"SET RV.MOTORS ▮\""),
						Insert("SET RV.MOTOR.L", "Send \"SET RV.MOTOR.L ▮\""),
						Insert("SET RV.MOTOR.R", "Send \"SET RV.MOTOR.R ▮\""),
						Insert("SET RV.ENCODERSGYRO 0", "Send \"SET RV.ENCODERSGYRO 0▮\""),
						Insert("READ RV.ENCODERSGYRO", "Send \"READ RV.ENCODERSGYRO▮\""),
						Insert("READ RV.GYRO", "Send \"READ RV.GYRO▮\""),
						Insert("READ RV.DONE", "Send \"READ RV.DONE▮\""),
						Insert("READ RV.ETA", "Send \"READ RV.ETA▮\""),
					],
				),
				Insert("Send \"CONNECT RV\"", "Send \"CONNECT RV▮\""),
				Insert("Send \"DISCONNECT RV\"", "Send \"DISCONNECT RV▮\""),
			],
		),
		Sub(
			"Send \"CONNECT-Output",
			sends!(
				"CONNECT",
				"LED",
				"RGB",
				"SPEAKER",
				"POWER",
				"SERVO.CONTINUOUS",
				"ANALOG.OUT",
				"VIB.MOTOR",
				"BUZZER",
				"RELAY",
				"SERVO",
				"SQUAREWAVE",
				"DIGITAL.OUT",
				"BBPORT"
			),
		),
		Sub(
			"Send \"CONNECT-Input",
			sends!(
				"CONNECT",
				"DHT",
				"RANGER",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"MOISTURE",
				"MAGNETIC",
				"VERNIER",
				"ANALOG.IN",
				"DIGITAL.IN",
				"SWITCH",
				"BUTTON",
				"MOTION",
				"POTENTIOMETER",
				"THERMISTOR",
				"RGB",
				"LOUDNESS",
				"BBPORT"
			),
		),
		Sub(
			"Ports",
			words!(
				"OUT 1", "OUT 2", "OUT 3", "IN 1", "IN 2", "IN 3", "I2C", "BB 1", "BB 2", "BB 3", "BB 4", "BB 5",
				"BB 6", "BB 7", "BB 8", "BB 9", "BB 10", "BBPORT"
			),
		),
		Sub(
			"Send \"RANGE",
			send!(
				"RANGE",
				"BRIGHTNESS",
				"LOUDNESS",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"POTENTIOMETER",
				"MOISTURE",
				"THERMISTOR",
				"ANALOG.IN"
			),
		),
		Sub(
			"Send \"AVERAGE",
			send!(
				"AVERAGE",
				"BRIGHTNESS",
				"LOUDNESS",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"POTENTIOMETER",
				"MOISTURE",
				"THERMISTOR",
				"ANALOG.IN"
			),
		),
		Sub(
			"Send \"DISCONNECT-Output",
			sends!(
				"DISCONNECT",
				"LED",
				"RGB",
				"SPEAKER",
				"POWER",
				"SERVO.CONTINUOUS",
				"ANALOG.OUT",
				"VIB.MOTOR",
				"BUZZER",
				"RELAY",
				"SERVO",
				"SQUAREWAVE",
				"DIGITAL.OUT",
				"BBPORT"
			),
		),
		Sub(
			"Send \"DISCONNECT-Input",
			sends!(
				"DISCONNECT",
				"DHT",
				"RANGER",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"MOISTURE",
				"MAGNETIC",
				"VERNIER",
				"ANALOG.IN",
				"DIGITAL.IN",
				"SWITCH",
				"BUTTON",
				"MOTION",
				"POTENTIOMETER",
				"THERMISTOR",
				"RGB",
				"LOUDNESS",
				"BBPORT"
			),
		),
		Sub(
			"Manage",
			&[
				Insert(
					"Send \"BEGIN\"",
					"Send \"BEGIN\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"ISTI\"",
					"Send \"ISTI\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"WHO\"",
					"Send \"WHO\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"WHAT\"",
					"Send \"WHAT\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"HELP\"",
					"Send \"HELP\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"VERSION\"",
					"Send \"VERSION\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
				Insert(
					"Send \"ABOUT\"",
					"Send \"ABOUT\":DelVar iostr.str0:GetStr iostr.str0:Disp iostr.str0",
				),
			],
		),
		Sub(
			"Send \"COLLECT",
			&[
				Insert("Send \"COLLECT", "Send \"COLLECT ▮\""),
				Insert("BRIGHTNESS", "BRIGHTNESS "),
				Insert("DHT", "DHT "),
				Insert("RANGER", "RANGER "),
				Insert("LIGHTLEVEL", "LIGHTLEVEL "),
				Insert("TEMPERATURE", "TEMPERATURE "),
				Insert("MOISTURE", "MOISTURE "),
				Insert("MAGNETIC", "MAGNETIC "),
				Insert("VERNIER", "VERNIER "),
				Insert("ANALOG.IN", "ANALOG.IN "),
				Insert("DIGITAL.IN", "DIGITAL.IN "),
				Insert("SWITCH", "SWITCH "),
				Insert("BUTTON", "BUTTON "),
				Insert("MOTION", "MOTION "),
				Insert("POTENTIOMETER", "POTENTIOMETER "),
				Insert("THERMISTOR", "THERMISTOR "),
				Insert("LOUDNESS", "LOUDNESS "),
				Insert("BBPORT", "BBPORT "),
			],
		),
		Sub(
			"Send \"READ LIST",
			sends!(
				"READ LIST",
				"BRIGHTNESS",
				"DHT",
				"RANGER",
				"LIGHTLEVEL",
				"TEMPERATURE",
				"MOISTURE",
				"MAGNETIC",
				"VERNIER",
				"ANALOG.IN",
				"DIGITAL.IN",
				"SWITCH",
				"BUTTON",
				"MOTION",
				"POTENTIOMETER",
				"THERMISTOR",
				"LOUDNESS",
				"BBPORT",
				"TIME"
			),
		),
	],
);

/// The drawing commands.
const DRAW: Item = Sub(
	"Draw",
	&[
		Sub(
			"Shapes",
			&[
				Insert("DrawLine", "DrawLine ▮"),
				Insert("DrawRect", "DrawRect ▮"),
				Insert("FillRect", "FillRect ▮"),
				Insert("DrawCircle", "DrawCircle ▮"),
				Insert("FillCircle", "FillCircle ▮"),
				Insert("DrawText", "DrawText ▮"),
				Insert("DrawArc", "DrawArc ▮"),
				Insert("FillArc", "FillArc ▮"),
				Insert("DrawPoly", "DrawPoly ▮"),
				Insert("FillPoly", "FillPoly ▮"),
				Insert("PlotXY", "PlotXY ▮"),
			],
		),
		Sub(
			"Control",
			&[
				Insert("Clear", "Clear ▮"),
				Insert("SetColor", "SetColor ▮"),
				Insert("SetPen", "SetPen ▮"),
				Insert("SetWindow", "SetWindow ▮"),
				Insert("UseBuffer", "UseBuffer"),
				Insert("PaintBuffer", "PaintBuffer"),
			],
		),
	],
);

#[cfg(test)]
mod tests {
	use super::super::calcmenu::{CARET, key};
	use super::*;

	/// Every leaf under `items`: its keys, label and text.
	fn leaves(items: &[Item], path: &str, out: &mut Vec<(String, &'static str, &'static str)>) {
		for (i, item) in items.iter().filter(|i| !matches!(i, Separator)).enumerate() {
			let path = format!("{path}{}", key(i));
			match item {
				Sub(_, sub) => leaves(sub, &path, out),
				Insert(l, t) | Action(l, t) => out.push((path, l, t)),
				Item::Off(_) | Separator => panic!("{path} {}", item.label()),
			}
		}
	}

	#[test]
	fn tree_matches_ti() {
		let labels: Vec<_> = MENU.iter().map(Item::label).collect();
		assert_eq!(
			labels,
			[
				"Actions",
				"Check Syntax & Store",
				"Define Variables",
				"Control",
				"Transfers",
				"I/O",
				"Mode",
				"Hub",
				"Draw"
			]
		);
		let mut all = Vec::new();
		leaves(MENU, "", &mut all);
		let under = |k: char| all.iter().filter(|(p, ..)| p.starts_with(k)).count();
		assert_eq!((under('1'), under('8'), under('9')), (13, 278, 17));
		let find = |path: &str| all.iter().find(|(p, ..)| p == path).map(|(_, l, t)| (*l, *t));
		assert_eq!(find("1D"), Some(("Close", "program-close")));
		assert_eq!(find("916"), Some(("DrawText", "DrawText ▮")));
		assert_eq!(find("926"), Some(("PaintBuffer", "PaintBuffer")));
		for (path, label, text) in &all {
			assert!(!text.is_empty(), "{path} {label}");
			assert!(text.matches(CARET).count() <= 1, "{path} {text}");
			// A command's string is closed, with the caret inside it.
			assert_eq!(text.matches('"').count() % 2, 0, "{path} {text}");
		}
	}
}
