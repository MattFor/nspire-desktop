# nspire-python

Python for Nspire Desktop. It runs TI-Nspire CX II Python programs and the Python Shell the way the handheld does,
in a sandboxed MicroPython, with TI's `ti_*` modules connected to the app: variables, keys, and a drawing canvas.

- **Interpreter.** `nspire-micropython` is our build of MicroPython 1.29.0 (MIT). It runs at TI's language level and
  has no host access. It runs as a confined child process.
- **Host protocol.** Pipes carry program runs, Shell lines, output, `input()`, variable store/recall, drawing, keys,
  Break and errors.
- **Modules.** `python/` holds our own `ti_system`, `ti_draw`, `ti_image`, `ti_plotlib`, `ti_hub`, `ti_rover`,
  `ti_innovator` and a TI-flavoured `time`. They are written from TI's guidebook and from black-box behaviour; no
  TI code is copied.
- **Rust API.** `Session` (start, run, check, exec, reply, keys, mouse, Break, stop), an event stream, and a `Canvas`
  model of the 318×212 Python screen. The GTK view renders the canvas; tests inspect it headless.
  `Session::reads_keys` tells whether the current command has called `get_key`, so the app can give Esc to the
  program instead of breaking it.

## Interpreter build

```sh
crates/nspire-python/micropython/build.sh            # -> micropython/out/nspire-micropython
crates/nspire-python/micropython/build.sh --offline  # never download
crates/nspire-python/micropython/build.sh --install /app/libexec/nspire-desktop
```

**What the script does:**

1. Fetches the pinned GitHub release tarball `v1.29.0`. It is 9.5 MB and has no submodules; none are needed. The
   tarball goes to `micropython/dl/`, or comes from `$NSPIRE_MICROPYTHON_TARBALL`.
2. Checks its SHA-256 and stops on a mismatch.
3. Extracts it to `micropython/src/` and applies `patches/*.patch`: `nspire-config.patch` (config switches),
   `no-function-globals.patch` (a switch that `_nshost.take()` sets to hide function `__globals__`),
   `lists-changed-by-comparisons.patch` (`heapq` stops with an error when a comparison changes its list) and
   `collections-changed-by-comparisons.patch` (the same for the lists, dicts and sets that a search or a comparison
   reads).
