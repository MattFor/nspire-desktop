//! Confinement of the interpreter process, applied from the Rust side without `unsafe`.
//!
//! The interpreter build itself has no host access (README "Sandbox"); this is defence in depth:
//! - empty environment (only `TZ` is passed on, for `time.localtime`), working directory in a private temporary
//!   directory, stdin/stdout/stderr as pipes; the interpreter closes every other inherited descriptor at start;
//! - Landlock, applied on a short-lived launcher thread so that only the child inherits it: read/execute access to
//!   `/usr`, `/bin`, `/nix/store`, the system library directories and the interpreter binary (on musl also
//!   `/dev/random`, the seed of `random`), nothing else on the filesystem, no TCP bind or connect, no abstract
//!   unix sockets or signals outside the sandbox (each where the kernel supports it), and `no_new_privs`;
//! - resource limits on the child (`prlimit`) before any untrusted code is sent: address space, open files,
//!   no new processes, no file writes, no core dumps.

use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use landlock::{
	ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
	path_beneath_rules,
};
use rlimit::Resource;

/// Address space allowed on top of the GC heap: code, libc, stacks and the protocol buffers.
const ADDRESS_SPACE_HEADROOM: u64 = 256 << 20;
const MAX_OPEN_FILES: u64 = 8;
const READABLE: [&str; 8] = [
	"/usr",
	// Alpine keeps /bin apart from /usr, so a script interpreter's `#!/bin/bash` is outside /usr there.
	"/bin",
	// On Nix the interpreter's loader and libraries live here, as /usr holds them elsewhere.
	"/nix/store",
	"/lib",
	"/lib64",
	"/lib32",
	"/etc/ld.so.cache",
	"/etc/localtime",
];
// MicroPython calls getrandom() on glibc only; on musl it seeds `random` from /dev/random.
const SEED: &[&str] = if cfg!(target_env = "musl") {
	&["/dev/random"]
} else {
	&[]
};

/// What confinement a session's interpreter actually got (it depends on the kernel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SandboxReport {
	/// Landlock filesystem/network/scope restrictions.
	pub landlock: LandlockStatus,
	/// Whether every resource limit was applied.
	pub rlimits: bool,
}

/// Landlock enforcement, as reported by the kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LandlockStatus {
	/// Every requested restriction is enforced.
	Full,
	/// The kernel supports an older Landlock ABI: filesystem rules hold, newer rights (network, scopes) may not.
	Partial,
	/// Landlock is not available; the interpreter build and the resource limits still apply.
	Unavailable,
}

pub(crate) struct Spawned {
	pub child: Child,
	pub dir: tempfile::TempDir,
	pub report: SandboxReport,
}

/// Starts `program` confined. Nothing untrusted runs until the caller writes to its stdin.
pub(crate) fn spawn(program: &Path, args: &[String], heap_bytes: usize) -> io::Result<Spawned> {
	let dir = tempfile::Builder::new().prefix("nspire-python-").tempdir()?;
	let mut cmd = Command::new(program);
	cmd.args(args)
		.env_clear()
		.current_dir(dir.path())
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	if let Some(tz) = std::env::var_os("TZ") {
		cmd.env("TZ", tz);
	}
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

fn restrict_this_thread(program: &Path) -> LandlockStatus {
	let abi = ABI::V9;
	let read = AccessFs::from_read(abi);
	let status = Ruleset::default()
		.handle_access(AccessFs::from_all(abi))
		.and_then(|r| r.handle_access(AccessNet::from_all(abi)))
		.and_then(|r| r.scope(Scope::from_all(abi)))
		.and_then(|r| r.create())
		.and_then(|r| r.add_rules(path_beneath_rules(READABLE, read)))
		.and_then(|r| r.add_rules(path_beneath_rules(SEED, read)))
		.and_then(|r| r.add_rules(path_beneath_rules([program], read)))
		.and_then(|r| r.restrict_self());
	match status.map(|s| s.ruleset) {
		Ok(RulesetStatus::FullyEnforced) => LandlockStatus::Full,
		Ok(RulesetStatus::PartiallyEnforced) => LandlockStatus::Partial,
		Ok(RulesetStatus::NotEnforced) | Err(_) => LandlockStatus::Unavailable,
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

#[cfg(test)]
mod tests {
	use std::io::Read;

	use super::*;

	fn run(program: &str, args: &[&str]) -> (Spawned, String, String) {
		use std::io::Write;
		let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
		let mut s = spawn(Path::new(program), &args, 1 << 20).unwrap();
		// Scripts start with `read`: the limits are in place once spawn() has returned.
		// A program that does not read stdin (cat with file arguments) may exit first.
		if let Err(e) = s.child.stdin.take().unwrap().write_all(b"go\n") {
			assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
		}
		let (mut out, mut err) = (String::new(), String::new());
		s.child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
		s.child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
		s.child.wait().unwrap();
		(s, out, err)
	}

	#[test]
	fn landlock_denies_files_outside_the_system_directories() {
		let secret = tempfile::NamedTempFile::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
		std::fs::write(secret.path(), "secret").unwrap();
		let (s, out, err) = run(
			"/bin/cat",
			&[secret.path().to_str().unwrap(), "/etc/passwd", "/proc/self/status"],
		);
		// An older kernel ABI (CI runners) reports Partial; the filesystem rules hold either way.
		assert_ne!(
			s.report.landlock,
			LandlockStatus::Unavailable,
			"this kernel supports Landlock"
		);
		assert!(out.is_empty(), "read through the sandbox: {out}");
		assert_eq!(err.matches("Permission denied").count(), 3, "{err}");
	}

	#[test]
	fn child_gets_empty_environment_private_cwd_and_limits() {
		let (s, out, err) = run("/bin/sh", &["-c", "read x; export -p; pwd; ulimit -n; ulimit -f"]);
		assert!(s.report.rlimits);
		let exported: Vec<&str> = out.lines().filter(|l| l.starts_with("export ")).collect();
		assert!(
			exported
				.iter()
				.all(|l| ["PWD", "OLDPWD", "TZ", "SHLVL"].iter().any(|v| l.contains(v))),
			"{out}"
		);
		assert!(out.lines().any(|l| Path::new(l) == s.dir.path()), "{out}{err}");
		assert!(out.ends_with("8\n0\n"), "{out}");
	}

	#[test]
	fn child_cannot_spawn_processes() {
		let (_, out, err) = run("/bin/sh", &["-c", "read x; /bin/true && echo spawned"]);
		assert!(!out.contains("spawned"), "{out}{err}");
	}
}
