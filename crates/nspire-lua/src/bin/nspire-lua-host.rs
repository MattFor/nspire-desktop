//! The confined Lua host that `nspire_lua::Session` starts; not for direct use.

fn main() -> std::process::ExitCode {
	nspire_lua::host::run()
}
