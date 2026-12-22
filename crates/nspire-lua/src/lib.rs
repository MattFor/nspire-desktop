//! Lua for Nspire Desktop: runs TI-Nspire Lua scripts (Lua 5.1) in a confined child process, `nspire-lua-host`,
//! with TI's API. See `docs/editor-design.md` 7.9.1.
//!
//! The host has only `string`, `table`, `math`, `coroutine` and the safe part of the base library: no `io`, `os`,
//! `debug`, `dofile`, `loadfile` or `string.dump`; `load`/`loadstring` take text only, and `require` knows these
//! libraries and TI's modules only, never a file. It runs under Landlock and resource limits, and [`Session::request`] kills it when a request takes longer than its budget.

#[cfg(not(target_os = "linux"))]
compile_error!("nspire-lua confines the host with Linux facilities (Landlock, prlimit)");

#[doc(hidden)]
pub mod host;
mod physics;
pub mod protocol;
mod sandbox;
mod scope;
mod session;
pub mod syntax;
mod value;

use std::path::PathBuf;

pub use protocol::DrawOp;
pub use sandbox::SandboxReport;
pub use session::{Breaker, Event, Reply, Request, RunError, Session, Start, Step};

/// File name of the host binary.
pub const HOST_NAME: &str = "nspire-lua-host";

/// Finds `nspire-lua-host`: `$NSPIRE_LUA_HOST`, then next to the running executable, then
/// `../libexec/nspire-desktop/` relative to it.
pub fn locate_host() -> Option<PathBuf> {
	if let Some(path) = std::env::var_os("NSPIRE_LUA_HOST") {
		return Some(PathBuf::from(path)).filter(|p| p.is_file());
	}
	let exe = std::env::current_exe().ok()?;
	let dir = exe.parent()?;
	[
		dir.join(HOST_NAME),
		dir.join("../libexec/nspire-desktop").join(HOST_NAME),
	]
	.into_iter()
	.find(|p| p.is_file())
}
