//! Typed views of the applications on a page, their edits, and the XML of new application panes.
//!
//! A view is a snapshot read from the pane's DOM ([`crate::PaneRef::app`]); an edit ([`crate::Edit`]) changes only
//! the elements it is about, so everything else in the pane, including elements no view knows, stays as it was.

mod calculator;
mod dataquest;
mod datastats;
mod functable;
mod geometry;
mod graphs;
mod lists;
mod lua;
mod notes;
mod program;
mod python;
mod question;
mod readonly;
mod slider;
mod threed;

pub use calculator::{Calculator, CalculatorEdit, EvalContext, HistoryEntry};
pub(crate) use dataquest::apply as apply_vernier;
pub(crate) use dataquest::new::new_page as new_dataquest_page;
pub(crate) use dataquest::paste::{copied_data, paste_data};
pub use dataquest::{
	Collection, ColumnSpec, DataColumn, DataWorld, EVENTS_WITH_ENTRY, FormulaFault, GRAPH, GraphHelper, HelperKind,
	KNOWN_SENSORS, KnownSensor, MAX_CELLS, MAX_COLUMN_NAME, MAX_DATA_ROWS, METER, NEW_TIMING, Recorded, Replay, Run,
	SELECTED_EVENTS, Sensor, TABLE, TIME_BASED, Trigger, Vernier, VernierAxis, VernierEdit, VernierGraph, autoscale,
	check_formula, column_style, data_world, same_sensor, timing_texts,
};
pub use datastats::{
	Axis, AxisVar, CATEGORY_COLOURS, Coloured, DataStats, DataStatsEdit, HistogramScale, ListColours, Movable,
	NormalPdf, Plot, PlotKind, PlotSpec, Plotted, Regression, ResidualTarget, ShadeTarget, Sort, StatCurve, UserText,
	dg_number, line_text, new_text_id, significant, squares_text, stats_settings,
};
pub use functable::{FunctionTable, MAX_TABLE_COLUMNS, TableColumn, function_table, graph_columns};
pub use geometry::{
	ANALYTIC, CONDITION_COLOURS, Conditions, Construct, FigObject, Geometry, GeometryEdit, Measurement, Met, POINTS,
	Side, Takes, TransferValue, Transform, measurement_settings,
};
pub use graphs::{
	Attribute, COLOURS, CURVE_RANGE, ConicMark, ConicPart, DiffEq, DiffEqSettings, Equation, Function, GRID_COLOUR,
	GraphObject, Graphs, GraphsEdit, Interest, Look, MAX_EQUATIONS, MAX_POINTS, MAX_STARTS, Measure, MeasureKind,
	PageImage, ParamGraph, PointOfInterest, Points, Relation, SEQUENCE_RANGE, Scale, ScatterPlot, Sequence, Solution,
	Start, TraceStep, Window, attributes, coordinate_text, curve_names, function_label, graph_label, graph_named,
	graph_pinned, graph_settings, graphs_mode, is_relation, label_body, palette_colour, point_text, relation_body,
	relation_label, scale_text, shown_colour, ti_number, with_digits,
};
pub use lists::{
	CELL_ERROR, COLUMNS, Cell, Column, ColumnKind, DEFAULT_HEIGHT, DEFAULT_WIDTH, LINKED_TWICE, ListsEdit, MAX_HEIGHT,
	MAX_ROWS, MAX_WIDTH, Spreadsheet, StatLink, list_items,
};
pub use lua::{LuaEdit, LuaScript, MAX_TITLE, ScriptAccess};
pub use notes::{
	BLACK, Font, FormatEntry, FormatRun, ImageRef, Inline, Looks, MathBox, NO_FILL, Notes, NotesEdit, PALETTE,
	Paragraph, SHAPES, SIZES, Template, TextFormat, TextRun, chem_box, chem_text, new_format_id, r2d_plain_text, shape,
	shape_runs,
};
pub use program::{Program, ProgramEdit};
pub use python::{PythonEdit, PythonEditor, PythonShell, valid_python_name};
pub use question::{
	Answer, AnswerRun, Choice, Field, FieldRole, ImageQuestion, MAX_TEXT, Question, QuestionEdit, QuestionKind, Spot,
	SpotKind, answer_runs, answer_text, number,
};
pub use slider::{Slider, SliderEdit, slider_leaf, slider_number, slider_of};

