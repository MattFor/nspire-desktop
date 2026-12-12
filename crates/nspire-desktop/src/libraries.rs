//! TI's libraries: the `LibPub` and `LibPriv` objects in problem 1 of the documents in the MyLib folder. Every
//! problem's engine has them as `library\name`; Tools ▸ Refresh Libraries reads the folder again.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use nspire_cas::Definition;
use nspire_doc::sym::LibraryIndex;

static OBJECTS: Mutex<Option<Vec<(String, Definition)>>> = Mutex::new(None);

/// The library folder of Preferences: `TI-Nspire/MyLib` in the user's documents by default, TI's place.
pub fn folder() -> PathBuf {
	crate::config::Config::load().library_folder()
}

/// Reads the library folder again; engines started after this have the new objects.
pub fn refresh() -> LibraryIndex {
	let index = LibraryIndex::scan(&folder());
	let defs = index
		.objects
		.iter()
		.filter_map(|o| crate::model::doc::definition_of(&o.variable).map(|d| (o.qualified_name().to_lowercase(), d)))
		.collect();
	*OBJECTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(defs);
	index
}

/// The library objects as engine definitions; the folder is read on first use.
pub fn definitions() -> Vec<(String, Definition)> {
	let known = OBJECTS.lock().unwrap_or_else(PoisonError::into_inner).clone();
	known.unwrap_or_else(|| {
		refresh();
		OBJECTS
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.clone()
			.unwrap_or_default()
	})
}
