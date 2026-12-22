// _nshost: the interpreter's only channel to Nspire Desktop.
//
// stdin  (fd 0): host -> interpreter, one Python literal per line (read by recv()).
// stderr (fd 2): interpreter -> host, one repr() line per message (written by send()).
// stdout (fd 1): raw interpreter diagnostics only; print() is routed through send() by the boot code.
//
// MIT licence, part of Nspire Desktop.

#define _GNU_SOURCE
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/time.h>

#include "py/runtime.h"
#include "py/objmodule.h"
#include "py/mphal.h"

// Runs before main(): drop every descriptor except stdio that the parent process may have leaked.
__attribute__((constructor)) static void nshost_close_inherited_fds(void) {
	#ifdef SYS_close_range
	if (syscall(SYS_close_range, 3, ~0U, 0) == 0) {
		return;
	}
	#endif
	struct rlimit lim;
	long max = (getrlimit(RLIMIT_NOFILE, &lim) == 0 && lim.rlim_cur != RLIM_INFINITY) ? (long)lim.rlim_cur : 65536;
	for (long fd = 3; fd < max && fd < 65536; fd++) {
		close((int)fd);
	}
}

// A program that loops never reads stdin again, so it would outlive an app that was killed: once in each second of
// processor time, see whether the app is still there.
static pid_t nshost_app;

static void nshost_check_app(int sig) {
	(void)sig;
	if (getppid() != nshost_app) {
		_exit(0);
	}
}

__attribute__((constructor)) static void nshost_watch_app(void) {
	nshost_app = getppid();
	struct sigaction action = {.sa_handler = nshost_check_app, .sa_flags = SA_RESTART};
	sigemptyset(&action.sa_mask);
	struct itimerval second = {.it_interval = {.tv_sec = 1}, .it_value = {.tv_sec = 1}};
	if (sigaction(SIGPROF, &action, NULL) == 0) {
		setitimer(ITIMER_PROF, &second, NULL);
	}
}

static mp_obj_t nshost_send(mp_obj_t data) {
	size_t len;
	const char *buf = mp_obj_str_get_data(data, &len);
	// One write per line where possible; EINTR never raises here, so a Break cannot cut a message in half.
	char *line = malloc(len + 1);
	if (line == NULL) {
		mp_raise_msg(&mp_type_MemoryError, MP_ERROR_TEXT("memory allocation failed"));
	}
	memcpy(line, buf, len);
	line[len] = '\n';
	size_t done = 0;
	while (done < len + 1) {
		ssize_t n = write(STDERR_FILENO, line + done, len + 1 - done);
		if (n < 0) {
			if (errno == EINTR) {
				continue;
			}
			free(line);
			exit(0);
		}
		done += (size_t)n;
	}
	free(line);
	return mp_const_none;
}
static MP_DEFINE_CONST_FUN_OBJ_1(nshost_send_obj, nshost_send);

static char *pending;
static size_t pending_len, pending_cap;

static mp_obj_t nshost_recv(void) {
	for (;;) {
		char *nl = pending_len ? memchr(pending, '\n', pending_len) : NULL;
		if (nl != NULL) {
			size_t line_len = (size_t)(nl - pending);
			mp_obj_t line = mp_obj_new_str(pending, line_len);
			pending_len -= line_len + 1;
			memmove(pending, nl + 1, pending_len);
			return line;
		}
		if (pending_cap - pending_len < 65536) {
			size_t cap = pending_cap ? pending_cap * 2 : 131072;
			char *grown = realloc(pending, cap);
			if (grown == NULL) {
				mp_raise_msg(&mp_type_MemoryError, MP_ERROR_TEXT("memory allocation failed"));
			}
			pending = grown;
			pending_cap = cap;
		}
		// SIGINT stays blocked except inside ppoll(): a Break that lands after the last bytecode check but
		// before the wait would otherwise leave its KeyboardInterrupt pending until the next line arrives.
		sigset_t intr, orig;
		sigemptyset(&intr);
		sigaddset(&intr, SIGINT);
		sigprocmask(SIG_BLOCK, &intr, &orig);
		struct pollfd pfd = {.fd = STDIN_FILENO, .events = POLLIN};
		int ready = MP_STATE_THREAD(mp_pending_exception) != MP_OBJ_NULL ? 0 : ppoll(&pfd, 1, NULL, &orig);
		int wait_errno = errno;
		sigprocmask(SIG_SETMASK, &orig, NULL);
		if (ready <= 0) {
			if (ready < 0 && wait_errno != EINTR) {
				exit(0);
			}
			// Break while waiting (input(), get_key(1)): raise the pending KeyboardInterrupt.
			mp_handle_pending(MP_HANDLE_PENDING_CALLBACKS_AND_EXCEPTIONS);
			continue;
		}
		ssize_t n = read(STDIN_FILENO, pending + pending_len, pending_cap - pending_len);
		if (n < 0 && errno == EINTR) {
			// Break while waiting (input(), get_key(1)): raise the pending KeyboardInterrupt.
			mp_handle_pending(MP_HANDLE_PENDING_CALLBACKS_AND_EXCEPTIONS);
			continue;
		}
		if (n <= 0) {
			// The host closed the channel: the session is over.
			exit(0);
		}
		pending_len += (size_t)n;
	}
}
static MP_DEFINE_CONST_FUN_OBJ_0(nshost_recv_obj, nshost_recv);