4. Builds the unix port with `make -j${JOBS:-6}`:
   - variant `micropython/nspire/`;
   - our C module `micropython/cmodules/nshost/` (`_nshost`, the interpreter's only I/O).

`build.rs` does no network access and no C build: the interpreter is a separate artifact. Its build needs
`gcc`, `make`, `curl` and `patch`, and takes about 30 s at `-j6`.

**`nspire-config.patch`** is small:

- In `ports/unix/mpconfigport.h` it wraps six hard-coded defines (`MICROPY_VFS`, `MICROPY_READER_VFS`,
  `MICROPY_VFS_POSIX`, `MICROPY_PY_SYS_EXECUTABLE`, `MICROPY_ERROR_PRINTER`, `MICROPY_PLAT_DEV_MEM`) in `#ifndef`, so
  a variant can turn them off.
- It adds `MICROPY_FLOAT_REPR_PREC`, which sets the precision of float repr (default unchanged).

**Finding the binary at run time.** `Config::interpreter` first, then `locate_interpreter`:

1. `$NSPIRE_PYTHON_INTERPRETER`;
2. `nspire-micropython` next to the running executable;
3. `../libexec/nspire-desktop/nspire-micropython` relative to it.

The tests use `micropython/out/nspire-micropython`. They fail with a hint if it has not been built.

**Packaging:**

- **crates.io.** The crate ships the variant, the patches, the C module and the script (`include` in `Cargo.toml`), not
  the binary. Whoever packages the app runs the script and installs the binary into one of the places above.
- **Flatpak.** Add the same tarball as an `archive`/`file` source with the pinned `sha256`. Then run
  `NSPIRE_MICROPYTHON_TARBALL=... build.sh --offline --install /app/libexec/nspire-desktop`.
- **Licence.** The licences of MicroPython and of the re1.5 code in it must be shipped with the binary. Their texts are
  in `LICENSE-THIRD-PARTY` at the repository root, which `./install` puts in every package. About names MicroPython.

**Upgrading MicroPython:**

1. Change `VERSION` and `SHA256` in `build.sh`, and the version and years in `LICENSE-THIRD-PARTY`.
2. Apply the patches again, and refresh their context if needed.
3. Re-check the module list below with `env -i out/nspire-micropython -c "import X"`.
4. Run the tests.

## Language level

TI's modules are compiled `.mpy` files with format version 4. That points to MicroPython 1.11 (2019), which
TI adapted. We build a current MicroPython for its fixes and set it back to that language level:

| Feature          | Decision                                                                              | Why                                                                                                   |
|------------------|---------------------------------------------------------------------------------------|-------------------------------------------------------------------------------------------------------|
| f-strings        | **Rejected** (`MICROPY_PY_FSTRINGS=0`): `SyntaxError: invalid syntax`                 | Added in MicroPython 1.17                                                                             |
| `:=`             | **Rejected** (`MICROPY_PY_ASSIGN_EXPR=0`)                                             | Added in 1.13                                                                                         |
| `async`/`await`  | **Rejected** (`MICROPY_PY_ASYNC_AWAIT=0`); the words stay valid identifiers           | Missing from TI's keyword list (guidebook p.47)                                                       |
| float repr       | **16 significant digits**: `0.1+0.2` prints `0.3`, `1.234567890123457e+17`            | 1.11 printed `%.16g`; current MicroPython prints the shortest round-trip repr (`0.30000000000000004`) |
| numbers          | Double floats, arbitrary-precision ints, complex                                      | As on the CX II                                                                                       |
| `str[::-1]`      | `NotImplementedError` (MicroPython never supported a str slice step)                  | Same code base as TI                                                                                  |
| `input`, `print` | Python functions in the boot code that talk to the host; `print(..., file=obj)` works | The Shell owns the screen                                                                             |

**Modules.** Built in: `math`, `cmath`, `random`, `time` (wrapped, see below), `sys`, `gc`, `array`,
`collections`, `re`, `heapq`, `binascii`, `errno`, `hashlib` (`sha256`), `micropython` and `builtins`. Bundled (Python,
in `python/`): the `ti_*` modules and `time`. Removed: `os`, `io`, `open`, `execfile`, `vfs`, `json`, `struct`,
`select`, `socket`, `ssl`, `ffi`, `termios`, `_thread`, `machine`, `uctypes` (TI has it as `ctypes`), `marshal`,
`platform`, `deflate`, `framebuf`, `asyncio`, `btree`, `websocket`, `cryptolib`, `help()`, and the native emitters
(`@micropython.native`, `viper`).

- `re`, `heapq`, `binascii`, `errno` and `hashlib` have the functions that TI 6.3 lists, and `re.sub`. They compute
  only: they open nothing. A comparison that changes the list which `sort` or `heapq` works on raises `ValueError`.
- `ctypes` stays out: it reads and writes any address of the process.

- `sys` keeps `argv`, `byteorder`, `exc_info`, `exit`, `implementation`, `maxsize`, `modules`, `path` (always
  `['']`), `platform`, `print_exception`, `version` and `version_info`. It has no std streams, `executable` or
  `atexit`.
- `time`:
  - MicroPython's unix module, with TI's epoch of 2000-01-01 for `time()`, `localtime(secs)` and `mktime()`;
  - `clock()`, `sleep*()` and `ticks_*()` unchanged;
  - `localtime()` uses the host time zone: `TZ` is passed through, and `/etc/localtime` is readable.

**`import` order:**

1. modules already loaded;
2. the bundled modules;
3. built-in C modules;
4. the document's modules (`Config::modules`: other programs and PyLib sources).

So `from mylib import *` works and a document's `math.py` cannot shadow `math`, as on the handheld.

## Sandbox

A `.tns` from another person must never run commands or touch files. Three layers enforce this. Each one is tested.

**1. The interpreter has no way out.** These are build-time guarantees:

- No filesystem code at all: VFS and VfsPosix are off, there is no file reader for `import` or `execfile`, and no
  `os`, `io`, `open` or `vfs`.
- `import` only finds built-in modules (`MICROPY_ENABLE_EXTERNAL_IMPORT=0`). Bundled and document modules are sent
  as source over the protocol and compiled in memory. `sys.path` does nothing.
- No `.mpy` or `marshal` loading, no native or viper code, no `ffi`, sockets, threads, `termios`, `select`, `machine`
  or `uctypes`. So there is no raw memory access and no syscalls.
- No `sys.stdin`/`stdout`/`stderr`. The only I/O is `send`/`recv` on fds 2 and 0, which the bootstrap takes once
  with `_nshost.take()`, and `print` goes through `send`.
- At start, before `main`, `_nshost` closes every inherited descriptor above 2 (`close_range`).

**2. The process is confined.** This is done from Rust, without `unsafe` (`src/sandbox.rs`):

- **Environment.** It is empty except `TZ`. The working directory is a fresh private temp dir, removed with the
  session. stdin/stdout/stderr are pipes.
- **Landlock.** It is applied on a short-lived launcher thread (`restrict_self` is per-thread), so only the child
  inherits it:
  - read/execute on `/usr`, `/bin` (Alpine does not merge it into `/usr`), `/nix/store` (Nix keeps the loader and
    libraries there), `/lib*`, `/etc/ld.so.cache`, `/etc/localtime` and the interpreter binary;
  - on musl also read on `/dev/random`: MicroPython seeds `random` from it, as it calls `getrandom()` on glibc only;
  - no other filesystem access, no writes anywhere;
  - no TCP bind or connect (ABI 4+);
  - no abstract-unix-socket or signal reach outside the sandbox (ABI 6+);
  - pathname unix sockets denied (ABI 9);
  - `no_new_privs`.
  - It is best-effort: `Session::sandbox` reports `Full`, `Partial` or `Unavailable`, and a missing Landlock does
    not stop Python.
- **rlimits** (`prlimit` on the child, applied before any program is sent):
  - address space = heap + 256 MiB;
  - 8 open files;
  - 0 processes (no fork);
  - 0-byte file size (no file writes);
  - no core dumps.

**3. Runaway programs.**

- **Memory.** The GC heap is fixed (`Limits::heap_bytes`, default 4 MiB). Running out raises an ordinary
  `MemoryError`, as on the handheld, and the Shell survives once the memory is no longer referenced.
- **Recursion.** Deep recursion raises `RuntimeError: maximum recursion depth exceeded`.
- **Break** (`Session::interrupt`):
  - It sends SIGINT, which becomes `KeyboardInterrupt` at the next bytecode or inside a blocking `sleep`, `input`
    or `get_key(1)`. The Shell state survives.
  - The host sends it only after the interpreter has reported that the command started. A Break can therefore never
    land in the runner's own code.
  - A program that swallows `KeyboardInterrupt`, or is stuck in one long C operation (e.g. `3 ** 10**6`), is killed
    after `Limits::break_grace` (default 1 s). The app then gets `Error(KeyboardInterrupt)` and
    `Exited(Interrupted)`, and starts a new session.
- **No CPU limit.** TI has none either: infinite loops are ended with Break.

**Forging messages.** Protocol lines are `repr()` tuples, so no printed text can span or forge a line, and `print`
never reaches stderr. The runner keeps nothing that user code can reach:

- The boot code's names are locals of one function. `__main__` is the Shell's own namespace, as on the handheld.
  Functions have no `__globals__`, as in TI's Python **[TI: no such qstr in phoenix.dll]**.
- The builtins the runner calls (`repr`, `eval`, `exec`, `str`, `sorted`, the exception classes) are locals too. A
  Shell variable named `str` or `sorted` used to stand in for them and end the interpreter; a Shell `def repr` saw
  each command's token.
- The import hook refuses `_nshost`. The bundled modules get `_call`, `_msg` and `utime`, not the raw import. A
  module that uses `_call` or `_msg` runs in a dict of its own, so only its functions reach them: `ti_draw._msg`
  does not exist.
- `del builtins.__import__` gives back MicroPython's own import, and `_nshost` is a built-in module. But
  `_nshost.take()` gave `send`, `recv`, `new_module` and `format_exc` to the bootstrap once; after that the module
  holds only `take`, which raises, and functions lose `__globals__`. An app with this bootstrap needs an interpreter
  with `take`; an older app never calls it and runs as before.

**The host treats every line as hostile.**

- Lines over 8 MiB are dropped unread, nesting is capped at 64, and a crash report keeps 64 KiB.
- `s`, `f` and `e` carry the command's token, a random number in the command's line. A program that forges them
  can neither end its own command early (which would turn Break off) nor list names.
- The stdin pipe is non-blocking. A child that does not read for 3 s is killed, so neither the app's thread nor
  the pump can block on it.
- Drawing comes in batches of at most 1024 operations. Non-finite arc angles are refused.
- The app bounds the rest: the drawing screen is flattened past 4096 shapes or 16 MiB, the Shell keeps the last
  MiB of text, and a stored or passed int has at most 10 000 digits.

**Not done.** There is no seccomp filter. The child cannot be filtered without code between fork and exec (no
`unsafe`), and the launcher thread needs `clone`/`execve` itself. The build and Landlock already cover the threats.

## Protocol

**Interpreter → host:** one line on stderr per message, `repr()` of a tuple, parsed by `src/protocol.rs`:

| Message                         | Meaning                                                                                                              |
|---------------------------------|----------------------------------------------------------------------------------------------------------------------|
| `('ready',)`                    | boot done                                                                                                            |
| `('s', token)`                  | command started                                                                                                      |
| `('o', text)`                   | output                                                                                                               |
| `('d', op, *args)`              | one drawing operation, in pixels (`set_window` is resolved in Python)                                                |
| `('h',)`                        | `clear_history()`                                                                                                    |
| `('c', id, op, *args)`          | a request: `input`, `recall`, `recall_list`, `store`, `store_list`, `eval`, `key`, `mouse`, `image`, `lib`, `module` |
| `('f', token, [globals])`       | command finished                                                                                                     |
| `('e', token, kind, traceback)` | command failed                                                                                                       |

**Host → interpreter:** one line on stdin per message, a Python literal read with `eval`:

- `("run", name, source, token)`;
- `("exec", source, token)`;
- `("check", name, source, token)`: compile only (Check Syntax), then `('f', …)` or the `SyntaxError`;
- `("r", id, value)` / `("x", id, kind, message)`.

Replies carry the request id, and late replies (after a Break) are dropped.

**Answered inside the session:** `lib`, `module`, `image`, `key` (a queue fed by `Session::press_key`;
`get_key(1)` waits) and `mouse`. The others become `Event::Request` for the app, because the document's variable
table is the source of truth.

**Ordering.** Consecutive drawing operations that are already queued arrive as one `Event::Draw`, up to 1024.
Order relative to output and requests is kept.

**Error reporting.** Tracebacks drop the runner's own frames and the bundled modules' frames, as TI's C modules
never appear. `ProgramError::line` is the innermost line in the program, or the Shell input, for _Go to Line_.

## Modules

| Module         | Notes                                                                                                                                                                                                                                                                                                                                                        |
|----------------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `ti_system`    | `recall_value`, `store_value`, `recall_list`, `store_list` and `eval_function` go to the app (numbers and lists only, TI's messages: `Variable must be a number` / `Variable must be a list`). `get_key([wait])`, `get_mouse()`, `get_platform()` (`"dt"`), `clear_history()`, `get_time_ms()`, `clock()`, `wait(seconds)`, `escape()`, `sys_color(r, g, b)` |
| `ti_draw`      | Every documented function. Screen 318×212, top-left origin. `set_window` gives a y-up mapping. `set_color(r,g,b)` or a tuple. `set_pen("thin"/"medium"/"thick", "solid"/"dotted"/"dashed")`. `use_buffer`/`paint_buffer`                                                                                                                                     |
| `ti_image`     | `new_image(w,h,(r,g,b))`, `load_image(name or n)` from `Config::images`, `copy_image`. Methods `get_pixel`, `set_pixel`, `show_image`; attributes `w`, `h`, `name`. Error texts follow TI's module                                                                                                                                                           |
| `ti_plotlib`   | Pure Python over `ti_draw`, as TI's is: `window`, `auto_window`, `cls`, `grid`, `axes`, `labels`, `title`, `show_plot`, `use_buffer`, `color`, `scatter`, `plot`, `line`, `lin_reg` (sets `m`, `b`), `pen`, `text_at`. Properties `xmin`…`ymax`, `m`, `b`                                                                                                    |
| `ti_hub`       | Importable. The built-in `color`, `light`, `sound` and `brightness` devices, and every device constructor, raise `tihubException: TI-Innovator is not present.`                                                                                                                                                                                              |
| `ti_rover`     | `import` raises `tihubException: Hub not connected`, as TI's does without a hub                                                                                                                                                                                                                                                                              |
| `ti_innovator` | `tihubException`                                                                                                                                                                                                                                                                                                                                             |

**Canvas** (`Canvas`, `src/canvas.rs`):

- `DrawOp` in, `Shape`s (op plus colour plus pen) out.
- Defaults: black, thin, solid, on a white background. A partial `clear` paints a white rectangle.
- `use_buffer` draws off-screen until `paint_buffer`.
- `is_used()` tells the UI to show the drawing screen.

## Tests

`cargo test -p nspire-python`, after building the interpreter:

- unit tests: codec, canvas, Landlock/rlimit confinement with `cat`/`sh`, interpreter process (fds, environ, cwd,
  `NoNewPrivs`, limits), traceback cleaning;
- `tests/sandbox.rs`: escape attempts and runaway programs;
- `tests/language.rs`: what TI accepts and rejects;
- `tests/modules.rs`: every `ti_*` function, including the guidebook samples;
- `tests/protocol.rs`: ordering, batching, 1 MB and 20 000-line output, binary-safe text both ways, crash, start
  failures, API misuse, Break with a pending request, hostile lines, forged messages, and a fake child (a bash
  script) that floods, stalls or dies in the middle of a line.

**Not tested against TI.** The TI oracle (`docs/editor-design.md` §9.2) does not save the Python Shell's output in
the `.tns`. Golden runs would need clipboard or screenshot capture, so they are not part of this suite yet (see open
issues).

## Open issues

These need TI hardware or the oracle to confirm:

- The MicroPython generation (1.11) is inferred from the `.mpy` version. Still to check:
  - f-strings and `:=` rejected;
  - 16-digit float repr;
  - `sys.platform` / `sys.implementation` (ours say `linux` / `micropython`).
- The heap size of the CX II.
- `ti_draw` is a C module on TI, so its error texts for bad arguments are guesses (MicroPython's own
  `can't convert … to int` style). `ti_image` and `ti_plotlib` texts come from TI's modules.
- What `draw_text`'s y anchors to (we document the baseline); arc angle direction.
- In `ti_plotlib`: the exact layout of `axes("on"/"window")`, `labels`, the grid colour, mark sizes, and the text
  width (7 px per character is assumed for alignment).
- Which exception classes `ti_system` raises for a missing variable: the app chooses through `HostErrorKind`.
