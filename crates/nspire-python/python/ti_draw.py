# ti_draw for Nspire Desktop: TI's drawing API on the handheld's 318x212 Python screen.
# Coordinates are mapped to pixels here (set_window); the host receives pixel operations.

_W = 318
_H = 212
_win = None
_SIZES = ('thin', 'medium', 'thick')
_STYLES = ('solid', 'dotted', 'dashed')


def _n(v):
	if isinstance(v, (int, float)) and not isinstance(v, bool):
		return v
	raise TypeError("can't convert %s to float" % type(v).__name__)


def _i(v):
	if isinstance(v, int) and not isinstance(v, bool):
		return v
	raise TypeError("can't convert %s to int" % type(v).__name__)


def _x(x):
	x = _n(x)
	if _win is not None:
		x = (x - _win[0]) * _W / (_win[1] - _win[0])
	return int(round(x))


def _y(y):
	y = _n(y)
	if _win is not None:
		y = (_win[3] - y) * _H / (_win[3] - _win[2])
	return int(round(y))


def _box(x, y, w, h):
	x1, y1, x2, y2 = _x(x), _y(y), _x(_n(x) + _n(w)), _y(_n(y) + _n(h))
	return min(x1, x2), min(y1, y2), abs(x2 - x1), abs(y2 - y1)


def _len(r):
	r = _n(r)
	if _win is not None:
		r = r * _W / (_win[1] - _win[0])
	return int(round(abs(r)))


def _points(xs, ys):
	if not isinstance(xs, (list, tuple)) or not isinstance(ys, (list, tuple)):
		raise TypeError('Arguments must be lists')
	if len(xs) != len(ys):
		raise ValueError('Lists must be the same length')
	return [_x(v) for v in xs], [_y(v) for v in ys]


def draw_line(x1, y1, x2, y2):
	_msg('d', 'line', _x(x1), _y(y1), _x(x2), _y(y2))


def draw_rect(x, y, width, height):
	_msg('d', 'rect', *_box(x, y, width, height))


def fill_rect(x, y, width, height):
	_msg('d', 'frect', *_box(x, y, width, height))


def draw_circle(x, y, radius):
	_msg('d', 'circle', _x(x), _y(y), _len(radius))


def fill_circle(x, y, radius):
	_msg('d', 'fcircle', _x(x), _y(y), _len(radius))


def draw_text(x, y, *text):
	_msg('d', 'text', _x(x), _y(y), ' '.join([str(t) for t in text]))


def draw_arc(x, y, width, height, start_angle, arc_angle):
	_msg('d', 'arc', *(_box(x, y, width, height) + (_n(start_angle), _n(arc_angle))))


def fill_arc(x, y, width, height, start_angle, arc_angle):
	_msg('d', 'farc', *(_box(x, y, width, height) + (_n(start_angle), _n(arc_angle))))


def draw_poly(x_list, y_list):
	_msg('d', 'poly', *_points(x_list, y_list))


def fill_poly(x_list, y_list):
	_msg('d', 'fpoly', *_points(x_list, y_list))


def plot_xy(x, y, shape):
	shape = _i(shape)
	if not 1 <= shape <= 13:
		raise ValueError('shape must be in range 1-13')
	_msg('d', 'plot', _x(x), _y(y), shape)


def clear(*rect):
	if not rect:
		_msg('d', 'clear')
	elif len(rect) == 4:
		_msg('d', 'clear', *_box(*rect))
	else:
		raise TypeError('function takes 0 or 4 positional arguments')


def clear_rect(x, y, width, height):
	_msg('d', 'clear', *_box(x, y, width, height))


def set_color(r, g=None, b=None):
	if g is None and b is None and isinstance(r, (tuple, list)) and len(r) == 3:
		r, g, b = r
	rgb = (_i(r), _i(g), _i(b))
	for c in rgb:
		if not 0 <= c <= 255:
			raise ValueError('Value is out of range 0 to 255')
	_msg('d', 'color', *rgb)


def set_pen(size='thin', style='solid'):
	if size not in _SIZES:
		raise ValueError('Invalid pen size')
	if style not in _STYLES:
		raise ValueError('Invalid pen style')
	_msg('d', 'pen', _SIZES.index(size), _STYLES.index(style))


def set_window(xmin, xmax, ymin, ymax):
	global _win
	xmin, xmax, ymin, ymax = _n(xmin), _n(xmax), _n(ymin), _n(ymax)
	if xmin >= xmax:
		raise ValueError('Invalid x range')
	if ymin >= ymax:
		raise ValueError('Invalid y range')
	_win = (xmin, xmax, ymin, ymax)


def get_screen_dim():
	return (_W, _H)


def use_buffer():
	_msg('d', 'buffer')


def paint_buffer():
	_msg('d', 'paint')
