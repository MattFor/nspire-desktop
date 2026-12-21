# ti_system for Nspire Desktop: data sharing with the document's variables, keys, mouse and time.
# The document's variable table (in the app) is the source of truth; every call is a host round trip.

_time = _utime


def _name(name):
	if not isinstance(name, str):
		raise TypeError('Variable name must be a string')
	return name


def _number(v):
	return isinstance(v, (int, float)) and not isinstance(v, bool)


def recall_value(name):
	return _call('recall', _name(name))


def store_value(name, value):
	if not _number(value):
		raise TypeError('Variable must be a number')
	_call('store', _name(name), value)


def recall_list(name):
	return _call('recall_list', _name(name))


def store_list(name, values):
	if not isinstance(values, (list, tuple)) or not all(_number(v) for v in values):
		raise TypeError('Variable must be a list')
	_call('store_list', _name(name), list(values))


def eval_function(name, value):
	if not _number(value):
		raise TypeError('Argument must be a number')
	return _call('eval', _name(name), value)


def get_platform():
	return 'dt'


def get_key(wait=0):
	return _call('key', bool(wait))


def get_mouse():
	return tuple(_call('mouse'))


def clear_history():
	_msg('h')


def get_time_ms():
	return _time.time_ns() // 1000000


# Not in TI's menus, but in its module.
def clock():
	return _time.ticks_ms() / 1000


def wait(seconds):
	_time.sleep_ms(int(seconds * 1000))


def escape():
	return get_key() == 'esc'


def sys_color(red, green, blue):
	import ti_draw

	ti_draw.set_color(red, green, blue)
