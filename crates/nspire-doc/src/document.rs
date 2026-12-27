//! The document: loading, saving, the problem/page/pane tree and the journal that every edit goes through.

use std::sync::{Arc, OnceLock};

use crate::apps::{self, App, AppKind};
use crate::deps::DependencyGraph;
use crate::journal::{self, DomOp, Journal, Op, Step, Target};
use crate::sym::{self, Variable};
use crate::xml::{self, Element, Node, XmlDoc};
use crate::{Edit, Error, invalid, structure};
use nspire_math::format::DisplaySettings;
use nspire_tns::{METHOD_TI, Package, RawEntry};
use std::borrow::Cow;

/// The declaration every TI XML entry starts with (spec section 4.1).
pub(crate) const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>";
/// Default namespace of `ProblemN.xml` (spec section 6.1).
pub(crate) const PROBLEM_NS: &str = "urn:TI.Problem";
/// The largest attachment: `nspire-tns` reads no entry larger than 32 MiB.
pub(crate) const MAX_FILE: usize = 32 << 20;

/// Most problems in a document, pages in a problem and applications on a page (TI's limits, SS p. 45, 49).
pub const MAX_PROBLEMS: usize = 30;
/// Most pages in a problem.
pub const MAX_PAGES: usize = 50;
/// Most applications on a page.
pub const MAX_PANES: usize = 4;

/// `Document.xml` of a new document: TI 6.3's default settings, without `properties` (we are not TI's software,
/// and Luna's documents, which have none, open everywhere).
const NEW_DOCUMENT: &str = "<doc ver=\"1.0\"><settings><assessmentMode>0</assessmentMode><lastview>1</lastview>\
	<readOnlyMode>0</readOnlyMode><lang>en</lang><dfmt>0</dfmt><tfmt>0</tfmt><curr>0</curr><expf>1</expf><ddig>7</ddig>\
	<angf>1</angf><exapp>1</exapp><cplxf>1</cplxf><unit>1</unit><casAndExactMode>1</casAndExactMode><vectf>1</vectf>\
	<base>1</base><gg_ddig>5</gg_ddig><gg_graphang>0</gg_graphang><gg_geomang>2</gg_geomang><gg_axisendv>1</gg_axisendv>\
	<gg_tooltipfunman>0</gg_tooltipfunman><gg_autopoi>1</gg_autopoi><gg_calcmenu>0</gg_calcmenu>\
	<gg_integerangles>0</gg_integerangles><gg_grid>0</gg_grid><gg_autolabeling>0</gg_autolabeling>\
	<ds_dispdig>0</ds_dispdig><ds_diagnostics>0</ds_diagnostics><gg_hideplotlabels>0</gg_hideplotlabels>\
	<boldnessFactor>150</boldnessFactor><examCode>0</examCode></settings><cardIntendedData>\
	<cardIntendedWidth>320</cardIntendedWidth><cardIntendedHeight>217</cardIntendedHeight>\
	<cardIntendedDensity>125.000000</cardIntendedDensity></cardIntendedData><rights></rights><nps>1</nps>\
	<imgsize>0</imgsize></doc>";

/// One problem's DOM and the entry it was loaded from.
#[derive(Debug, Clone)]
pub(crate) struct ProblemData {
	pub dom: XmlDoc,
	pub origin: Option<usize>,
	pub mark: ProblemMark,
}

/// Which problem it is, wherever the edits of the pages, Undo and Redo put it. Not in the file.
#[derive(Debug, Clone, Default)]
pub struct ProblemMark(Arc<()>);

impl PartialEq for ProblemMark {
	fn eq(&self, other: &ProblemMark) -> bool {
		Arc::ptr_eq(&self.0, &other.0)
	}
}

/// An entry that is not XML: a Python source (`.py`), working copy (`.pyt`), compiled module (`.mpy`), an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
	/// Entry name, e.g. `hello.py` or `5CDB619ABAA8E4C57EA59AC3E248F642.BMP`.
	pub name: String,
	/// Contents.
	pub data: Vec<u8>,
	origin: Option<usize>,
	/// Whether `data` is still what the entry held.
	unchanged: bool,
	packed: Packed,
}

/// The entry that the first save made of a file's `data`: compressing a photo takes 50 ms. Not part of its value.
#[derive(Debug, Clone, Default)]
struct Packed(Arc<OnceLock<RawEntry>>);

impl PartialEq for Packed {
	fn eq(&self, _: &Packed) -> bool {
		true
	}
}

impl Eq for Packed {}

impl File {
	pub(crate) fn new(name: &str, data: Vec<u8>) -> File {
		File {
			name: name.to_owned(),
			data,
			origin: None,
			unchanged: false,
			packed: Packed::default(),
		}
	}

	/// The same file under another name, still written from its original bytes when unchanged.
	pub(crate) fn renamed(&self, name: &str) -> File {
		File {
			name: name.to_owned(),
			..self.clone()
		}
	}

	/// New contents, keeping the entry it came from (for its ZIP attributes).
	pub(crate) fn with_data(&self, data: Vec<u8>) -> File {
		File {
			name: self.name.clone(),
			data,
			origin: self.origin,
			unchanged: false,
			packed: Packed::default(),
		}
	}
}

/// A loaded entry: as stored, and its XML (empty for an attachment, whose contents its [`File`] holds).
#[derive(Debug, Clone)]
struct Source {
	raw: RawEntry,
	content: Vec<u8>,
}

/// What changed, reported by [`Document::apply`], [`Document::undo`] and [`Document::redo`] so the UI can refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
	/// `Document.xml`: settings, properties, problem count.
	Settings,
	/// Problems were added, removed or reordered.
	Problems,
	/// A problem's own data (its name) or something in it that is neither a page nor a variable.
	Problem(usize),
	/// Pages of a problem were added, removed or reordered.
	Pages(usize),
	/// A page's layout or its list of applications.
	Page(PageId),
	/// The contents of one application.
	Pane(PaneId),
	/// Variables of a problem; `names` are the ones known to be affected (empty when unknown).
	Variables {
		/// Problem index.
		problem: usize,
		/// Variable names as written.
		names: Vec<String>,
	},
	/// An attachment was added, replaced or removed.
	File(String),
	/// The document format version.
	Version,
}

/// A page, by problem and page index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageId {
	/// Problem index (0-based; TI shows 1.x).
	pub problem: usize,
	/// Page index within the problem (0-based).
	pub page: usize,
}

/// An application pane, by problem, page and pane index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId {
	/// Problem index.
	pub problem: usize,
	/// Page index within the problem.
	pub page: usize,
	/// Pane index within the page, in file order.
	pub pane: usize,
}

impl PaneId {
	/// The page holding this pane.
	pub fn page_id(self) -> PageId {
		PageId {
			problem: self.problem,
			page: self.page,
		}
	}
}

/// A page layout: the `card` attributes `clay` (layout number) and `h1 h2 w1 w2` (pane proportions in 1/10000).
///
/// `clay` is the number of the picture in TI's Select Layout menu minus one (spec section 6.3): 0 one pane, 1
/// left/right, 2 top/bottom, 3 to 6 three panes, 7 four panes. The constants hold TI's values for a new layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
	/// `clay`.
	pub code: u32,
	/// `h1`.
	pub h1: u32,
	/// `h2`.
	pub h2: u32,
	/// `w1`.
	pub w1: u32,
	/// `w2`.
	pub w2: u32,
}