pub use threed::{
	Body3d, Camera, ColourBy, Edit3d, Format3d, Graph3d, Look3d, MAX_GRAPHS_3D, Part3d, Show, Space, Trace3d, View3d,
	palette, view_3d,
};

pub(crate) use calculator::apply as apply_calculator;
pub(crate) use datastats::share_sources as share_datastats_sources;
pub(crate) use datastats::{apply as apply_datastats, colour_list as colour_datastats_list, colour_variable};
pub use geometry::IN_USE;
pub(crate) use geometry::{
	apply as apply_geometry, follow_graphs, has_old_lines, is_behind, keep_attached, keep_lines, mend_lines,
	mend_results, set_value, settings as geometry_settings, store_numbers,
};
pub(crate) use graphs::{apply as apply_graphs, redefine as redefine_function, variables_of as graph_variables};
pub(crate) use graphs::{set_picture_place, set_vis_in_place};
pub(crate) use lists::{apply as apply_lists, mend_links};
pub(crate) use lua::{apply as apply_lua, letters};
pub(crate) use notes::{apply_all as apply_notes, keep_formats, loses_format};
pub(crate) use program::apply as apply_program;
pub(crate) use python::{file_name as python_file_name, normalise_source, program_names, rename_program, set_dirf};
pub(crate) use question::apply as apply_question;
pub(crate) use slider::{apply as apply_slider, read_all as read_sliders};
pub(crate) use threed::apply as apply_3d;

use crate::document::Document;
use crate::xml::{Element, Ns};
use crate::{Error, structure};
use nspire_math::BlockKind;

/// A number as TI's files have it, on any page: U+2212 or `-` for minus, U+F000 (TI's EE), `e` or `E` before an
/// exponent (`−1.9984014443253` U+F000 `−13`).
pub fn parse_number(text: &str) -> Option<f64> {
	let text = text.trim().replace('\u{2212}', "-").replace('\u{F000}', "e");
	text.parse().ok()
}

/// Which application a pane holds, from its `wdgt type` (spec section 6.4).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppKind {
	/// `TI.Notepad`.
	Notes,
	/// `TI.Scratchpad`.
	Calculator,
	/// `TI.PythonEditor`.
	PythonEditor,
	/// `TI.PythonShell`.
	PythonShell,
	/// `TI.ProgramEditor`.
	ProgramEditor,
	/// `TI.ScriptApp` (Lua: widgets, tools).
	Lua,
	/// `tabulator`.
	Lists,
	/// `TI.GeoGrapher`.
	Graphs,
	/// `TI.DataGrapher`.
	DataStats,
	/// `TI.QuestionApp`.
	Question,
	/// `TI.vstAppC1W` (Vernier DataQuest).
	Vernier,
	/// Any other type, as written.
	Unknown(String),
}

/// (kind, `type`, namespace, usual prefix).
const KINDS: [(AppKind, &str, &str, &str); 11] = [
	(AppKind::Notes, "TI.Notepad", "urn:TI.Notepad", "np"),
	(AppKind::Calculator, "TI.Scratchpad", "urn:TI.Scratchpad", "sp"),
	(AppKind::PythonEditor, "TI.PythonEditor", "urn:TI.PythonEditor", "py"),
	(AppKind::PythonShell, "TI.PythonShell", "urn:TI.PythonShell", "pysh"),
	(AppKind::ProgramEditor, "TI.ProgramEditor", "urn:TI.ProgramEditor", "pe"),
	(AppKind::Lua, "TI.ScriptApp", "urn:TI.ScriptApp", "sc"),
	(AppKind::Lists, "tabulator", "urn:tabulator", "tb"),
	(AppKind::Graphs, "TI.GeoGrapher", "urn:TI.GeoGrapher", "gg"),
	(AppKind::DataStats, "TI.DataGrapher", "urn:TI.DataGrapher", "dg"),
	(AppKind::Question, "TI.QuestionApp", "urn:TI.QuestionApp", "qn"),
	(AppKind::Vernier, "TI.vstAppC1W", "urn:TI.vstAppC1W", "vst"),
];

impl AppKind {
	pub(crate) fn of(widget: &Element) -> AppKind {
		let ty = widget.attr("type").unwrap_or_default();
		KINDS
			.iter()
			.find(|k| k.1 == ty)
			.map_or_else(|| AppKind::Unknown(ty.into_owned()), |k| k.0.clone())
	}

