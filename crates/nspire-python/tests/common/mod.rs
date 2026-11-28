//! Scripted host for the integration tests: answers requests from a variable table and canned input.

#![allow(dead_code)]

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use nspire_python::{
	Canvas, Config, DrawOp, Event, ExitReason, HostError, HostErrorKind, ProgramError, Request, Session, Value,
};

pub fn interpreter() -> PathBuf {
	let path = PathBuf::from(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/micropython/out/nspire-micropython"
	));
	assert!(
		path.is_file(),
		"build the interpreter first: crates/nspire-python/micropython/build.sh"
	);
	path
}

pub fn config() -> Config {
	Config {
		interpreter: Some(interpreter()),
		..Config::default()
	}
}

pub type Hook = Box<dyn FnMut(&Session, &Event) -> bool>;

/// What one command produced.
#[derive(Debug, Default)]
pub struct Outcome {
	pub output: String,
	pub error: Option<ProgramError>,
	pub globals: Vec<String>,
	pub draws: Vec<DrawOp>,
	pub requests: Vec<Request>,
	pub events: Vec<Event>,
	pub exited: Option<ExitReason>,
}

impl Outcome {
	pub fn ok(&self) -> &str {
		assert!(
			self.error.is_none(),
			"unexpected error: {:#?}\noutput: {}",
			self.error,
			self.output
		);
		&self.output
	}

	pub fn err(&self) -> &ProgramError {
		self.error
			.as_ref()
			.unwrap_or_else(|| panic!("expected an error, got output {:?}", self.output))
	}
}

pub struct Host {
	pub session: Session,
	pub events: Receiver<Event>,
	pub canvas: Canvas,
	pub vars: HashMap<String, Value>,
	pub inputs: VecDeque<String>,
	pub functions: HashMap<String, fn(f64) -> f64>,
	/// Called on each event before the default handling; return true to skip it.
	pub on_event: Option<Hook>,
}

impl Host {
	pub fn start() -> Host {
		Host::with(config())
	}

	pub fn with(config: Config) -> Host {
		let (session, events) = Session::start(config).expect("interpreter starts");
		Host {
			session,
			events,
			canvas: Canvas::new(),
			vars: HashMap::new(),
			inputs: VecDeque::new(),
			functions: HashMap::new(),
			on_event: None,
		}
	}

	pub fn run(&mut self, source: &str) -> Outcome {
		self.session.run("prog", source).expect("run accepted");
		self.collect()
	}

	pub fn exec(&mut self, code: &str) -> Outcome {
		self.session.exec(code).expect("exec accepted");
		self.collect()
	}

	/// Processes events until the command ends (or the interpreter exits).
	pub fn collect(&mut self) -> Outcome {
		let mut out = Outcome::default();
		loop {
			let event = self
				.events
				.recv_timeout(Duration::from_secs(20))
				.expect("event within 20 s");
			out.events.push(event.clone());
			if self.on_event.as_mut().is_some_and(|hook| hook(&self.session, &event)) {
				continue;
			}
			match event {
				Event::Output(t) => out.output.push_str(&t),
				Event::Draw(ops) => {
					self.canvas.apply(&ops);
					out.draws.extend(ops);
				}
				Event::Request(r) => {
					let reply = self.answer(&r);
					out.requests.push(r);
					self.session.reply(reply).expect("reply accepted");
				}
				Event::ClearHistory => {}
				Event::Finished { globals } => {
					out.globals = globals;
					return out;
				}
				Event::Error(e) => {
					out.error = Some(e);
					// After a kill the Exited event follows; pick it up too.
					if let Ok(Event::Exited(r)) = self.events.recv_timeout(Duration::from_millis(50)) {
						out.exited = Some(r);
					}
					return out;
				}
				Event::Exited(r) => {
					out.exited = Some(r);
					return out;
				}
			}
		}
	}

	fn answer(&mut self, r: &Request) -> Result<Value, HostError> {
		let missing = |name: &str| HostError {
			kind: HostErrorKind::Name,
			message: format!("{name} is undefined"),
		};
		match r {
			Request::Input { .. } => Ok(self.inputs.pop_front().expect("scripted input").into()),
			Request::Recall { name } | Request::RecallList { name } => {
				self.vars.get(name).cloned().ok_or_else(|| missing(name))
			}
			Request::Store { name, value } => {
				self.vars.insert(name.clone(), value.clone());
				Ok(Value::None)
			}
			Request::StoreList { name, values } => {
				self.vars.insert(name.clone(), Value::List(values.clone()));
				Ok(Value::None)
			}
			Request::EvalFunction { name, arg } => {
				let f = self.functions.get(name).ok_or_else(|| missing(name))?;
				let x = match arg {
					Value::Int(i) => *i as f64,
					Value::Float(f) => *f,
					_ => {
						return Err(HostError {
							kind: HostErrorKind::Type,
							message: "not a number".into(),
						});
					}
				};
				Ok(Value::Float(f(x)))
			}
		}
	}
}

/// Runs one program in a fresh session.
pub fn run(source: &str) -> Outcome {
	Host::start().run(source)
}

/// Shorthand: the program's output, asserting it succeeded.
pub fn output(source: &str) -> String {
	run(source).ok().to_string()
}