impl Layout {
	/// One full-page pane.
	pub const SINGLE: Layout = Layout {
		code: 0,
		h1: 10000,
		h2: 10000,
		w1: 10000,
		w2: 10000,
	};
	/// Two panes side by side, split in the middle.
	pub const LEFT_RIGHT: Layout = Layout {
		code: 1,
		h1: 10000,
		h2: 10000,
		w1: 5000,
		w2: 5000,
	};
	/// Two panes one above the other, split in the middle.
	pub const TOP_BOTTOM: Layout = Layout {
		code: 2,
		h1: 5000,
		h2: 5000,
		w1: 10000,
		w2: 10000,
	};
	/// A wide pane on top, two below.
	pub const WIDE_TOP: Layout = Layout {
		code: 3,
		h1: 5000,
		h2: 5000,
		w1: 10000,
		w2: 5000,
	};
	/// Two panes on top, a wide one below.
	pub const WIDE_BOTTOM: Layout = Layout {
		code: 4,
		h1: 5000,
		h2: 5000,
		w1: 5000,
		w2: 10000,
	};
	/// Two panes on the left, a tall one on the right.
	pub const TALL_RIGHT: Layout = Layout {
		code: 5,
		h1: 5000,
		h2: 10000,
		w1: 5000,
		w2: 5000,
	};
	/// A tall pane on the left, two on the right.
	pub const TALL_LEFT: Layout = Layout {
		code: 6,
		h1: 10000,
		h2: 5000,
		w1: 5000,
		w2: 5000,
	};
	/// Four panes.
	pub const FOUR: Layout = Layout {
		code: 7,
		h1: 5000,
		h2: 5000,
		w1: 5000,
		w2: 5000,
	};

	/// The layout that Group gives a page of `apps` applications; `None` above four.
	pub(crate) fn of_group(apps: usize) -> Option<Layout> {
		[Layout::SINGLE, Layout::LEFT_RIGHT, Layout::TALL_LEFT, Layout::FOUR]
			.get(apps.saturating_sub(1))
			.copied()
	}

	/// How many applications the layout shows; `None` for a number that TI does not write.
	pub fn slots(self) -> Option<usize> {
		match self.code {
			0 => Some(1),
			1 | 2 => Some(2),
			3..=6 => Some(3),
			7 => Some(4),
			_ => None,
		}
	}

	pub(crate) fn of(card: &Element) -> Layout {
		let n = |k: &str, d: u32| card.attr(k).and_then(|v| v.trim().parse().ok()).unwrap_or(d);
		Layout {
			code: n("clay", 0),
			h1: n("h1", 10000),
			h2: n("h2", 10000),
			w1: n("w1", 10000),
			w2: n("w2", 10000),
		}
	}

	pub(crate) fn write(self, card: &mut Element) {
		for (k, v) in [
			("clay", self.code),
			("h1", self.h1),
			("h2", self.h2),
			("w1", self.w1),
			("w2", self.w2),
		] {
			card.set_attr(k, &v.to_string());
		}
	}
}

/// The page size a document is laid out for (`cardIntendedData`, spec section 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
	/// 320 × 217, the handheld's page area.
	Handheld,
	/// 640 × 434.
	Computer,
}

impl PageSize {
	/// The `cardIntendedData` children as TI writes them for this size.
	pub(crate) fn values(self) -> [(&'static str, &'static str); 3] {
		match self {
			PageSize::Handheld => [
				("cardIntendedWidth", "320"),
				("cardIntendedHeight", "217"),
				("cardIntendedDensity", "125.000000"),
			],
			PageSize::Computer => [
				("cardIntendedWidth", "640"),
				("cardIntendedHeight", "434"),
				("cardIntendedDensity", "131.958755"),
			],
		}
	}
}

/// A page copied out of a document ([`Document::copy_page`]): its `card`, the variables it uses, the runs of a
/// DataQuest page and the attachments it names. It pastes into the same or another document with
/// [`crate::Edit::PastePage`].
#[derive(Debug, Clone, PartialEq)]
pub struct PageClip {
	pub(crate) card: Element,
	pub(crate) variables: Vec<Element>,
	pub(crate) data: Option<Element>,
	pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// A problem copied out of a document ([`Document::copy_problem`]): its pages, its variables and the attachments
/// they name. It pastes into the same or another document with [`crate::Edit::PasteProblem`].
#[derive(Debug, Clone, PartialEq)]
pub struct ProblemClip {
	pub(crate) problem: XmlDoc,
	pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// An application copied out of a page ([`Document::copy_app`], TI's Select Application and Copy): its `wdgt`, the
/// variables it uses, the runs of a DataQuest page and the attachments it names. It pastes into the same or another
/// document with [`crate::Edit::PasteApp`].
#[derive(Debug, Clone, PartialEq)]
pub struct AppClip {
	pub(crate) widget: Element,
	pub(crate) variables: Vec<Element>,
	pub(crate) data: Option<Element>,
	pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// `Document.xml/properties`: which software saved the document (absent in old, Luna and our new documents).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Properties {
	/// `product` (15 = CAS, 16 = numeric, 28 = CX II era **\[inferred\]**).
	pub product: Option<String>,
	/// `platform` (1 = handheld, 2 = desktop **\[inferred\]**).
	pub platform: Option<String>,
	/// `swver`, e.g. `6.0.3.374 CE CAS Win ` (trailing space as written).
	pub saved_by: Option<String>,
	/// `date`, `Y-M-D` without padding.
	pub date: Option<String>,
}

/// One entry of `Document.xml/rights` (File ▸ View Copyright Information): a `copyright` notice, or a
/// `publicdomain` mark (which has no year or owner). TI's own documents carry one or more.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rights {
	/// `publicdomain` rather than `copyright`.
	pub public_domain: bool,
	/// `author`.
	pub author: String,
	/// `year`, empty when not given.
	pub year: String,
	/// `owner`, the copyright holder.
	pub owner: String,
	/// `comments`.
	pub comments: String,
}

/// A TI-Nspire document being edited.
#[derive(Debug, Clone)]
pub struct Document {
	version: Option<[u8; 4]>,
	pub(crate) doc_xml: XmlDoc,
	doc_origin: Option<usize>,
	pub(crate) problems: Vec<ProblemData>,
	pub(crate) files: Vec<File>,
	sources: Vec<Source>,
	pub(crate) journal: Journal,
	changes: Vec<Change>,
	guid_seq: u64,
}

impl Document {
	/// Opens a `.tns` document.
	///
	/// # Errors
	/// [`Error::Tns`] for anything `nspire-tns` refuses (damaged or protected documents), [`Error::Xml`] or
	/// [`Error::Structure`] for XML entries that are malformed or not shaped as `Document.xml`/`ProblemN.xml`.
	pub fn open(data: &[u8]) -> Result<Document, Error> {
		let pkg = Package::read(data)?;
		let mut doc_xml = None;
		let mut problems = Vec::new();
		let mut files = Vec::new();
		let mut sources = Vec::new();
		let mut room = xml::MAX_ITEMS;
		for (i, raw) in pkg.entries.into_iter().enumerate() {
			let mut content = raw.decode()?;
			if raw.name == "Document.xml" && doc_xml.is_none() {
				doc_xml = Some((parse_entry(&raw.name, &content, "doc", &mut room)?, i));
			} else if let Some(n) = problem_number(&raw.name) {
				let mut dom = parse_entry(&raw.name, &content, "prob", &mut room)?;
				apps::mend_links(&mut dom.root);
				apps::mend_results(&mut dom.root);
				let (origin, mark) = (Some(i), ProblemMark::default());
				problems.push((n, ProblemData { dom, origin, mark }));
			} else {
				files.push(File {
					name: raw.name.clone(),
					data: std::mem::take(&mut content),
					origin: Some(i),
					unchanged: true,
					packed: Packed::default(),
				});
			}
			sources.push(Source { raw, content });
		}
		let (doc_xml, doc_origin) = doc_xml.ok_or_else(|| structure("the document has no Document.xml"))?;
		if doc_xml.root.child("properties").is_none() {
			problems.iter_mut().for_each(|(_, p)| apps::mend_lines(&mut p.dom.root));
		}
		problems.sort_by_key(|(n, _)| *n);
		if problems.windows(2).any(|w| w[0].0 == w[1].0) {
			return Err(structure("two entries have the same problem number"));
		}
		Ok(Document {
			version: pkg.version,
			doc_xml,
			doc_origin: Some(doc_origin),
			problems: problems.into_iter().map(|(_, p)| p).collect(),
			files,
			sources,
			journal: Journal::default(),
			changes: Vec::new(),
			guid_seq: 0,
		})
	}