	fn entry(&self) -> Option<&'static (AppKind, &'static str, &'static str, &'static str)> {
		KINDS.iter().find(|k| &k.0 == self)
	}

	/// The `wdgt type` value.
	pub fn widget_type(&self) -> &str {
		match self {
			AppKind::Unknown(t) => t,
			k => k.entry().map_or("", |e| e.1),
		}
	}

	/// The application's XML namespace.
	pub fn namespace(&self) -> Option<&'static str> {
		self.entry().map(|e| e.2)
	}

	pub(crate) fn ns(&self, widget: &Element) -> Result<Ns, Error> {
		let uri = self.namespace().ok_or_else(|| structure("unknown application"))?;
		Ns::of(widget, uri).ok_or_else(|| structure(format!("{} pane without its namespace {uri}", self.widget_type())))
	}

	pub(crate) fn fixed_ns(&self) -> Ns {
		let e = self.entry().expect("known application");
		Ns::fixed(e.3, e.2)
	}
}

/// The typed view of one pane.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum App {
	/// Notes.
	Notes(Notes),
	/// Calculator.
	Calculator(Calculator),
	/// Python editor.
	PythonEditor(PythonEditor),
	/// Python shell.
	PythonShell(PythonShell),
	/// TI-Basic Program Editor.
	Program(Program),
	/// Lua script.
	Lua(LuaScript),
	/// Lists & Spreadsheet.
	Lists(Spreadsheet),
	/// Graphs & Geometry.
	Graphs(Graphs),
	/// Data & Statistics.
	DataStats(DataStats),
	/// Question.
	Question(Question),
	/// Vernier DataQuest: its views; the runs are the problem's ([`data_world`]).
	Vernier(Vernier),
	/// An application this crate does not know; its XML is kept as is.
	Unknown(String),
}

/// An application to put on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewApp {
	/// An empty Notes page.
	Notes,
	/// An empty Calculator.
	Calculator,
	/// An empty Lists & Spreadsheet.
	Lists,
	/// An empty Graphs page.
	Graphs,
	/// An empty Data & Statistics page.
	DataStats,
	/// An empty Geometry page (a Graphs page in its Plane Geometry view).
	Geometry,
	/// A Vernier DataQuest page of the problem's runs; the first one of a problem gets an empty run.
	DataQuest,
	/// A Python editor for a new program file.
	PythonEditor {
		/// Program file name, with or without `.py` (an ASCII identifier, at most 237 characters).
		name: String,
		/// Source text.
		source: String,
	},
	/// A Python editor for a program file that the document holds.
	PythonFile {
		/// Program file name, with or without `.py`.
		name: String,
	},
	/// A Python shell.
	PythonShell,
	/// A Program Editor for a new, not yet stored program or function.
	Program {
		/// Program name.
		name: String,
		/// `Prgm` or `Func`.
		kind: BlockKind,
	},
	/// A Lua script page (Luna's minimal form, spec section 7.5).
	Lua {
		/// Script source.
		source: String,
	},
}

impl NewApp {
	/// The kind of pane it creates.
	pub fn kind(&self) -> AppKind {
		match self {
			NewApp::Notes => AppKind::Notes,
			NewApp::Calculator => AppKind::Calculator,
			NewApp::Lists => AppKind::Lists,
			NewApp::Graphs | NewApp::Geometry => AppKind::Graphs,
			NewApp::DataStats => AppKind::DataStats,
			NewApp::DataQuest => AppKind::Vernier,
			NewApp::PythonEditor { .. } | NewApp::PythonFile { .. } => AppKind::PythonEditor,
			NewApp::PythonShell => AppKind::PythonShell,
			NewApp::Program { .. } => AppKind::ProgramEditor,
			NewApp::Lua { .. } => AppKind::Lua,
		}
	}
}

