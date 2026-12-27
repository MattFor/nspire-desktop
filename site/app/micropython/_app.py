# What the ti_* modules and the runner get from the page. python-worker.js is the other side.

import builtins
import io
import json
import sys
import utime

import _host

_ERRORS = {'NameError': NameError, 'ValueError': ValueError, 'TypeError': TypeError}


def _msg(*args):
	_host.msg(json.dumps(args))


def _call(*args):
	reply = json.loads(_host.call(json.dumps(args)))
	if 'error' in reply:
		raise _ERRORS.get(reply['error'], RuntimeError)(reply['message'])
	return reply['value']


class _utime:
	pass


for _k in dir(utime):
	if _k[:1] != '_':
		setattr(_utime, _k, getattr(utime, _k))
_utime.sleep = lambda s: _host.sleep(s * 1000)
_utime.sleep_ms = lambda ms: _host.sleep(ms)
_utime.sleep_us = lambda us: _host.sleep(us / 1000)
_utime.clock = lambda: utime.ticks_ms() / 1000


def _input(prompt=''):
	return _call('input', str(prompt))


builtins.input = _input
shell = {'__name__': '__main__'}


def command(kind, name, source):
	"""Runs a program or a line of the Shell. The answer is its traceback, or nothing."""
	try:
		if kind == 'exec':
			try:
				code = compile(source, '<stdin>', 'single')
			except SyntaxError:
				code = compile(source, '<stdin>', 'exec')
		else:
			code = compile(source, name + '.py', 'exec')
		if kind != 'check':
			exec(code, shell)
	except SystemExit:
		pass
	except BaseException as e:
		out = io.StringIO()
		sys.print_exception(e, out)
		return '\n'.join([line for line in out.getvalue().split('\n') if '"_app.py"' not in line and '/_app.py"' not in line])
	return ''


def names():
	return json.dumps(sorted([k for k in shell if k[:1] != '_']))