	/// A new document with one problem holding one page with `app`, as TI 6.3 creates it.
	///
	/// The version stamp is `0601` (TI desktop pages), `0901` with a Python page (spec section 2.4; design §8.2).
	pub fn new(app: apps::NewApp) -> Document {
		let mut doc = Document::empty();
		let pane = PaneId {
			problem: 0,
			page: 0,
			pane: 0,
		};
		// A fresh document has room for any application; only invalid Python/program names can fail.
		if let Err(e) = doc.apply(crate::Edit::InsertApp { pane, app }) {
			debug_assert!(false, "new document: {e}");
		}
		doc.journal = Journal::default();
		doc
	}

	/// A document with one problem and one page without applications (TI's "choose an application" page).
	pub fn empty() -> Document {
		let doc_xml = xml::parse(&format!("{DECLARATION}{NEW_DOCUMENT}")).expect("built-in Document.xml");
		Document {
			version: Some(*b"0601"),
			doc_xml,
			doc_origin: None,
			problems: vec![ProblemData {
				dom: new_problem(),
				origin: None,
				mark: ProblemMark::default(),
			}],
			files: Vec::new(),
			sources: Vec::new(),
			journal: Journal::default(),
			changes: Vec::new(),
			guid_seq: 0,
		}
	}

	/// Writes the document.
	///
	/// Entries come in TI's order: `Document.xml`, `Problem1.xml` … `ProblemN.xml`, then attachments. An entry
	/// whose contents did not change is written from its original stored bytes (renamed when its problem moved);
	/// an edited XML entry is re-encoded with TIXC's safe writer subset under its own original cipher header; new
	/// entries use the writer's fixed header and TI's ZIP attributes. The output is deterministic.
	///
	/// # Errors
	/// [`Error::Tns`] if an entry cannot be encoded, [`Error::TooLarge`] if [`Document::open`] would refuse the
	/// result for its size.
	pub fn save(&self) -> Result<Vec<u8>, Error> {
		let files: usize = self.files.iter().map(|f| f.data.len()).sum();
		let mut problems: Vec<_> = self.problems.iter().map(|p| with_placeholders(&p.dom)).collect();
		if self.doc_xml.root.child("properties").is_none() {
			// `open` takes these numbers for those of versions 1.0.x: a pasted page of TI's software has them too.
			for p in problems.iter_mut().filter(|p| apps::has_old_lines(&p.root)) {
				apps::keep_lines(&mut p.to_mut().root);
			}
		}
		for p in problems.iter_mut().filter(|p| apps::loses_format(&p.root)) {
			apps::keep_formats(&mut p.to_mut().root);
		}
		let parts = std::iter::once(&self.doc_xml).chain(problems.iter().map(|p| &**p));
		if files > nspire_tns::MAX_TOTAL - nspire_tns::MAX_XML
			|| parts.map(|x| x.root.items()).sum::<usize>() > xml::MAX_ITEMS
		{
			return Err(Error::TooLarge);
		}
		let mut entries = Vec::with_capacity(1 + self.problems.len() + self.files.len());
		let mut size = 0;
		entries.push(self.xml_entry("Document.xml", &self.doc_xml, self.doc_origin, &mut size)?);
		for (i, (p, dom)) in self.problems.iter().zip(&problems).enumerate() {
			entries.push(self.xml_entry(&format!("Problem{}.xml", i + 1), dom, p.origin, &mut size)?);
		}
		if size > nspire_tns::MAX_XML {
			return Err(Error::TooLarge);
		}
		for f in &self.files {
			entries.push(self.file_entry(f)?);
		}
		Ok(Package {
			version: self.version,
			entries,
		}
		.write()?)
	}

	/// Page `id` as a reader of the saved file finds it, without the work of saving the other pages.
	pub fn saved_page(&self, id: PageId) -> Result<nspire_tns::Page, Error> {
		let card = self.card_index(id)?;
		let problem = &self.problems[id.problem];
		let whole = &problem.dom.root;
		let mut root = Element::new(&whole.name);
		root.attrs.clone_from(&whole.attrs);
		root.children = (0..)
			.zip(&whole.children)
			.filter(|(i, c)| *i == card || c.as_element().is_none_or(|e| e.local_name() != "card"))
			.map(|(_, c)| c.clone())
			.collect();
		root.children
			.iter_mut()
			.filter_map(Node::as_element_mut)
			.for_each(drop_placeholders);
		let names = whole.children[card]
			.as_element()
			.map(|c| self.files_named_in(c))
			.unwrap_or_default();
		let dom = XmlDoc {
			prolog: problem.dom.prolog.clone(),
			root,
			epilog: problem.dom.epilog.clone(),
		};
		let mut size = 0;
		let mut entries = vec![
			self.xml_entry("Document.xml", &self.doc_xml, self.doc_origin, &mut size)?,
			self.xml_entry("Problem1.xml", &dom, problem.origin, &mut size)?,
		];
		for f in self.files.iter().filter(|f| names.contains(&f.name)) {
			entries.push(self.file_entry(f)?);
		}
		let saved = Package {
			version: self.version,
			entries,
		}
		.write()?;
		nspire_tns::Document::read(&saved)?
			.problems
			.into_iter()
			.flat_map(|p| p.pages)
			.next()
			.ok_or_else(|| structure("card"))
	}

	fn file_entry(&self, f: &File) -> Result<RawEntry, Error> {
		let source = f.origin.map(|o| &self.sources[o].raw);
		let raw = match (f.packed.0.get(), source) {
			(Some(raw), _) => raw,
			(None, Some(raw)) if f.unchanged => raw,
			(None, source) => {
				let raw = match source {
					Some(raw) => {
						let mut raw = raw.clone();
						raw.set_file(&f.data)?;
						raw
					}
					None => RawEntry::new_file(&f.name, &f.data)?,
				};
				f.packed.0.get_or_init(|| raw)
			}
		};
		Ok(RawEntry {
			name: f.name.clone(),
			..raw.clone()
		})
	}

