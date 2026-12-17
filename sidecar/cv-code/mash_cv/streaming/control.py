"""scrcpy 2.7 touch wire format and execution of Rust-scheduled events.

This module has no CV or gesture policy. A request contains a complete single
contact cycle in video coordinates, with offsets from the gesture start.
Protocol: Genymobile/scrcpy, tag v2.7, app/src/control_msg.c.
"""

import socket
import struct
import time

from mash_cv.streaming.gesture import validate_events


def touch_packet(action: int, x: int, y: int, width: int, height: int) -> bytes:
    # type, action, pointer id, x/y, video width/height, pressure, buttons.
    # A nonnegative pointer id represents a finger (not scrcpy's mouse id -1).
    return struct.pack(
        ">BBQiiHHHII", 2, action, 0, x, y, width, height,
        0 if action == 1 else 0xFFFF, 0, 0,
    )


class ScrcpyControl:
    def __init__(self, sock: socket.socket):
        self._sock = sock
        self._pressed = None
        self._failed = False

    def send(self, events: list, width: int, height: int) -> None:
        validate_events(events, width, height)  # Validate everything before DOWN.
        if self._failed:
            raise RuntimeError("scrcpy control connection failed; restart the stream")
        deadline = time.monotonic()
        previous_ms = 0
        try:
            for event in events:
                deadline += (event["atMs"] - previous_ms) / 1000
                remaining = deadline - time.monotonic()
                if remaining > 0:
                    time.sleep(remaining)
                point = (event["x"], event["y"], width, height)
                # Record before writing: a failing sendall may have sent DOWN.
                if event["action"] != 1:
                    self._pressed = point
                self._sock.sendall(touch_packet(event["action"], *point))
                if event["action"] == 1:
                    self._pressed = None
                # scrcpy timestamps events on receipt. Never burst overdue
                # MOVE events or shorten the stationary tail after a host
                # scheduling stall / slow write; let the gesture run longer.
                deadline = max(deadline, time.monotonic())
                previous_ms = event["atMs"]
        except Exception:
            self._failed = True
            raise
        finally:
            self.release()

    def release(self) -> None:
        if self._pressed is not None:
            try:
                self._sock.sendall(touch_packet(1, *self._pressed))
            except OSError:
                pass
            self._pressed = None

    def close(self) -> None:
        self.release()
        self._failed = True
        try:
            self._sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self._sock.close()
