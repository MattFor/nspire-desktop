//! Confinement of the host process, as `nspire-python`'s `sandbox.rs` does it:
//! - empty environment, working directory in a private temporary directory, pipes for stdin and stdout;
//! - Landlock on a short-lived launcher thread, so only the child inherits it: read access to the system library
//!   directories and the host binary, nothing else on the file system, no TCP, no signals or abstract sockets outside
//!   the sandbox (each where the kernel supports it), and `no_new_privs`;
//! - resource limits before any script is sent: address space, open files, no new processes, no file writes, no core
//!   dumps; and processor time, renewed for each request, so that a script which loops ends soon after the app.
//!
//! ponytail: a copy of nspire-python's spawn; move both into one shared crate when a third runner needs it.

use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use landlock::{
	ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
	path_beneath_rules,
};
use rlimit::Resource;

/// Address space beside the Lua heap: code, libc, stack, protocol buffers.
const ADDRESS_SPACE_HEADROOM: u64 = 256 << 20;
const MAX_OPEN_FILES: u64 = 8;
const READABLE: [&str; 5] = ["/usr", "/lib", "/lib64", "/lib32", "/etc/ld.so.cache"];

/// What confinement the host got (it depends on the kernel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SandboxReport {
	/// Landlock enforced every restriction (`Some(false)`: an older ABI, file rules only; `None`: not available).
	pub landlock: Option<bool>,
	/// Every resource limit was applied.
	pub rlimits: bool,
}

pub(crate) struct Spawned {
	pub child: Child,
	pub dir: tempfile::TempDir,
	pub report: SandboxReport,
}

/// Starts `program` confined. Nothing untrusted runs until the caller writes to its stdin.
pub(crate) fn spawn(program: &Path, heap_bytes: usize) -> io::Result<Spawned> {
	let dir = tempfile::Builder::new().prefix("nspire-lua-").tempdir()?;
	// Opened here: on the launcher thread Landlock would refuse /dev/null.
	let null = std::fs::OpenOptions::new().write(true).open("/dev/null")?;
	let mut cmd = Command::new(program);
	cmd.env_clear()
		.current_dir(dir.path())
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(null);
	let (child, landlock) = std::thread::scope(|s| {
		s.spawn(|| {
			let landlock = restrict_this_thread(program);
			cmd.spawn().map(|child| (child, landlock))
		})
		.join()
	})
	.map_err(|_| io::Error::other("sandbox launcher thread panicked"))??;
	let rlimits = limit(child.id(), heap_bytes).is_ok();
	Ok(Spawned {
		child,
		dir,
		report: SandboxReport { landlock, rlimits },
	})
}

fn restrict_this_thread(program: &Path) -> Option<bool> {
	let abi = ABI::V9;
	let read = AccessFs::from_read(abi);
	let status = Ruleset::default()
		.handle_access(AccessFs::from_all(abi))
		.and_then(|r| r.handle_access(AccessNet::from_all(abi)))
		.and_then(|r| r.scope(Scope::from_all(abi)))
		.and_then(|r| r.create())
		.and_then(|r| r.add_rules(path_beneath_rules(READABLE, read)))
		.and_then(|r| r.add_rules(path_beneath_rules([program], read)))
		.and_then(|r| r.restrict_self());
	match status.map(|s| s.ruleset) {
		Ok(RulesetStatus::FullyEnforced) => Some(true),
		Ok(RulesetStatus::PartiallyEnforced) => Some(false),
		Ok(RulesetStatus::NotEnforced) | Err(_) => None,
	}
}

/// The processor time that the host used up to now.
pub(crate) fn cpu_time(pid: u32) -> Option<Duration> {
	// Fields 14 and 15 of stat, in ticks of 1/100 s; the name before them can hold spaces.
	let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
	let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
	let mut ticks = || fields.next()?.parse::<u64>().ok();
	Some(Duration::from_millis((ticks()? + ticks()?) * 10))
}

/// Lets the host use `budget` more of processor time: only the app stops a script, and the app may be gone.
pub(crate) fn renew(pid: u32, budget: Duration) {
	if let (Some(used), Ok(pid)) = (cpu_time(pid), i32::try_from(pid)) {
		let limit = (used.as_secs() + budget.as_secs() + 2, rlimit::INFINITY);
		// Without the limit the script still runs.
		let _ = rlimit::prlimit(pid, Resource::CPU, Some(limit), None);
	}
}

fn limit(pid: u32, heap_bytes: usize) -> io::Result<()> {
	let pid = i32::try_from(pid).map_err(io::Error::other)?;
	let set = |resource, value: u64| rlimit::prlimit(pid, resource, Some((value, value)), None);
	set(Resource::AS, heap_bytes as u64 + ADDRESS_SPACE_HEADROOM)?;
	set(Resource::NOFILE, MAX_OPEN_FILES)?;
	set(Resource::NPROC, 0)?;
	set(Resource::FSIZE, 0)?;
	set(Resource::CORE, 0)
}