	/// The entry of an XML part; its length is added to `size`.
	fn xml_entry(&self, name: &str, dom: &XmlDoc, origin: Option<usize>, size: &mut usize) -> Result<RawEntry, Error> {
		let xml = dom.to_xml();
		if xml.len() > nspire_tns::MAX_ENTRY {
			return Err(Error::TooLarge);
		}
		*size += xml.len();
		Ok(match origin.map(|o| &self.sources[o]) {
			Some(s) if s.content == xml.as_bytes() => RawEntry {
				name: name.to_owned(),
				..s.raw.clone()
			},
			Some(s) => {
				let mut raw = RawEntry {
					name: name.to_owned(),
					..s.raw.clone()
				};
				if s.raw.method == METHOD_TI {
					raw.set_xml(&xml, s.raw.cipher_header())?;
				} else if raw.set_xml(&xml, None).is_err() {
					// TIXC cannot carry another tool's free tag spacing: that entry stays plain.
					raw.set_file(xml.as_bytes())?;
				}
				raw
			}
			None => RawEntry::new_xml(name, &xml, None)?,
		})
	}

	/// The format version stamp, e.g. `*b"0601"` (spec section 2.4); `None` for a plain ZIP.
	pub fn version(&self) -> Option<[u8; 4]> {
		self.version
	}

	/// `Document.xml` as a DOM, read-only.
	pub fn document_xml(&self) -> &Element {
		&self.doc_xml.root
	}

	/// The document settings (`settings` children) as (name, value) pairs in file order.
	pub fn settings(&self) -> Vec<(String, String)> {
		self.doc_xml
			.root
			.child("settings")
			.map(|s| s.elements().map(|e| (e.name.clone(), e.text())).collect())
			.unwrap_or_default()
	}

	/// One setting's value, e.g. `setting("ddig")`.
	pub fn setting(&self, name: &str) -> Option<String> {
		self.doc_xml.root.child("settings")?.child(name).map(Element::text)
	}

	/// The settings that drive calculation and display (Display Digits, Angle, …).
	pub fn display_settings(&self) -> DisplaySettings {
		let settings = self.settings();
		DisplaySettings::from_document(settings.iter().map(|(k, v)| (k.as_str(), v.as_str())))
	}

	/// `properties`, when recorded.
	pub fn properties(&self) -> Option<Properties> {
		let p = self.doc_xml.root.child("properties")?;
		let get = |k: &str| p.child(k).map(Element::text);
		Some(Properties {
			product: get("product"),
			platform: get("platform"),
			saved_by: get("swver"),
			date: get("date"),
		})
	}

	/// The `rights` entries, in document order; none in a new document.
	pub fn rights(&self) -> Vec<Rights> {
		let Some(r) = self.doc_xml.root.child("rights") else {
			return Vec::new();
		};
		r.elements()
			.filter(|e| matches!(e.local_name(), "copyright" | "publicdomain"))
			.map(|e| {
				let get = |k: &str| e.child(k).map(Element::text).unwrap_or_default();
				Rights {
					public_domain: e.local_name() == "publicdomain",
					author: get("author"),
					year: get("year"),
					owner: get("owner"),
					comments: get("comments"),
				}
			})
			.collect()
	}

	/// The page size in pixels the content was laid out for (`cardIntendedData`), when recorded.
	pub fn page_size(&self) -> Option<(u32, u32)> {
		let c = self.doc_xml.root.child("cardIntendedData")?;
		let n = |k: &str| c.child(k)?.text().trim().parse().ok();
		Some((n("cardIntendedWidth")?, n("cardIntendedHeight")?))
	}

	/// Handheld or computer page size; documents without `cardIntendedData` are handheld documents.
	pub fn page_size_kind(&self) -> PageSize {
		match self.page_size() {
			Some((w, _)) if w > 320 => PageSize::Computer,
			_ => PageSize::Handheld,
		}
	}

	/// Whether the author marked the document read-only (`readOnlyMode`). As in TI's software every edit works; only
	/// the file itself must not be saved over: see [`Document::set_read_only`] for the copy.
	pub fn read_only(&self) -> bool {
		self.setting("readOnlyMode").is_some_and(|v| v.trim() == "1")
	}

	/// Number of problems.
	pub fn problem_count(&self) -> usize {
		self.problems.len()
	}

	/// A problem.
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when out of range.
	pub fn problem(&self, index: usize) -> Result<ProblemRef<'_>, Error> {
		let data = self
			.problems
			.get(index)
			.ok_or_else(|| invalid(format!("no problem {index}")))?;
		Ok(ProblemRef {
			doc: self,
			index,
			root: &data.dom.root,
		})
	}

