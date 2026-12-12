# Boot code of nspire-python. The host sends it as the first line on stdin; it then serves commands forever.
#
# Interpreter -> host (stderr, one repr() tuple per line):
#   ('ready',)                       boot finished
#   ('o', text)                      print() / shell echo output
#   ('d', op, *args)                 one drawing operation (ti_draw, ti_image)
#   ('h',)                           ti_system.clear_history()
#   ('c', id, op, *args)             request; the host answers ('r', id, value) or ('x', id, kind, message)
#   ('s', token)                     command started (only now may the host send Break, as SIGINT)
#   ('f', token, [global names])     command finished
#   ('e', token, kind, traceback)    command failed
# Host -> interpreter (stdin, one Python literal per line):
#   ('run', name, source, token)     run a program in the shell's globals
#   ('exec', source, token)          one Shell input
#   ('check', name, source, token)   compile a program without running it (Check Syntax)
#   ('r', id, value) / ('x', id, kind, message)   replies
# _LIB (bundled module names) is prepended by the host.
#
# User code shares this interpreter, so the runner keeps nothing it could reach: every name below is local to
# _main, and __main__'s dict, which the Shell's commands run in as on the handheld, starts empty. The token of a
# command comes in its line and stays in a local, so a program cannot end its own command early (and so lose Break).


def _main(lib_names, host):
	import sys
	import builtins

	# Locals, so a Shell name (`str = 'a'`, `def repr`) never stands in for what the runner calls.
	b = builtins
	repr, eval, exec, compile, str, len, range, sorted, type = (
		b.repr,
		b.eval,
		b.exec,
		b.compile,
		b.str,
		b.len,
		b.range,
		b.sorted,
		b.type,
	)
	BaseException, SystemExit, KeyboardInterrupt = b.BaseException, b.SystemExit, b.KeyboardInterrupt
	ImportError, RuntimeError, SyntaxError = b.ImportError, b.RuntimeError, b.SyntaxError
	# The host functions, which `_nshost.take()` gave the bootstrap once: they live only in these locals.
	send, recv, new_module, format_exc = host
	native_import = builtins.__import__
	utime = native_import('utime')
	errors = {'NameError': NameError, 'ValueError': ValueError, 'TypeError': TypeError}
	seq = [0]
	shell = globals()
	shell.clear()
	shell['__name__'] = '__main__'

	def msg(*a):
		send(repr(a))

	def call(op, *args):
		seq[0] += 1
		n = seq[0]
		send(repr(('c', n, op) + args))
		while True:
			m = eval(recv())
			if m[1] == n:
				if m[0] == 'r':
					return m[2]
				raise errors.get(m[2], RuntimeError)(m[3])
			# Otherwise a late reply to a request that a Break abandoned.

	def load(name, src, bundled):
		m = new_module(name)
		d = m.__dict__
		g = d
		if bundled:
			d['_utime'] = utime
			# A module that talks to the host runs in a dict of its own, which its functions keep as globals (they have
			# no __globals__), so user code finds no `ti_draw._msg`. Its names are copied out once, so it must not
			# change a public global later (ti_plotlib does, and needs no host).
			if '_msg' in src or '_call' in src:
				g = {'__name__': name, '_utime': utime, '_msg': msg, '_call': call}
		try:
			exec(compile(src, name + '.py', 'exec'), g)
		except BaseException:
			del sys.modules[name]
			raise
		if g is not d:
			for k in g:
				if k != '_msg' and k != '_call':
					d[k] = g[k]
		return m

	def __import__(name, globals=None, locals=None, fromlist=(), level=0):
		if level:
			return native_import(name, globals, locals, fromlist, level)
		m = sys.modules.get(name)
		if m is not None:
			return m
		if name in lib_names:
			return load(name, call('lib', name), True)
		if name != '_nshost':
			try:
				return native_import(name, globals, locals, fromlist, level)
			except ImportError:
				pass
		src = call('module', name)
		if src is None:
			raise ImportError("no module named '{}'".format(name))
		return load(name, src, False)

	def print(*args, sep=' ', end='\n', file=None):
		s = str(args[0]) if len(args) == 1 else (' ' if sep is None else sep).join([str(a) for a in args])
		end = '\n' if end is None else end
		if file is not None:
			file.write(s + end)
		elif len(s) <= 65536:
			send(repr(('o', s + end)))
		else:
			# A huge line goes in pieces: joined with end and repr'd whole, it needs two more full copies in the heap.
			for i in range(0, len(s), 65536):
				send(repr(('o', s[i : i + 65536])))
			send(repr(('o', end)))

	def input(prompt=''):
		return call('input', str(prompt))

	def __repl_print__(value):
		if value is not None:
			send(repr(('o', repr(value) + '\n')))

	builtins.__import__ = __import__
	builtins.print = print
	builtins.input = input
	builtins.__repl_print__ = __repl_print__

	checked = compile('', '<check>', 'exec')

	def compile_(m):
		if m[0] == 'run':
			return compile(m[2], m[1] + '.py', 'exec')
		if m[0] == 'check':
			compile(m[2], m[1] + '.py', 'exec')
			return checked
		try:
			return compile(m[1], '<stdin>', 'single')
		except SyntaxError:
			return compile(m[1], '<stdin>', 'exec')

	def command(m):
		if m[0] != 'run' and m[0] != 'exec' and m[0] != 'check':
			return  # a late reply to a request that a Break abandoned
		token = m[-1]
		err = None
		try:
			msg('s', token)
			exec(compile_(m), shell)
		except SystemExit:
			pass
		except BaseException as e:
			err = e
		# Exactly one terminal message per command, even if a late Break lands while it is built.
		while True:
			try:
				if err is None:
					msg('f', token, sorted([k for k in shell if type(k) is str and k[:1] != '_']))
				else:
					msg('e', token, type(err).__name__, format_exc(err))
				return
			except KeyboardInterrupt:
				pass

	msg('ready')
	while True:
		try:
			command(eval(recv()))
		except KeyboardInterrupt:
			pass


_main(_LIB, _t)
