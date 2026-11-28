# time for Nspire Desktop: MicroPython's time with the handheld's epoch (2000-01-01) and clock().

_t = _builtin('utime')
_EPOCH = 946684800

sleep = _t.sleep
sleep_ms = _t.sleep_ms
sleep_us = _t.sleep_us
ticks_ms = _t.ticks_ms
ticks_us = _t.ticks_us
ticks_cpu = _t.ticks_cpu
ticks_add = _t.ticks_add
ticks_diff = _t.ticks_diff
clock = _t.clock


def time():
	return _t.time() - _EPOCH


def localtime(secs=None):
	return _t.localtime() if secs is None else _t.localtime(int(secs) + _EPOCH)


def mktime(t):
	return _t.mktime(t) - _EPOCH