	/// All problems.
	pub fn problems(&self) -> impl Iterator<Item = ProblemRef<'_>> {
		(0..self.problems.len()).filter_map(|i| self.problem(i).ok())
	}

	/// A pane by id.
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when out of range.
	pub fn pane(&self, id: PaneId) -> Result<PaneRef<'_>, Error> {
		self.problem(id.problem)?.page(id.page)?.pane(id.pane)
	}

	/// The attachments in file order.
	pub fn files(&self) -> &[File] {
		&self.files
	}

	/// The attachment with this entry name.
	pub fn file(&self, name: &str) -> Option<&File> {
		self.files.iter().find(|f| f.name == name)
	}

	/// Whether there is something to undo.
	pub fn can_undo(&self) -> bool {
		!self.journal.undo.is_empty()
	}

	/// Whether there is something to redo.
	pub fn can_redo(&self) -> bool {
		!self.journal.redo.is_empty()
	}

	/// The label of the step [`Document::undo`] would revert.
	pub fn undo_label(&self) -> Option<&str> {
		self.journal.undo.last().map(|s| s.label.as_str())
	}

	/// The label of the step [`Document::redo`] would repeat.
	pub fn redo_label(&self) -> Option<&str> {
		self.journal.redo.last().map(|s| s.label.as_str())
	}

	/// Forgets undo and redo history (TI does this when a variable is locked).
	pub fn clear_history(&mut self) {
		self.journal.undo.clear();
		self.journal.redo.clear();
	}

	/// Starts a transaction: every edit until the matching [`Document::commit`] becomes one undo step.
	/// Transactions nest; only the outermost one records a step.
	pub fn begin(&mut self, label: &str) {
		match &mut self.journal.open {
			Some((_, depth)) => *depth += 1,
			None => {
				self.journal.open = Some((
					Step {
						label: label.to_owned(),
						ops: Vec::new(),
					},
					1,
				))
			}
		}
	}

	/// Ends a transaction started with [`Document::begin`]; whether it recorded a step, which an empty one does not.
	pub fn commit(&mut self) -> bool {
		if matches!(self.journal.open, Some((_, 1))) && !self.journal.sweep.is_empty() {
			let names = std::mem::take(&mut self.journal.sweep);
			// Journaled in the step, so undo brings an attachment back byte for byte. Removing cannot fail.
			let _ = self.drop_unreferenced(&names);
		}
		let Some((step, depth)) = self.journal.open.take() else {
			return false;
		};
		let recorded = depth == 1 && !step.ops.is_empty();
		if depth > 1 {
			self.journal.open = Some((step, depth - 1));
		} else if recorded {
			self.journal.undo.push(step);
			self.journal.redo.clear();
			if std::mem::take(&mut self.journal.locked) {
				self.clear_history();
			}
		}
		recorded
	}

	/// Makes the last step part of the one before it: one undo takes both back. An older value of a node that the
	/// older step holds already is dropped, so a step that repeats all day stays small. `false` with none before it.
	pub fn join_steps(&mut self) -> bool {
		let undo = &mut self.journal.undo;
		if undo.len() < 2 {
			return false;
		}
		let Some(new) = undo.pop() else { return false };
		let Some(old) = undo.last_mut() else { return false };
		let moves = |op: &Op| {
			!matches!(
				op,
				Op::Dom {
					op: DomOp::Replace(_) | DomOp::Tag(_),
					..
				}
			)
		};
		for op in new.ops {
			// The paths of older operations name the same nodes only while nothing moved since.
			let since = old.ops.iter().rposition(moves).map_or(0, |i| i + 1);
			let same = |o: &Op| match (o, &op) {
				(
					Op::Dom {
						target: t,
						path: p,
						op: a,
					},
					Op::Dom { target, path, op: b },
				) => t == target && p == path && std::mem::discriminant(a) == std::mem::discriminant(b),
				_ => false,
			};
			if moves(&op) || !old.ops[since..].iter().any(same) {
				old.ops.push(op);
			}
		}
		true
	}

	/// Applies `edits` as part of the last step and leaves Redo as it is. `None`, with nothing changed, when there is
	/// no step, an edit does not fit, or one adds or removes a node: what Redo brings back finds its nodes by place.
	pub fn amend(&mut self, edits: &[Edit]) -> Option<Vec<Change>> {
		if self.journal.undo.is_empty() || self.journal.open.is_some() {
			return None;
		}
		self.begin("");
		let fits = self.apply_all(edits.to_vec());
		let stays = |op: &Op| match op {
			Op::Dom { op, .. } => match op {
				DomOp::Replace(old) => !matches!(old, Node::Element(_)),
				DomOp::Tag(_) => true,
				DomOp::Insert(..) | DomOp::Remove(_) => false,
			},
			_ => false,
		};
		let open = self.journal.open.as_ref();
		// A lock ends the history, so it is a step of its own.
		if fits.is_err() || self.journal.locked || !open.is_some_and(|(step, _)| step.ops.iter().all(stays)) {
			self.rollback();
			return None;
		}
		let (step, _) = self.journal.open.take()?;
		self.journal.undo.last_mut()?.ops.extend(step.ops);
		fits.ok()
	}

	/// Abandons the outermost open transaction, reverting every edit made in it.
	pub fn rollback(&mut self) -> Vec<Change> {
		let Some((step, _)) = self.journal.open.take() else {
			return Vec::new();
		};
		self.journal.sweep.clear();
		self.journal.locked = false;
		self.changes.clear();
		self.revert(step.ops);
		std::mem::take(&mut self.changes)
	}

	/// Reverts the last step.
	///
	/// An open transaction is committed first. Returns the changes, or `None` when there is nothing to undo.
	pub fn undo(&mut self) -> Option<Vec<Change>> {
		self.commit_all();
		let step = self.journal.undo.pop()?;
		self.changes.clear();
		let redo = self.revert(step.ops);
		self.journal.redo.push(Step {
			label: step.label,
			ops: redo,
		});
		Some(std::mem::take(&mut self.changes))
	}

	/// Repeats the last undone step.
	pub fn redo(&mut self) -> Option<Vec<Change>> {
		self.commit_all();
		let step = self.journal.redo.pop()?;
		self.changes.clear();
		let undo = self.revert(step.ops);
		self.journal.undo.push(Step {
			label: step.label,
			ops: undo,
		});
		Some(std::mem::take(&mut self.changes))
	}

	fn commit_all(&mut self) {
		while self.journal.open.is_some() {
			self.commit();
		}
	}

	/// Applies recorded inverse operations in reverse order; returns their inverses in execution order.
	fn revert(&mut self, ops: Vec<Op>) -> Vec<Op> {
		let mut back = Vec::with_capacity(ops.len());
		for op in ops.into_iter().rev() {
			match self.run(op) {
				Ok(inverse) => back.push(inverse),
				// The journal only holds inverses of operations that succeeded on this exact state.
				Err(e) => debug_assert!(false, "journal replay failed: {e}"),
			}
		}
		back
	}

	/// Runs an edit inside its own (nested) transaction, atomically: on error everything it did is reverted.
	pub(crate) fn transact<R>(
		&mut self,
		label: &str,
		f: impl FnOnce(&mut Document) -> Result<R, Error>,
	) -> Result<(R, Vec<Change>), Error> {
		self.begin(label);
		let mark = self.journal.open.as_ref().map_or(0, |(s, _)| s.ops.len());
		let outer_changes = std::mem::take(&mut self.changes);
		let locked = self.journal.locked;
		match f(self) {
			Ok(r) => {
				self.commit();
				let changes = std::mem::replace(&mut self.changes, outer_changes);
				// An edit nested in another one (or in an open transaction) reports to the outer one too.
				if self.journal.open.is_some() {
					for c in &changes {
						self.note(c.clone());
					}
				}
				Ok((r, changes))
			}
			Err(e) => {
				let undone = match &mut self.journal.open {
					Some((step, _)) => step.ops.split_off(mark),
					None => Vec::new(),
				};
				self.revert(undone);
				self.journal.locked = locked;
				self.commit();
				self.changes = outer_changes;
				Err(e)
			}
		}
	}

	/// Executes one operation and records its inverse in the open transaction.
	pub(crate) fn exec(&mut self, op: Op) -> Result<(), Error> {
		let inverse = self.run(op)?;
		match &mut self.journal.open {
			Some((step, _)) => step.ops.push(inverse),
			None => {
				self.journal.undo.push(Step {
					label: String::new(),
					ops: vec![inverse],
				});
				self.journal.redo.clear();
			}
		}
		Ok(())
	}

	/// Executes one operation without journaling; returns its inverse and records the change.
	fn run(&mut self, op: Op) -> Result<Op, Error> {
		let missing = || structure("an edit addressed a node that does not exist");
		let inverse = match op {
			Op::Dom { target, path, op } => {
				let change = self.classify(target, &path, &op);
				let root = match target {
					Target::Document => &mut self.doc_xml.root,
					Target::Problem(p) => &mut self.problems.get_mut(p).ok_or_else(missing)?.dom.root,
				};
				let inverse = journal::apply_dom(root, &path, op).ok_or_else(missing)?;
				self.note(change);
				Op::Dom {
					target,
					path,
					op: inverse,
				}
			}
			Op::InsertProblem { index, problem } => {
				if index > self.problems.len() {
					return Err(missing());
				}
				self.problems.insert(index, *problem);
				self.note(Change::Problems);
				Op::RemoveProblem { index }
			}
			Op::RemoveProblem { index } => {
				if index >= self.problems.len() {
					return Err(missing());
				}
				let problem = Box::new(self.problems.remove(index));
				self.note(Change::Problems);
				Op::InsertProblem { index, problem }
			}
			Op::InsertFile { index, file } => {
				if index > self.files.len() {
					return Err(missing());
				}
				self.note(Change::File(file.name.clone()));
				self.files.insert(index, file);
				Op::RemoveFile { index }
			}
			Op::RemoveFile { index } => {
				if index >= self.files.len() {
					return Err(missing());
				}
				let file = self.files.remove(index);
				self.note(Change::File(file.name.clone()));
				Op::InsertFile { index, file }
			}
			Op::ReplaceFile { index, file } => {
				let slot = self.files.get_mut(index).ok_or_else(missing)?;
				let old = std::mem::replace(slot, file);
				let new_name = slot.name.clone();
				if old.name != new_name {
					self.note(Change::File(old.name.clone()));
				}
				self.note(Change::File(new_name));
				Op::ReplaceFile { index, file: old }
			}
			Op::Version(v) => {
				let old = std::mem::replace(&mut self.version, v);
				self.note(Change::Version);
				Op::Version(old)
			}
		};
		Ok(inverse)
	}

	fn note(&mut self, change: Change) {
		if let Change::Variables { problem, names } = &change
			&& let Some(Change::Variables { names: have, .. }) = self
				.changes
				.iter_mut()
				.find(|c| matches!(c, Change::Variables { problem: p, .. } if p == problem))
		{
			for n in names {
				if !have.contains(n) {
					have.push(n.clone());
				}
			}
			return;
		}
		if !self.changes.contains(&change) {
			self.changes.push(change);
		}
	}

	/// What a DOM operation changes, judged before it runs.
	fn classify(&self, target: Target, path: &[usize], op: &DomOp) -> Change {
		let Target::Problem(p) = target else {
			return Change::Settings;
		};
		let Some(root) = self.problems.get(p).map(|d| &d.dom.root) else {
			return Change::Problem(p);
		};
		let kind = |e: Option<&Element>| e.map(|e| e.local_name().to_owned()).unwrap_or_default();
		let Some((&first, rest)) = path.split_first() else {
			let node = match op {
				DomOp::Insert(_, n) => n.as_element(),
				DomOp::Remove(i) => root.children.get(*i).and_then(Node::as_element),
				_ => None,
			};
			return match kind(node).as_str() {
				"card" => Change::Pages(p),
				"sym" => Change::Variables {
					problem: p,
					names: node.map(sym::names_in).unwrap_or_default(),
				},
				_ => Change::Problem(p),
			};
		};
		let Some(child) = root.children.get(first).and_then(Node::as_element) else {
			return Change::Problem(p);
		};
		match child.local_name() {
			"sym" => {
				let mut names = Vec::new();
				match (rest.first(), op) {
					(Some(&k), _) => {
						if let Some(e) = child.children.get(k).and_then(Node::as_element) {
							names.extend(sym::names_in_entry(e));
						}
						if let (1, DomOp::Replace(Node::Element(e))) = (rest.len(), op) {
							names.extend(sym::names_in_entry(e));
						}
					}
					(None, DomOp::Insert(_, Node::Element(e))) => names.extend(sym::names_in_entry(e)),
					(None, DomOp::Remove(i)) => {
						if let Some(e) = child.children.get(*i).and_then(Node::as_element) {
							names.extend(sym::names_in_entry(e));
						}
					}
					_ => names.extend(sym::names_in(child)),
				}
				names.dedup();
				Change::Variables { problem: p, names }
			}
			"card" => {
				let page = count_named(root, first, "card");
				let id = PageId { problem: p, page };
				match rest.first() {
					Some(&w) if child.children.get(w).and_then(Node::as_element).is_some_and(is_widget) => {
						Change::Pane(PaneId {
							problem: p,
							page,
							pane: count_widgets(child, w),
						})
					}
					_ => Change::Page(id),
				}
			}
			_ => Change::Problem(p),
		}
	}

	/// Clones the problem's root, lets `f` edit the clone, and executes the difference as journaled operations.
	pub(crate) fn mutate_problem<R>(
		&mut self,
		problem: usize,
		f: impl FnOnce(&mut Element) -> Result<R, Error>,
	) -> Result<R, Error> {
		let old = &self
			.problems
			.get(problem)
			.ok_or_else(|| invalid(format!("no problem {problem}")))?
			.dom
			.root;
		let mut new = old.clone();
		let r = f(&mut new)?;
		self.exec_diff(Target::Problem(problem), &[], &new)?;
		Ok(r)
	}

	/// The same for `Document.xml`.
	pub(crate) fn mutate_document_xml<R>(
		&mut self,
		f: impl FnOnce(&mut Element) -> Result<R, Error>,
	) -> Result<R, Error> {
		let mut new = self.doc_xml.root.clone();
		let r = f(&mut new)?;
		self.exec_diff(Target::Document, &[], &new)?;
		Ok(r)
	}

	/// Makes the element at `path` of an XML part equal to `new`.
	pub(crate) fn exec_diff(&mut self, target: Target, path: &[usize], new: &Element) -> Result<(), Error> {
		let root = match target {
			Target::Document => &self.doc_xml.root,
			Target::Problem(p) => &self.problems[p].dom.root,
		};
		let old = root.element(path).ok_or_else(|| structure("path"))?;
		let mut ops = Vec::new();
		journal::diff(&mut path.to_vec(), old, new, &mut ops);
		for (path, op) in ops {
			self.exec(Op::Dom { target, path, op })?;
		}
		Ok(())
	}

	pub(crate) fn insert_problem(&mut self, index: usize, dom: XmlDoc) -> Result<(), Error> {
		self.exec(Op::InsertProblem {
			index,
			problem: Box::new(ProblemData {
				dom,
				origin: None,
				mark: ProblemMark::default(),
			}),
		})
	}

	pub(crate) fn take_problem(&mut self, index: usize) -> Result<ProblemData, Error> {
		let data = self
			.problems
			.get(index)
			.cloned()
			.ok_or_else(|| invalid(format!("no problem {index}")))?;
		self.exec(Op::RemoveProblem { index })?;
		Ok(data)
	}

	pub(crate) fn put_problem(&mut self, index: usize, data: ProblemData) -> Result<(), Error> {
		self.exec(Op::InsertProblem {
			index,
			problem: Box::new(data),
		})
	}

	/// Adds, replaces (`Some`) or removes (`None`) an attachment by name.
	pub(crate) fn set_file(&mut self, name: &str, data: Option<Vec<u8>>) -> Result<(), Error> {
		if data.as_ref().is_some_and(|d| d.len() > MAX_FILE) {
			return Err(invalid(format!(
				"{name} is larger than 32 MiB, which no document can hold"
			)));
		}
		match (self.files.iter().position(|f| f.name == name), data) {
			(Some(i), Some(d)) if self.files[i].data == d => Ok(()),
			(Some(i), Some(d)) => {
				let file = self.files[i].with_data(d);
				self.exec(Op::ReplaceFile { index: i, file })
			}
			(Some(i), None) => self.exec(Op::RemoveFile { index: i }),
			(None, Some(d)) => self.exec(Op::InsertFile {
				index: self.files.len(),
				file: File::new(name, d),
			}),
			(None, None) => Ok(()),
		}
	}

	/// Renames an attachment, keeping its contents and original bytes.
	pub(crate) fn rename_file(&mut self, from: &str, to: &str) -> Result<(), Error> {
		if from == to {
			return Ok(());
		}
		if self.file(to).is_some() {
			return Err(invalid(format!("the document already holds {to}")));
		}
		match self.files.iter().position(|f| f.name == from) {
			Some(i) => {
				let file = self.files[i].renamed(to);
				self.exec(Op::ReplaceFile { index: i, file })
			}
			None => Ok(()),
		}
	}

	pub(crate) fn set_version(&mut self, v: Option<[u8; 4]>) -> Result<(), Error> {
		if v == self.version {
			Ok(())
		} else {
			self.exec(Op::Version(v))
		}
	}

	/// The path from a problem's root to a card, and the card.
	pub(crate) fn card_index(&self, id: PageId) -> Result<usize, Error> {
		let root = &self.problem(id.problem)?.root;
		nth_named(root, "card", id.page).ok_or_else(|| invalid(format!("no page {}.{}", id.problem + 1, id.page + 1)))
	}

	/// The path from a problem's root to a pane's widget.
	pub(crate) fn pane_path(&self, id: PaneId) -> Result<[usize; 2], Error> {
		let card = self.card_index(id.page_id())?;
		let el = self.problems[id.problem].dom.root.children[card]
			.as_element()
			.ok_or_else(|| structure("card"))?;
		let w = nth_widget(el, id.pane).ok_or_else(|| invalid(format!("no pane {} on that page", id.pane)))?;
		Ok([card, w])
	}

	/// A fresh 32-digit hex GUID that occurs nowhere in the document; deterministic for a given edit sequence.
	pub(crate) fn fresh_guid(&mut self) -> String {
		loop {
			self.guid_seq += 1;
			let mut h = Fnv::new(0x6e73_7069_7265_646f);
			h.write(&self.guid_seq.to_le_bytes());
			h.write(&(self.problems.len() as u64).to_le_bytes());
			let a = h.finish();
			h.write(b"guid");
			let guid = format!("{a:016X}{:016X}", h.finish());
			if !self.contains_text(&guid) {
				return guid;
			}
		}
	}

	/// The entry name [`crate::Edit::AddImage`] gives `image` when it is the next edit, so that the edits after it
	/// in one transaction can refer to the attachment.
	///
	/// # Errors
	/// [`Error::Image`] when the image cannot be encoded.
	pub fn next_image_name(&self, image: &crate::image::Image) -> Result<String, Error> {
		Ok(self.fresh_image_name(&image.to_bmp()?))
	}

	/// A fresh image entry name (`<32 hex>.BMP`, spec section 7.12) derived from the image contents.
	pub(crate) fn fresh_image_name(&self, data: &[u8]) -> String {
		let mut h = Fnv::new(0x696d_6167_6573_2121);
		h.write(data);
		loop {
			let a = h.finish();
			h.write(b"n");
			let name = format!("{a:016X}{:016X}.BMP", h.finish());
			if self.file(&name).is_none() && !self.contains_text(&name) {
				return name;
			}
		}
	}

	/// Whether some XML entry mentions `text` (attachment and GUID references).
	pub(crate) fn contains_text(&self, text: &str) -> bool {
		self.problems.iter().any(|p| p.dom.root.to_xml().contains(text))
	}

	/// Removes attachments named in `names` that no XML entry mentions any more.
	pub(crate) fn drop_unreferenced(&mut self, names: &[String]) -> Result<(), Error> {
		let xml: Vec<String> = self.problems.iter().map(|p| p.dom.root.to_xml()).collect();
		for name in names {
			// A working copy is never named in XML; it lives as long as its program is.
			let named = name.strip_suffix('t').filter(|n| n.ends_with(".py")).unwrap_or(name);
			if self.file(name).is_some() && !xml.iter().any(|x| names_file(x, named)) {
				self.set_file(name, None)?;
			}
		}
		Ok(())
	}
}

