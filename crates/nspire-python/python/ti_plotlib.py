# ti_plotlib for Nspire Desktop: TI's plotting API, written in Python on top of ti_draw (as TI's own is).
# Our implementation of the documented behaviour; layout details (text rows, marks, grid colour) are ours.

import ti_draw as _d

xmin = -10.0
xmax = 10.0
ymin = -6.67
ymax = 6.67
xscl = 1.0
yscl = 1.0
m = 0.0
b = 0.0

_W, _H = _d.get_screen_dim()
_ROWS = 12
_ROW_H = _H / _ROWS
_CHAR_W = 7
_color = (0, 0, 0)
_pen = ('thin', 'solid')
_GRID = (192, 192, 192)
_STYLES = ('solid', 'dotted', 'dashed')
_SIZES = ('thin', 'medium', 'thick')


def _num(*args):
	for v in args:
		if not isinstance(v, (int, float)) or isinstance(v, bool):
			raise TypeError('Argument must be a number')


def _int(*args):
	for v in args:
		if not isinstance(v, int) or isinstance(v, bool):
			raise TypeError('Argument must be an integer')


def _str(*args):
	for v in args:
		if not isinstance(v, str):
			raise TypeError('Argument must be a string')


def _lists(xs, ys, message):
	if not isinstance(xs, list) or not isinstance(ys, list):
		raise TypeError(message)
	if len(xs) != len(ys):
		raise ValueError('Lists must be the same length.')
	if len(xs) < 2:
		raise ValueError('Lists must have > 1 element.')
	for v in xs + ys:
		_num(v)


def _px(x):
	return (x - xmin) * _W / (xmax - xmin)


def _py(y):
	return (ymax - y) * _H / (ymax - ymin)


def _with(color, pen, fn):
	_d.set_color(color)
	_d.set_pen(*pen)
	fn()
	_d.set_color(_color)
	_d.set_pen(*_pen)


def _row(row):
	_int(row)
	if not 1 <= row <= _ROWS:
		raise ValueError('Invalid row.')
	return row


def _text(row, text, align, clear):
	text = str(text)
	top = (row - 1) * _ROW_H
	width = len(text) * _CHAR_W
	if align == 'left':
		x = 2
	elif align == 'center':
		x = (_W - width) / 2
	elif align == 'right':
		x = _W - width - 2
	else:
		raise ValueError('Invalid arguments')
	if clear:
		_with((255, 255, 255), _pen, lambda: _d.fill_rect(0, top, _W, _ROW_H))
	_d.draw_text(x, top + _ROW_H - 3, text)


def window(xmin_, xmax_, ymin_, ymax_):
	global xmin, xmax, ymin, ymax
	_num(xmin_, xmax_, ymin_, ymax_)
	if xmin_ >= xmax_:
		raise ValueError('Invalid x range')
	if ymin_ >= ymax_:
		raise ValueError('Invalid y range')
	xmin, xmax, ymin, ymax = float(xmin_), float(xmax_), float(ymin_), float(ymax_)


def auto_window(x_list, y_list):
	_lists(x_list, y_list, 'Method requires 2 list arguments.')
	lo, hi = min(x_list), max(x_list)
	if lo == hi:
		raise ValueError('Invalid x list for autoscale')
	ylo, yhi = min(y_list), max(y_list)
	if ylo == yhi:
		raise ValueError('Invalid y list for autoscale')
	dx, dy = 0.1 * (hi - lo), 0.1 * (yhi - ylo)
	window(lo - dx, hi + dx, ylo - dy, yhi + dy)


def cls():
	_d.clear()


