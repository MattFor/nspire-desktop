# ti_image for Nspire Desktop: images from the document (Notes/Graphs) and new ones, RGB per pixel.

_MAX = 2048


def _rgb(c):
	if not isinstance(c, tuple) or len(c) != 3:
		raise TypeError('rgb must be a tuple of three elements')
	for v in c:
		if not isinstance(v, int) or isinstance(v, bool):
			raise TypeError('rgb elements must be integers')
		if not 0 <= v <= 255:
			raise ValueError('rgb elements must be in range 0-255')
	return c


class ti_image:
	def __init__(self, w, h, name, px):
		self.w = w
		self.h = h
		self.name = name
		self._px = px

	def _at(self, x, y):
		if not isinstance(x, int) or not isinstance(y, int) or isinstance(x, bool) or isinstance(y, bool):
			raise TypeError('x and y must be integers')
		if not (0 <= x < self.w and 0 <= y < self.h):
			raise ValueError('Invalid value for x or y')
		return (y * self.w + x) * 3

	def get_pixel(self, x, y):
		i = self._at(x, y)
		p = self._px
		return (p[i], p[i + 1], p[i + 2])

	def set_pixel(self, x, y, color):
		i = self._at(x, y)
		r, g, b = _rgb(color)
		p = self._px
		p[i] = r
		p[i + 1] = g
		p[i + 2] = b

	def show_image(self, x, y):
		if not isinstance(x, int) or not isinstance(y, int) or isinstance(x, bool) or isinstance(y, bool):
			raise TypeError('Arguments must be integers')
		_msg('d', 'image', x, y, self.w, self.h, bytes(self._px).hex())


def new_image(width, height, color=(255, 255, 255)):
	if not isinstance(width, int) or not isinstance(height, int) or isinstance(width, bool) or isinstance(height, bool):
		raise TypeError('width and height must be integers')
	if not isinstance(color, tuple) or len(color) != 3:
		raise TypeError('rgb must be an (r,g,b) tuple')
	_rgb(color)
	if not (0 < width <= _MAX and 0 < height <= _MAX):
		raise ValueError('Invalid value for width or height')
	return ti_image(width, height, 'Generated Image', bytearray(bytes(color) * (width * height)))


def load_image(name):
	if isinstance(name, bool) or not (isinstance(name, str) or (isinstance(name, int) and name > 0)):
		raise TypeError('Argument must be a positive integer or a string')
	found = _call('image', name)
	if found is None:
		raise ValueError('Image not found')
	return ti_image(found[1], found[2], found[0], bytearray(bytes.fromhex(found[3])))


def copy_image(image):
	if not isinstance(image, ti_image):
		raise TypeError('Argument must be an image')
	return ti_image(image.w, image.h, image.name, bytearray(image._px))