/// Whether `xml` names the attachment `name` as a whole: `data.py` holds `a.py`, which may be another page's program.
/// In a script's list of images the name stands after its length, with no gap.
pub(crate) fn names_file(xml: &str, name: &str) -> bool {
	let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
	let length = crate::apps::letters(name.chars().count());
	xml.match_indices(name).any(|(i, _)| {
		!part(xml[..i].chars().next_back()) && !part(xml[i + name.len()..].chars().next())
			|| name.ends_with(".BMP") && xml[..i].ends_with(&length)
	})
}

/// A problem: a variable scope holding pages.
#[derive(Debug, Clone, Copy)]
pub struct ProblemRef<'a> {
	doc: &'a Document,
	index: usize,
	root: &'a Element,
}

impl<'a> ProblemRef<'a> {
	/// The problem's index.
	pub fn index(&self) -> usize {
		self.index
	}

	/// Which problem it is after others came before it or it moved.
	pub fn mark(&self) -> ProblemMark {
		self.doc.problems[self.index].mark.clone()
	}

	/// The problem name (`pbname`, usually empty).
	pub fn name(&self) -> String {
		self.root.attr("pbname").map(|s| s.into_owned()).unwrap_or_default()
	}

	/// The `prob` element, read-only.
	pub fn element(&self) -> &'a Element {
		self.root
	}

	/// The problem's variables in file order.
	pub fn variables(&self) -> Vec<Variable> {
		sym::read(self.root)
	}

	/// A variable by name, compared as TI does (case-insensitive).
	pub fn variable(&self, name: &str) -> Option<Variable> {
		self.variables().into_iter().find(|v| sym::same_name(&v.name, name))
	}

	/// Number of pages.
	pub fn page_count(&self) -> usize {
		self.root.elements().filter(|e| e.local_name() == "card").count()
	}

	/// A page.
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when out of range.
	pub fn page(&self, index: usize) -> Result<PageRef<'a>, Error> {
		let card = self
			.root
			.elements()
			.filter(|e| e.local_name() == "card")
			.nth(index)
			.ok_or_else(|| invalid(format!("no page {}.{}", self.index + 1, index + 1)))?;
		Ok(PageRef {
			doc: self.doc,
			id: PageId {
				problem: self.index,
				page: index,
			},
			card,
		})
	}

	/// All pages.
	pub fn pages(&self) -> impl Iterator<Item = PageRef<'a>> + 'a {
		let this = *self;
		(0..self.page_count()).filter_map(move |i| this.page(i).ok())
	}

	/// The graph from variables to what depends on them, for recalculation.
	pub fn dependencies(&self) -> DependencyGraph {
		DependencyGraph::of(self)
	}
}

