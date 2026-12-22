//! The document model of Nspire Desktop: TI-Nspire `.tns` documents as problems, pages and typed applications,
//! edited with undo/redo and saved so that TI's handhelds and software open them.
//!
//! Loading keeps every entry of the container. Each `ProblemN.xml` (and `Document.xml`) becomes a lossless XML
//! DOM ([`xml`]); typed views read the applications out of it and edits write into it in place, so elements this
//! crate does not understand survive every edit. Saving writes an entry whose XML did not change from its
//! original stored bytes (TI's own TIXC stream, DEFLATE and keys), and an edited one through `nspire-tns` with the
//! entry's own TI cipher header, so an unedited document comes back byte for byte.
//!
//! ```
//! use nspire_doc::{AppKind, Document, Edit, NewApp, PaneId, apps::CalculatorEdit, apps::HistoryEntry};
//!
//! let mut doc = Document::new(NewApp::Calculator);
//! let pane = PaneId { problem: 0, page: 0, pane: 0 };
//! doc.apply(Edit::Calculator { pane, edit: CalculatorEdit::Push(HistoryEntry::new("1+1", "2")) })?;
//! let saved = doc.save()?;
//! let back = Document::open(&saved)?;
//! let pane = back.problem(0)?.page(0)?.pane(0)?;
//! assert_eq!(pane.kind(), AppKind::Calculator);
//! let nspire_doc::App::Calculator(calc) = pane.app()? else { unreachable!() };
//! assert_eq!(calc.entries[0].display, "2");
//! # Ok::<(), nspire_doc::Error>(())
//! ```
//!
//! What lives where:
//!
//! - [`Document`]: open, save, new documents, the problem/page/pane tree ([`ProblemRef`], [`PageRef`],
//!   [`PaneRef`]), document settings, attachments, [`Document::apply`] with undo/redo and [`Change`]
//!   notifications.
//! - [`Edit`]: every change the editor can make, one variant group per application.
//! - [`apps`]: the typed application views and their edits.
//! - [`sym`]: problem variables and the library index.
//! - [`deps`]: the variable → dependents graph that drives recalculation.
//! - [`image`]: TI's BMP images (RGB565) to and from RGBA.

pub mod apps;
pub mod deps;
mod document;
mod edit;
pub mod image;
mod journal;
pub mod sym;
pub mod xml;

pub use apps::{App, AppKind, NewApp};
pub use document::{
	AppClip, Change, Document, File, Layout, PageClip, PageId, PageRef, PageSize, PaneId, PaneRef, ProblemClip,
	ProblemMark, ProblemRef, Properties, Rights,
};
pub use edit::Edit;

/// Everything that can go wrong opening, editing or saving a document.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
	/// The container, its encryption or TIXC layer (from `nspire-tns`), including refused protected documents.
	Tns(nspire_tns::Error),
	/// An XML entry is not well-formed.
	Xml {
		/// Entry name, or the element holding nested XML (`np:fmtxt`).
		entry: String,
		/// The parser's complaint.
		error: xml::XmlError,
	},
	/// The XML is well-formed but not shaped as the format needs (a page that is not a `card`, a missing
	/// `Document.xml`, an application without its namespace).
	Structure(String),
	/// The edit cannot be applied: an index out of range, a limit of TI's software, a value that cannot be stored.
	InvalidEdit(String),
	/// An image is not a BMP this crate reads, or cannot be encoded.
	Image(String),
	/// The contents pass a limit of [`Document::open`]: the saved document could not be opened again.
	TooLarge,
	/// A pasted or moved page or application uses this variable, which has another value in the problem.
	NameTaken(String),
}

impl std::fmt::Display for Error {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Error::Tns(e) => write!(f, "{e}"),
			Error::Xml { entry, error } => write!(f, "{entry}: malformed XML: {error}"),
			Error::Structure(m) => write!(f, "unexpected document structure: {m}"),
			Error::InvalidEdit(m) => write!(f, "invalid edit: {m}"),
			Error::Image(m) => write!(f, "image: {m}"),
			Error::TooLarge => write!(
				f,
				"The document is too large: it could not be opened again after a save.\nMove some of its pages to another document, then save it."
			),
			Error::NameTaken(n) => write!(
				f,
				"The problem already has another {n}, so this cannot be added to it.\nAdd it to a new problem, change the name in the original, or delete {n} from the problem first."
			),
		}
	}
}

impl std::error::Error for Error {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Error::Tns(e) => Some(e),
			Error::Xml { error, .. } => Some(error),
			_ => None,
		}
	}
}

impl From<nspire_tns::Error> for Error {
	fn from(e: nspire_tns::Error) -> Self {
		Error::Tns(e)
	}
}

pub(crate) fn invalid(msg: impl Into<String>) -> Error {
	Error::InvalidEdit(msg.into())
}

pub(crate) fn structure(msg: impl Into<String>) -> Error {
	Error::Structure(msg.into())
}
