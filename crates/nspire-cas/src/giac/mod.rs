//! The Giac backend: child process, serializer prelude, and the translation in both directions.

pub(crate) mod back;
pub(crate) mod conditions;
pub(crate) mod process;
pub(crate) mod radicals;
pub(crate) mod translate;
pub(crate) mod tree;
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;