/// A page (`card`).
#[derive(Debug, Clone, Copy)]
pub struct PageRef<'a> {
	doc: &'a Document,
	id: PageId,
	card: &'a Element,
}

impl<'a> PageRef<'a> {
	/// The page's id.
	pub fn id(&self) -> PageId {
		self.id
	}

	/// The layout.
	pub fn layout(&self) -> Layout {
		Layout::of(self.card)
	}

	/// The `card` element, read-only.
	pub fn element(&self) -> &'a Element {
		self.card
	}

	/// The place of `layout` that each pane stands in: a free one in front of a pane holds TI's placeholder. The first
	/// ones when `layout` does not have all of them.
	pub fn places(&self, layout: Layout) -> Vec<usize> {
		let own = places(self.card);
		if fit(&own, layout) {
			own
		} else {
			(0..own.len()).collect()
		}
	}

	/// Number of application panes.
	pub fn pane_count(&self) -> usize {
		self.card.elements().filter(|e| is_widget(e)).count()
	}

	/// A pane.
	///
	/// # Errors
	/// [`Error::InvalidEdit`] when out of range.
	pub fn pane(&self, index: usize) -> Result<PaneRef<'a>, Error> {
		let widget = self
			.card
			.elements()
			.filter(|e| is_widget(e))
			.nth(index)
			.ok_or_else(|| {
				invalid(format!(
					"no pane {index} on page {}.{}",
					self.id.problem + 1,
					self.id.page + 1
				))
			})?;
		Ok(PaneRef {
			doc: self.doc,
			id: PaneId {
				problem: self.id.problem,
				page: self.id.page,
				pane: index,
			},
			widget,
		})
	}

	/// All panes.
	pub fn panes(&self) -> impl Iterator<Item = PaneRef<'a>> + 'a {
		let this = *self;
		(0..self.pane_count()).filter_map(move |i| this.pane(i).ok())
	}

	/// The kind of the first pane, which names the page; `None` for a page without applications.
	pub fn kind(&self) -> Option<AppKind> {
		self.pane(0).ok().map(|p| p.kind())
	}
}

