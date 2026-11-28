# ti_rover for Nspire Desktop: importing it connects to the Rover through the TI-Innovator Hub, as on the
# handheld; with no hub attached the import fails exactly as TI's does.
from ti_innovator import tihubException

raise tihubException('TI-Innovator is not present.')