/// The `wdgt` element of a new application, in the form TI writes.
pub(crate) fn new_widget(app: &NewApp, guid: &str) -> Result<Element, Error> {
	let kind = app.kind();
	match app {
		NewApp::Graphs => return graphs::new_widget(guid),
		NewApp::Geometry => return geometry::new_widget(guid),
		_ => {}
	}
	if *app == NewApp::DataStats {
		return datastats::new_widget();
	}
	let ns = kind.fixed_ns();
	let ver = if kind == AppKind::Notes { "2.0" } else { "1.0" };
	let w = Element::new("wdgt")
		.attr_with(&format!("xmlns:{}", ns.prefix()), ns.uri())
		.attr_with("type", kind.widget_type())
		.attr_with("ver", ver);
	let t = |local: &str, text: &str| ns.text_element(local, text);
	Ok(match app {
		NewApp::Notes => w
			.child_with(t("mFlags", "1024"))
			.child_with(t("value", "3"))
			.child_with(t("fmtxt", notes::EMPTY)),
		NewApp::Calculator => w
			.child_with(t("mFlags", "1024"))
			.child_with(t("value", "0"))
			.child_with(t("auth", calculator::EMPTY_ENTRY_LINE)),
		NewApp::Lists => lists::new_widget(w, &ns, guid),
		NewApp::Graphs | NewApp::Geometry | NewApp::DataStats => unreachable!("written from TI's templates above"),
		NewApp::DataQuest => unreachable!("made with the problem's data by `Edit::InsertApp`"),
		NewApp::PythonEditor { name, .. } | NewApp::PythonFile { name } => {
			let file = python::file_name(name)?;
			w.child_with(
				Element::new(&ns.name("data"))
					.child_with(t("name", &file))
					.child_with(t("dirf", "0")),
			)
			.child_with(t("mFlags", "1024"))
			.child_with(t("value", "10"))
		}
		NewApp::PythonShell => w
			.child_with(Element::new(&ns.name("data")).child_with(t("name", "Python Shell")))
			.child_with(t("mFlags", "0"))
			.child_with(t("value", "11")),
		NewApp::Program { name, kind } => program::new_widget(w, &ns, name, *kind)?,
		NewApp::Lua { source } => lua::new_widget(w, &ns, guid, source)?,
	})
}

/// Reads a pane's typed view.
pub(crate) fn read(doc: &Document, w: &Element) -> Result<App, Error> {
	let kind = AppKind::of(w);
	if let AppKind::Unknown(t) = kind {
		return Ok(App::Unknown(t));
	}
	let ns = kind.ns(w)?;
	Ok(match kind {
		AppKind::Notes => App::Notes(notes::read(w, &ns)?),
		AppKind::Calculator => App::Calculator(calculator::read(w, &ns)),
		AppKind::PythonEditor => App::PythonEditor(python::read_editor(doc, w, &ns)),
		AppKind::PythonShell => App::PythonShell(python::read_shell(w, &ns)),
		AppKind::ProgramEditor => App::Program(program::read(w, &ns)?),
		AppKind::Lua => App::Lua(lua::read(w, &ns)),
		AppKind::Lists => App::Lists(lists::read(w, &ns)),
		AppKind::Graphs => App::Graphs(graphs::read(w, &ns)),
		AppKind::DataStats => App::DataStats(datastats::read(w, &ns)),
		AppKind::Question => App::Question(question::read(w, &ns)),
		AppKind::Vernier => App::Vernier(dataquest::vernier(w, &ns)),
		AppKind::Unknown(t) => App::Unknown(t),
	})
}

/// Sets the text of child `local` of `e`, creating it after the last of `after` that exists (else first).
pub(crate) fn set_child_text(e: &mut Element, ns: &Ns, local: &str, text: &str, after: &[&str]) {
	if let Some((i, _)) = ns.find(e, local) {
		if let Some(c) = e.children[i].as_element_mut()
			&& c.text() != text
		{
			c.set_text(text);
		}
		return;
	}
	let pos = after
		.iter()
		.rev()
		.find_map(|a| ns.find(e, a).map(|(i, _)| i + 1))
		.unwrap_or(0);
	e.self_closing = false;
	e.children
		.insert(pos, crate::xml::Node::Element(ns.text_element(local, text)));
}

/// Checks that text can be stored in XML.
pub(crate) fn check_text(text: &str) -> Result<(), Error> {
	match text.chars().find(|&c| !crate::xml::is_xml_char(c)) {
		Some(c) => Err(crate::invalid(format!(
			"character U+{:04X} cannot be stored in a document",
			u32::from(c)
		))),
		None => Ok(()),
	}
}