def grid(x_scale=1, y_scale=1, style='dotted'):
	global xscl, yscl
	_num(x_scale, y_scale)
	_str(style)
	if style not in _STYLES:
		raise ValueError('Invalid grid line style')
	if x_scale <= 0 or y_scale <= 0 or (xmax - xmin) / x_scale > _W or (ymax - ymin) / y_scale > _H:
		raise ValueError('Invalid grid scale value.')
	xscl, yscl = float(x_scale), float(y_scale)

	def lines():
		k = int(xmin // x_scale)
		while k * x_scale <= xmax:
			if k * x_scale >= xmin:
				_d.draw_line(_px(k * x_scale), 0, _px(k * x_scale), _H)
			k += 1
		k = int(ymin // y_scale)
		while k * y_scale <= ymax:
			if k * y_scale >= ymin:
				_d.draw_line(0, _py(k * y_scale), _W, _py(k * y_scale))
			k += 1

	_with(_GRID, ('thin', style), lines)


def axes(mode='axes'):
	_str(mode)
	if mode not in ('off', 'on', 'axes', 'window'):
		raise ValueError('Invalid arguments')
	if mode == 'off':
		return

	def draw():
		ox = _px(min(max(0.0, xmin), xmax))
		oy = _py(min(max(0.0, ymin), ymax))
		_d.draw_line(0, oy, _W, oy)
		_d.draw_line(ox, 0, ox, _H)
		if mode == 'on':
			k = int(xmin // xscl)
			while k * xscl <= xmax:
				_d.draw_line(_px(k * xscl), oy - 2, _px(k * xscl), oy + 2)
				k += 1
			k = int(ymin // yscl)
			while k * yscl <= ymax:
				_d.draw_line(ox - 2, _py(k * yscl), ox + 2, _py(k * yscl))
				k += 1
		elif mode == 'window':
			_d.draw_text(2, oy - 3, '{0:.2f}'.format(xmin))
			hi = '{0:.2f}'.format(xmax)
			_d.draw_text(_W - len(hi) * _CHAR_W - 2, oy - 3, hi)
			_d.draw_text(ox + 3, _ROW_H - 3, '{0:.2f}'.format(ymax))
			_d.draw_text(ox + 3, _H - 3, '{0:.2f}'.format(ymin))

	_with(_color, ('thin', 'solid'), draw)


def labels(x_label, y_label, x_row=12, y_row=2):
	_row(x_row)
	_row(y_row)
	_text(x_row, x_label, 'right', False)
	_text(y_row, y_label, 'left', False)


def title(text):
	_text(1, text, 'center', True)


def text_at(row, text, align='left'):
	_text(_row(row), text, align, True)


def color(r, g, b):
	global _color
	_int(r, g, b)
	for v in (r, g, b):
		if not 0 <= v <= 255:
			raise ValueError('Value is out of range 0 to 255')
	_color = (r, g, b)
	_d.set_color(_color)


def pen(size='thin', style='solid'):
	global _pen
	if size not in _SIZES:
		raise ValueError('Invalid pen size')
	if style not in _STYLES:
		raise ValueError('Invalid pen style')
	_pen = (size, style)
	_d.set_pen(size, style)


def _mark(x, y, mark):
	px, py = _px(x), _py(y)
	if mark == 'o':
		_d.fill_circle(px, py, 2)
	elif mark == '+':
		_d.draw_line(px - 3, py, px + 3, py)
		_d.draw_line(px, py - 3, px, py + 3)
	elif mark == 'x':
		_d.draw_line(px - 3, py - 3, px + 3, py + 3)
		_d.draw_line(px - 3, py + 3, px + 3, py - 3)
	elif mark == '.':
		_d.fill_rect(px, py, 1, 1)
	else:
		raise ValueError('Invalid argument')


def scatter(x_list, y_list, mark='o'):
	_lists(x_list, y_list, 'Method requires 2 list arguments.')
	for i in range(len(x_list)):
		_mark(x_list[i], y_list[i], mark)


def plot(x, y, mark='o'):
	if isinstance(x, list) and isinstance(y, list):
		_lists(x, y, 'Arguments must be 2 lists or 2 numbers')
		for i in range(1, len(x)):
			_d.draw_line(_px(x[i - 1]), _py(y[i - 1]), _px(x[i]), _py(y[i]))
	elif isinstance(x, (int, float)) and isinstance(y, (int, float)):
		_mark(x, y, mark)
	else:
		raise TypeError('Arguments must be 2 lists or 2 numbers')


def line(x1, y1, x2, y2, mode=''):
	_num(x1, y1, x2, y2)
	_str(mode)
	if mode not in ('', 'default', 'arrow'):
		raise ValueError('Invalid argument')
	ax, ay, bx, by = _px(x1), _py(y1), _px(x2), _py(y2)
	_d.draw_line(ax, ay, bx, by)
	if mode == 'arrow':
		dx, dy = bx - ax, by - ay
		n = (dx * dx + dy * dy) ** 0.5
		if n > 0:
			ux, uy = dx / n, dy / n
			for s in (1, -1):
				# 8 px barbs at about 30 degrees to the shaft.
				_d.draw_line(bx, by, bx - 8 * (0.866 * ux - s * 0.5 * uy), by - 8 * (0.866 * uy + s * 0.5 * ux))


def lin_reg(x_list, y_list, display='center', row=11):
	global m, b
	_lists(x_list, y_list, 'Method requires 2 list arguments.')
	_row(row)
	n = len(x_list)
	sx, sy = sum(x_list), sum(y_list)
	sxx = sum([v * v for v in x_list])
	sxy = sum([x_list[i] * y_list[i] for i in range(n)])
	d = n * sxx - sx * sx
	if d == 0:
		raise ValueError('Invalid x list for autoscale')
	m = (n * sxy - sx * sy) / d
	b = (sy - m * sx) / n
	_d.draw_line(_px(xmin), _py(m * xmin + b), _px(xmax), _py(m * xmax + b))
	text = 'y={0:2.1f}x'.format(m) + ('+{0:2.1f}' if b >= 0 else '{0:2.1f}').format(b)
	_text(row, text, display, False)


def use_buffer():
	_d.use_buffer()


def show_plot():
	_d.paint_buffer()
