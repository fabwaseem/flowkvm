#!/bin/sh
# Load uinput now and apply the udev rule without a reboot (log out and in once afterwards).
modprobe uinput 2>/dev/null || true
udevadm control --reload-rules 2>/dev/null || true
udevadm trigger --name-match=uinput 2>/dev/null || true
exit 0
