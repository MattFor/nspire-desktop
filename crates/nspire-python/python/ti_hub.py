# ti_hub for Nspire Desktop: TI-Innovator Hub devices. No hub can be connected: creating a device, or using one
# of the built-in devices, raises the error TI's module raises without a hub.
from ti_innovator import tihubException


def _absent(*_args, **_kwargs):
	raise tihubException('TI-Innovator is not present.')


class _BuiltinDevice:
	def __getattr__(self, name):
		return _absent


color = _BuiltinDevice()
light = _BuiltinDevice()
sound = _BuiltinDevice()
brightness = _BuiltinDevice()

analog_in = analog_out = bb_port = button = buzzer = color_input = continuous_servo = dht = digital = _absent
hub_time = led = light_level = loudness = magnetic = moisture = motion = potentiometer = power = pump = _absent
ranger = relay = rgb = rgb_array = servo = speaker = squarewave = stepper = temperature = thermistor = _absent
vernier = vibration_motor = io = serial = _absent
onboard_brightness = onboard_color = onboard_light = onboard_sound = _absent
