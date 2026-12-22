//! TI's libraries: the `LibPub` and `LibPriv` objects in problem 1 of the documents in the MyLib folder. Every
//! problem's engine has them as `library\name`; Tools ▸ Refresh Libraries reads the folder again.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use nspire_doc::sym::{LibraryIndex, LibraryObject};

static OBJECTS: Mutex<Option<Vec<LibraryObject>>> = Mutex::new(None);

/// The library folder of Preferences: `TI-Nspire/MyLib` in the user's documents by default, TI's place.
pub fn folder() -> PathBuf {
	crate::config::Config::load().library_folder()
}

/// Reads the library folder again; engines started after this have the new objects.
pub fn refresh() -> LibraryIndex {
	let index = LibraryIndex::scan(&folder());
	*OBJECTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(index.objects.clone());
	index
}

/// The library objects; the folder is read on first use.
pub fn objects() -> Vec<LibraryObject> {
	let known = OBJECTS.lock().unwrap_or_else(PoisonError::into_inner).clone();
	known.unwrap_or_else(|| refresh().objects)
}

/// The library objects as engine definitions.
pub fn definitions() -> Vec<nspire_cas::Variable> {
	objects()
		.iter()
		.filter_map(|o| {
			let name = nspire_math::name_key(&o.qualified_name());
			crate::model::doc::definition_of(&o.variable).map(|d| (name, d, o.variable.access(), false))
		})
		.collect()
}
