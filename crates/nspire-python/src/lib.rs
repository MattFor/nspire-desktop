//! Python for Nspire Desktop: runs TI-Nspire CX II Python programs and the Python Shell in a sandboxed
//! MicroPython, with TI's `ti_*` modules talking to the app.
//!
//! The interpreter is `nspire-micropython`, our build of MicroPython at TI's language level with no host access
//! (no files, no `os`, no sockets, no native code), started as a confined child process. See the crate README for
//! the build, the language-level decisions and the sandbox guarantees.
//!
//! ```no_run
//! use nspire_python::{Canvas, Config, Event, Session, Value};
//!
//! let (session, events) = Session::start(Config::default())?;
//! session.run("hello", "from ti_draw import *\nfill_rect(10, 10, 50, 20)\nprint(input('n? '))")?;
//! let mut canvas = Canvas::new();
//! for event in events {
//!     match event {
//!         Event::Output(text) => print!("{text}"),
//!         Event::Request(_) => session.reply(Ok(Value::from("7")))?,
//!         Event::Draw(ops) => canvas.apply(&ops),
//!         Event::Finished { .. } | Event::Error(_) | Event::Exited(_) => break,
//!         _ => {}
//!     }
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#[cfg(not(target_os = "linux"))]
compile_error!("nspire-python confines the interpreter with Linux facilities (Landlock, prlimit)");

mod canvas;
mod protocol;
mod sandbox;
mod session;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub use canvas::{Canvas, DrawOp, PenSize, PenStyle, Rgb, SCREEN_HEIGHT, SCREEN_WIDTH, Shape};
pub use sandbox::{LandlockStatus, SandboxReport};
pub use session::{
	Event, ExitReason, HostError, HostErrorKind, ProgramError, Request, Session, SessionError, StartError,
};

/// File name of the interpreter binary.
pub const INTERPRETER_NAME: &str = "nspire-micropython";

/// A Python value crossing the boundary (variables, replies, request arguments).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
	/// `None`.
	None,
	/// `True` / `False`.
	Bool(bool),
	/// An int that fits in 64 bits.
	Int(i64),
	/// A larger int, as decimal digits with an optional leading `-`.
	BigInt(String),
	/// A float.
	Float(f64),
	/// A str.
	Str(String),
	/// A list (tuples arrive as lists too).
	List(Vec<Value>),
}

impl Value {
	/// The text of a [`Value::Str`].
	pub fn as_str(&self) -> Option<&str> {
		match self {
			Value::Str(s) => Some(s),
			_ => None,
		}
	}
}

impl From<&str> for Value {
	fn from(s: &str) -> Self {
		Value::Str(s.to_string())
	}
}

impl From<String> for Value {
	fn from(s: String) -> Self {
		Value::Str(s)
	}
}

impl From<i64> for Value {
	fn from(i: i64) -> Self {
		Value::Int(i)
	}
}

impl From<i32> for Value {
	fn from(i: i32) -> Self {
		Value::Int(i.into())
	}
}

impl From<f64> for Value {
	fn from(f: f64) -> Self {
		Value::Float(f)
	}
}

impl From<Vec<Value>> for Value {
	fn from(v: Vec<Value>) -> Self {
		Value::List(v)
	}
}

/// An image of the document (inserted in Notes or Graphs) that `ti_image.load_image` can open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
	/// The name given in the document; `load_image(n)` uses insertion order instead (1-based).
	pub name: String,
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// RGB rows, `width * height * 3` bytes.
	pub rgb: Vec<u8>,
}

/// Resource limits of one interpreter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
	/// MicroPython's garbage-collected heap; running out raises `MemoryError` as on the handheld.
	pub heap_bytes: usize,
	/// How long Break waits for `KeyboardInterrupt` to end a command before killing the interpreter.
	pub break_grace: Duration,
}

impl Default for Limits {
	fn default() -> Self {
		Limits {
			heap_bytes: 4 << 20,
			break_grace: Duration::from_secs(1),
		}
	}
}

/// How to start a [`Session`].
#[derive(Clone, Debug, Default)]
pub struct Config {
	/// The interpreter binary; `None` uses [`locate_interpreter`].
	pub interpreter: Option<PathBuf>,
	/// Heap and Break limits.
	pub limits: Limits,
	/// Modules a program may import, by name: the document's other programs and the PyLib modules (source).
	pub modules: BTreeMap<String, String>,
	/// The document's images, in insertion order.
	pub images: Vec<Image>,
}

/// Finds `nspire-micropython`: `$NSPIRE_PYTHON_INTERPRETER`, then next to the running executable, then
/// `../libexec/nspire-desktop/` relative to it (the Flatpak and distribution layout).
pub fn locate_interpreter() -> Option<PathBuf> {
	if let Some(path) = std::env::var_os("NSPIRE_PYTHON_INTERPRETER") {
		return Some(PathBuf::from(path)).filter(|p| p.is_file());
	}
	let exe = std::env::current_exe().ok()?;
	let dir = exe.parent()?;
	[
		dir.join(INTERPRETER_NAME),
		dir.join("../libexec/nspire-desktop").join(INTERPRETER_NAME),
	]
	.into_iter()
	.find(|p| p.is_file())
}
