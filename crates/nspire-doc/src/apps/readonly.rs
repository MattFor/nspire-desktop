//! Helpers shared by the application readers.

use crate::xml::Element;

pub(super) fn all_named<'e>(e: &'e Element, local: &str, out: &mut Vec<&'e Element>) {
	for c in e.elements() {
		if c.local_name() == local {
			out.push(c);
		}
		all_named(c, local, out);
	}
}