static mp_obj_t nshost_new_module(mp_obj_t name) {
	return mp_obj_new_module(mp_obj_str_get_qstr(name));
}
static MP_DEFINE_CONST_FUN_OBJ_1(nshost_new_module_obj, nshost_new_module);

static mp_obj_t nshost_format_exc(mp_obj_t exc) {
	vstr_t vstr;
	mp_print_t print;
	vstr_init_print(&vstr, 64, &print);
	mp_obj_print_exception(&print, exc);
	return mp_obj_new_str_from_vstr(&vstr);
}
static MP_DEFINE_CONST_FUN_OBJ_1(nshost_format_exc_obj, nshost_format_exc);

static mp_obj_t nshost_take(void);
static MP_DEFINE_CONST_FUN_OBJ_0(nshost_take_obj, nshost_take);

// Fixed (user code cannot add to it) but not const: take() cuts it to its first two entries.
static mp_rom_map_elem_t nshost_globals_table[] = {
	{ MP_ROM_QSTR(MP_QSTR___name__), MP_ROM_QSTR(MP_QSTR__nshost) },
	{ MP_ROM_QSTR(MP_QSTR_take), MP_ROM_PTR(&nshost_take_obj) },
	{ MP_ROM_QSTR(MP_QSTR_send), MP_ROM_PTR(&nshost_send_obj) },
	{ MP_ROM_QSTR(MP_QSTR_recv), MP_ROM_PTR(&nshost_recv_obj) },
	{ MP_ROM_QSTR(MP_QSTR_new_module), MP_ROM_PTR(&nshost_new_module_obj) },
	{ MP_ROM_QSTR(MP_QSTR_format_exc), MP_ROM_PTR(&nshost_format_exc_obj) },
};
static mp_obj_dict_t nshost_globals = {
	.base = { &mp_type_dict },
	.map = {
		.all_keys_are_qstrs = 1,
		.is_fixed = 1,
		.is_ordered = 1,
		.used = MP_ARRAY_SIZE(nshost_globals_table),
		.alloc = MP_ARRAY_SIZE(nshost_globals_table),
		.table = (mp_map_elem_t *)nshost_globals_table,
	},
};

extern bool mp_fun_globals_off;

// send, recv, new_module and format_exc, once, for the bootstrap. After that the module holds only take, which
// raises, and functions lose __globals__: user code can still import `_nshost` (a built-in), but it cannot write on
// the protocol pipe or read the host's lines. An app from before take() never calls it and keeps the old names.
static mp_obj_t nshost_take(void) {
	if (nshost_globals.map.alloc == 2) {
		mp_raise_msg(&mp_type_RuntimeError, MP_ERROR_TEXT("already taken"));
	}
	mp_obj_t fns[] = {
		MP_OBJ_FROM_PTR(&nshost_send_obj),
		MP_OBJ_FROM_PTR(&nshost_recv_obj),
		MP_OBJ_FROM_PTR(&nshost_new_module_obj),
		MP_OBJ_FROM_PTR(&nshost_format_exc_obj),
	};
	for (size_t i = 2; i < MP_ARRAY_SIZE(nshost_globals_table); i++) {
		nshost_globals.map.table[i].value = mp_const_none;
	}
	// alloc too: the attribute lookup cache and dict iteration go by alloc.
	nshost_globals.map.used = nshost_globals.map.alloc = 2;
	mp_fun_globals_off = true;
	return mp_obj_new_tuple(MP_ARRAY_SIZE(fns), fns);
}

const mp_obj_module_t nshost_module = {
	.base = { &mp_type_module },
	.globals = (mp_obj_dict_t *)&nshost_globals,
};

MP_REGISTER_MODULE(MP_QSTR__nshost, nshost_module);
