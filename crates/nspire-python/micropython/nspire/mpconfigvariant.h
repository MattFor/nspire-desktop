// Nspire Desktop's MicroPython: the unix port cut down to the TI-Nspire CX II language level, with no host access.
// Every switch here is explained in crates/nspire-python/README.md ("Interpreter build").

#define MICROPY_CONFIG_ROM_LEVEL (MICROPY_CONFIG_ROM_LEVEL_EXTRA_FEATURES)

// Numbers as on the handheld: doubles and arbitrary-precision ints.
#define MICROPY_FLOAT_IMPL (MICROPY_FLOAT_IMPL_DOUBLE)
#define MICROPY_LONGINT_IMPL (MICROPY_LONGINT_IMPL_MPZ)
#define MICROPY_FLOAT_USE_NATIVE_FLT16 (0)
// MicroPython 1.11 (TI's generation) printed floats with 16 significant digits: 0.1+0.2 shows 0.3.
#define MICROPY_FLOAT_REPR_PREC (16)

// Language level of MicroPython 1.11: no f-strings, no :=, no async/await (absent from TI's keyword list).
#define MICROPY_PY_FSTRINGS (0)
#define MICROPY_PY_ASSIGN_EXPR (0)
#define MICROPY_PY_ASYNC_AWAIT (0)

// No host access: no filesystem, no file reader for import/execfile, no os/io/vfs, no std streams.
#define MICROPY_VFS (0)
#define MICROPY_VFS_POSIX (0)
#define MICROPY_READER_VFS (0)
#define MICROPY_VFS_ROM (0)
#define MICROPY_ENABLE_EXTERNAL_IMPORT (0)
#define MICROPY_PERSISTENT_CODE_LOAD (0)
#define MICROPY_PY_OS (0)
#define MICROPY_PY_IO (0)
#define MICROPY_PY_VFS (0)
#define MICROPY_PY_BUILTINS_EXECFILE (0)
#define MICROPY_PY_BUILTINS_INPUT (0)
#define MICROPY_PY_BUILTINS_HELP (0)
#define MICROPY_PY_SYS_STDFILES (0)
#define MICROPY_PY_SYS_STDIO_BUFFER (0)
#define MICROPY_PY_SYS_EXECUTABLE (0)
#define MICROPY_PY_SYS_ATEXIT (0)
#define MICROPY_PY_SYS_EXC_INFO (1)
#define MICROPY_PLAT_DEV_MEM (0)
#define MICROPY_PY_SYS_PATH_DEFAULT ""

// No native code: viper/native emitters would give raw memory access.
#define MICROPY_EMIT_X64 (0)
#define MICROPY_EMIT_X86 (0)
#define MICROPY_EMIT_THUMB (0)
#define MICROPY_EMIT_ARM (0)
#define MICROPY_EMIT_RV32 (0)
#define MICROPY_EMIT_INLINE_THUMB (0)
#define MICROPY_PERSISTENT_CODE_LOAD_NATIVE (0)

// TI's own small modules that only compute: re, heapq, binascii, errno and hashlib with sha256. Not TI's ctypes: it
// reads and writes any address.
#define MICROPY_PY_RE (1)
#define MICROPY_PY_BINASCII (1)
#define MICROPY_PY_HASHLIB (1)
#define MICROPY_PY_HASHLIB_MD5 (0)
#define MICROPY_PY_HASHLIB_SHA1 (0)
#define MICROPY_PY_HASHLIB_SHA256 (1)
#define MICROPY_PY_HEAPQ (1)
#define MICROPY_PY_ERRNO (1)

// Built-in modules that TI does not have.
#define MICROPY_PY_JSON (0)
#define MICROPY_PY_STRUCT (0)
#define MICROPY_PY_SELECT (0)
#define MICROPY_PY_UCTYPES (0)
#define MICROPY_PY_DEFLATE (0)
#define MICROPY_PY_FRAMEBUF (0)
#define MICROPY_PY_PLATFORM (0)
#define MICROPY_PY_ASYNCIO (0)
#define MICROPY_PY_MACHINE (0)
#define MICROPY_PY_WEBSOCKET (0)
#define MICROPY_PY_CRYPTOLIB (0)
#define MICROPY_PY_MICROPYTHON_RINGIO (0)

// time: the unix module (ticks, sleep, localtime); python/time.py wraps it with TI's epoch and clock().
#define MICROPY_PY_TIME (1)
#define MICROPY_PY_TIME_TIME_TIME_NS (1)
#define MICROPY_PY_TIME_CUSTOM_SLEEP (1)
#define MICROPY_PY_TIME_INCLUDEFILE "ports/unix/modtime.c"
#define MICROPY_PY_RANDOM_SEED_INIT_FUNC (mp_random_seed_init())

// Break (SIGINT) is delivered at the next bytecode boundary, never from inside the signal handler,
// so it cannot tear a half-written protocol line.
#define MICROPY_ASYNC_KBD_INTR (0)

// Interpreter diagnostics go to stdout (shown as output), keeping stderr for the host protocol only.
#define MICROPY_ERROR_PRINTER (&mp_plat_print)
#define MICROPY_WARNINGS (0)

// main.c reads mp_verbose_flag unconditionally; -v is never passed, so nothing is printed.
#define MICROPY_DEBUG_PRINTERS (1)
#define MICROPY_ERROR_REPORTING (MICROPY_ERROR_REPORTING_DETAILED)
#define MICROPY_ENABLE_EMERGENCY_EXCEPTION_BUF (1)
#define MICROPY_EMERGENCY_EXCEPTION_BUF_SIZE (256)
#define MICROPY_PY_GC_COLLECT_RETVAL (1)
#define MICROPY_OPT_COMPUTED_GOTO (1)
