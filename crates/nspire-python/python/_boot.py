# Boot code of nspire-python. The host sends it as the first line on stdin; it then serves commands forever.
#
# Interpreter -> host (stderr, one repr() tuple per line):
#   ('ready',)                       boot finished
#   ('o', text)                      print() / shell echo output
#   ('d', op, *args)                 one drawing operation (ti_draw, ti_image)
#   ('h',)                           ti_system.clear_history()
#   ('c', id, op, *args)             request; the host answers ('r', id, value) or ('x', id, kind, message)
#   ('s',)                           command started (only now may the host send Break, as SIGINT)
#   ('f', [global names])            command finished
#   ('e', kind, traceback)           command failed
# Host -> interpreter (stdin, one Python literal per line):
#   ('run', name, source)            run a program in the shell's globals
#   ('exec', source)                 one Shell input
#   ('check', name, source)          compile a program without running it (Check Syntax)
#   ('r', id, value) / ('x', id, kind, message)   replies
# _LIB (bundled module names) is prepended by the host.

import _nshost
import sys
import builtins

_send = _nshost.send
_recv = _nshost.recv
_import = builtins.__import__
_seq = 0
_ERRORS = {'NameError': NameError, 'ValueError': ValueError, 'TypeError': TypeError}
_g = {'__name__': '__main__'}


def _msg(*a):
	_send(repr(a))


def _call(op, *args):
	global _seq
	_seq += 1
	n = _seq
	_send(repr(('c', n, op) + args))
	while True:
		m = eval(_recv())
		if m[1] == n:
			if m[0] == 'r':
				return m[2]
			raise _ERRORS.get(m[2], RuntimeError)(m[3])
		# Otherwise a late reply to a request that a Break abandoned.


def _load(name, src, lib):
	m = _nshost.new_module(name)
	d = m.__dict__
	if lib:
		d['_call'] = _call
		d['_msg'] = _msg
		d['_builtin'] = _import
	try:
		exec(compile(src, name + '.py', 'exec'), d)
	except BaseException:
		del sys.modules[name]
		raise
	return m


def __import__(name, globals=None, locals=None, fromlist=(), level=0):
	if level:
		return _import(name, globals, locals, fromlist, level)
	m = sys.modules.get(name)
	if m is not None:
		return m
	if name in _LIB:
		return _load(name, _call('lib', name), True)
	try:
		return _import(name, globals, locals, fromlist, level)
	except ImportError:
		pass
	src = _call('module', name)
	if src is None:
		raise ImportError("no module named '{}'".format(name))
	return _load(name, src, False)


def print(*args, sep=' ', end='\n', file=None):
	s = str(args[0]) if len(args) == 1 else (' ' if sep is None else sep).join([str(a) for a in args])
	end = '\n' if end is None else end
	if file is not None:
		file.write(s + end)
	elif len(s) <= 65536:
		_send(repr(('o', s + end)))
	else:
		# A huge line goes in pieces: joined with end and repr'd whole, it needs two more full copies in the heap.
		for i in range(0, len(s), 65536):
			_send(repr(('o', s[i : i + 65536])))
		_send(repr(('o', end)))


def input(prompt=''):
	return _call('input', str(prompt))


def __repl_print__(value):
	if value is not None:
		_send(repr(('o', repr(value) + '\n')))


builtins.__import__ = __import__
builtins.print = print
builtins.input = input
builtins.__repl_print__ = __repl_print__


_CHECKED = compile('', '<check>', 'exec')


def _compile(m):
	if m[0] == 'run':
		return compile(m[2], m[1] + '.py', 'exec')
	if m[0] == 'check':
		compile(m[2], m[1] + '.py', 'exec')
		return _CHECKED
	try:
		return compile(m[1], '<stdin>', 'single')
	except SyntaxError:
		return compile(m[1], '<stdin>', 'exec')


def _command(m):
	if m[0] != 'run' and m[0] != 'exec' and m[0] != 'check':
		return  # a late reply to a request that a Break abandoned
	err = None
	try:
		_msg('s')
		exec(_compile(m), _g)
	except SystemExit:
		pass
	except BaseException as e:
		err = e
	# Exactly one terminal message per command, even if a late Break lands while it is built.
	while True:
		try:
			if err is None:
				_msg('f', sorted([k for k in _g if k[0] != '_']))
			else:
				_msg('e', type(err).__name__, _nshost.format_exc(err))
			return
		except KeyboardInterrupt:
			pass


_msg('ready')
while True:
	try:
		_command(eval(_recv()))
	except KeyboardInterrupt:
		pass