/// One application on a page (`wdgt`).
#[derive(Debug, Clone, Copy)]
pub struct PaneRef<'a> {
	doc: &'a Document,
	id: PaneId,
	widget: &'a Element,
}

impl<'a> PaneRef<'a> {
	/// The pane's id.
	pub fn id(&self) -> PaneId {
		self.id
	}

	/// Which application.
	pub fn kind(&self) -> AppKind {
		AppKind::of(self.widget)
	}

	/// The `wdgt` element, read-only.
	pub fn element(&self) -> &'a Element {
		self.widget
	}

	/// The typed view of the application.
	///
	/// # Errors
	/// [`Error::Structure`] or [`Error::Xml`] when the application's XML is not as the format describes.
	pub fn app(&self) -> Result<App, Error> {
		apps::read(self.doc, self.widget)
	}

	/// The sliders on a Graphs, Geometry or Data & Statistics pane, in document order.
	pub fn sliders(&self) -> Vec<apps::Slider> {
		apps::read_sliders(self.widget)
	}

	/// The document the pane is in.
	pub(crate) fn document(&self) -> &'a Document {
		self.doc
	}
}

/// Whether `e` is an application of a page.
pub(crate) fn is_widget(e: &Element) -> bool {
	e.local_name() == "wdgt" && !is_placeholder(e)
}

/// What TI writes for a place without an application.
const PLACEHOLDER: &str = "TI.Placeholder";

fn is_placeholder(e: &Element) -> bool {
	e.local_name() == "wdgt" && e.attr("type").as_deref() == Some(PLACEHOLDER)
}

pub(crate) fn drop_placeholders(card: &mut Element) {
	card.children.retain(|n| !n.as_element().is_some_and(is_placeholder));
}

fn placeholder() -> Node {
	Node::Element(
		Element::new("wdgt")
			.attr_with("xmlns:ph", "urn:TI.Placeholder")
			.attr_with("type", PLACEHOLDER)
			.child_with(Element::with_text("ph:mFlags", "16")),
	)
}

/// The place of each application of a page, counted with TI's placeholders.
pub(crate) fn places(card: &Element) -> Vec<usize> {
	let all = card.elements().filter(|e| e.local_name() == "wdgt").enumerate();
	all.filter(|(_, e)| !is_placeholder(e)).map(|(i, _)| i).collect()
}

/// Puts the applications of a page into `places`, which rise, with placeholders in the free ones between them.
pub(crate) fn set_places(card: &mut Element, places: &[usize]) {
	drop_placeholders(card);
	let mut free = 0;
	for (n, &place) in places.iter().enumerate() {
		let Some(at) = nth_widget(card, n) else { return };
		let gap = place.saturating_sub(n + free);
		card.children.splice(at..at, (0..gap).map(|_| placeholder()));
		free += gap;
	}
}

/// Whether `layout` has `places`, which rise.
fn fit(places: &[usize], layout: Layout) -> bool {
	places
		.last()
		.is_none_or(|&p| layout.slots().is_some_and(|slots| p < slots))
}

/// Puts the applications of a page into the first places when `layout` does not have all of theirs.
pub(crate) fn fit_places(card: &mut Element, layout: Layout) {
	if !fit(&places(card), layout) {
		drop_placeholders(card);
	}
}

/// `problem` as it is saved. TI's software ends with an access violation when it shows a page without any `wdgt`.
fn with_placeholders(problem: &XmlDoc) -> Cow<'_, XmlDoc> {
	let bare = |e: &Element| e.local_name() == "card" && !e.elements().any(|w| w.local_name() == "wdgt");
	if !problem.root.elements().any(bare) {
		return Cow::Borrowed(problem);
	}
	let mut problem = problem.clone();
	let cards = problem.root.children.iter_mut().filter_map(Node::as_element_mut);
	for card in cards.filter(|e| bare(e)) {
		card.self_closing = false;
		card.children.push(placeholder());
	}
	Cow::Owned(problem)
}

/// The index in `e.children` of the `n`-th child element named `local` (any prefix).
pub(crate) fn nth_named(e: &Element, local: &str, n: usize) -> Option<usize> {
	e.indexed_elements()
		.filter(|(_, c)| c.local_name() == local)
		.nth(n)
		.map(|(i, _)| i)
}

pub(crate) fn nth_widget(card: &Element, n: usize) -> Option<usize> {
	card.indexed_elements()
		.filter(|(_, e)| is_widget(e))
		.nth(n)
		.map(|(i, _)| i)
}

/// How many children named `local` come before child index `end`.
fn count_named(e: &Element, end: usize, local: &str) -> usize {
	e.children[..end]
		.iter()
		.filter_map(Node::as_element)
		.filter(|c| c.local_name() == local)
		.count()
}

fn count_widgets(card: &Element, end: usize) -> usize {
	card.children[..end]
		.iter()
		.filter_map(Node::as_element)
		.filter(|e| is_widget(e))
		.count()
}

fn problem_number(name: &str) -> Option<u32> {
	let digits = name.strip_prefix("Problem")?.strip_suffix(".xml")?;
	(!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
		.then(|| digits.parse().ok())
		.flatten()
}

fn parse_entry(name: &str, content: &[u8], root: &str, room: &mut usize) -> Result<XmlDoc, Error> {
	let text = std::str::from_utf8(content).map_err(|_| structure(format!("{name} is not UTF-8")))?;
	let dom = xml::parse_within(text, room).map_err(|error| Error::Xml {
		entry: name.to_owned(),
		error,
	})?;
	if dom.root.local_name() != root {
		return Err(structure(format!(
			"{name}: root element is {}, not {root}",
			dom.root.name
		)));
	}
	// The parser is lossless by construction; this guards the byte-for-byte promise all the same.
	if dom.to_xml() != text {
		return Err(structure(format!("{name} does not re-serialise exactly")));
	}
	Ok(dom)
}

/// A new, empty problem: no variables and one page without applications.
pub(crate) fn new_problem() -> XmlDoc {
	let xml = format!(
		"{DECLARATION}<prob xmlns=\"{PROBLEM_NS}\" ver=\"1.0\" pbname=\"\"><sym></sym>{}</prob>",
		new_card(Layout::SINGLE).to_xml()
	);
	xml::parse(&xml).expect("built-in problem")
}

/// A new page without applications.
pub(crate) fn new_card(layout: Layout) -> Element {
	let mut card = Element::new("card");
	layout.write(&mut card);
	card.child_with(Element::with_text("isDummyCard", "0"))
		.child_with(Element::with_text("flag", "0"))
}

/// FNV-1a, for deterministic names.
struct Fnv(u64);

impl Fnv {
	fn new(seed: u64) -> Fnv {
		Fnv(0xcbf2_9ce4_8422_2325 ^ seed)
	}

	fn write(&mut self, data: &[u8]) {
		for &b in data {
			self.0 ^= u64::from(b);
			self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
		}
	}

	fn finish(&self) -> u64 {
		self.0
	}
}
