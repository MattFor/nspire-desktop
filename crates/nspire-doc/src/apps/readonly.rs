//! Read-only view of Vernier DataQuest, whose XML is only partly decoded (spec section 7.10): enough for a
//! preview and for the dependency graph. Its XML is never rewritten, so it survives every edit unchanged.

use crate::xml::{Element, Ns};

/// Vernier DataQuest (`TI.vstAppC1W`). Its data sets are the problem's run lists ([`crate::sym::FLAG_DATAQUEST`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vernier {
	/// `vst:app type`.
	pub app_type: Option<String>,
	/// `vst:app/vst:view`: the view shown.
	pub view: Option<String>,
}

pub(super) fn all_named<'e>(e: &'e Element, local: &str, out: &mut Vec<&'e Element>) {
	for c in e.elements() {
		if c.local_name() == local {
			out.push(c);
		}
		all_named(c, local, out);
	}
}

pub(crate) fn vernier(w: &Element, ns: &Ns) -> Vernier {
	let app = ns.child(w, "app");
	Vernier {
		app_type: app.and_then(|a| a.attr("type")).map(|t| t.into_owned()),
		view: app.and_then(|a| ns.text(a, "view")),
	}
}
