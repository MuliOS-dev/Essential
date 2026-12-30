#!/usr/bin/env python3
"""Small QMP client for VM test screenshots, keyboard input and shutdown."""

import json
import socket
import sys
import time


def read_message(stream):
    line = stream.readline()
    if not line:
        raise RuntimeError("QMP connection closed")
    return json.loads(line.decode("utf-8"))


def send(stream, payload):
    stream.write((json.dumps(payload) + "\n").encode("utf-8"))
    stream.flush()


def char_keys(char):
    if char.isascii() and char.islower():
        return [char]
    if char.isdigit():
        return [char]
    if char.isascii() and char.isupper():
        return ["shift", char.lower()]
    symbols = {
        " ": ["spc"],
        "-": ["minus"],
        "=": ["equal"],
        ".": ["dot"],
        ",": ["comma"],
        "/": ["slash"],
        ";": ["semicolon"],
        "'": ["apostrophe"],
        "[": ["bracket_left"],
        "]": ["bracket_right"],
        "\\": ["backslash"],
        "_": ["shift", "minus"],
        ":": ["shift", "semicolon"],
        "\"": ["shift", "apostrophe"],
        "!": ["shift", "1"],
        "@": ["shift", "2"],
        "#": ["shift", "3"],
        "$": ["shift", "4"],
        "%": ["shift", "5"],
        "^": ["shift", "6"],
        "&": ["shift", "7"],
        "*": ["shift", "8"],
        "(": ["shift", "9"],
        ")": ["shift", "0"],
    }
    if char in symbols:
        return symbols[char]
    raise ValueError(f"unsupported character: {char!r}")


def send_key(stream, keys, hold_ms=20):
    send(
        stream,
        {
            "execute": "send-key",
            "arguments": {"keys": [{"type": "qcode", "data": key} for key in keys], "hold-time": hold_ms},
        },
    )
    response = read_message(stream)
    if "error" in response:
        raise RuntimeError(f"QMP send-key failed: {response}")


def send_events(stream, events):
    send(stream, {"execute": "input-send-event", "arguments": {"events": events}})
    response = read_message(stream)
    if "error" in response:
        raise RuntimeError(f"QMP input-send-event failed: {response}")


def abs_event(axis, value, width=1280, height=800):
    limit = width if axis == "x" else height
    scaled = max(0, min(32767, round(value * 32767 / limit)))
    return {"type": "abs", "data": {"axis": axis, "value": scaled}}


def btn_event(button, down):
    return {"type": "btn", "data": {"button": button, "down": down}}


def main():
    if len(sys.argv) < 3:
        print(
            "usage: qmp.py SOCKET screendump FILE | quit | key KEY | type TEXT | "
            "move X Y | click X Y | drag X1 Y1 X2 Y2 [STEPS]",
            file=sys.stderr,
        )
        return 2

    socket_path = sys.argv[1]
    command = sys.argv[2]
    connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    connection.connect(socket_path)
    stream = connection.makefile("rwb")
    read_message(stream)  # greeting
    send(stream, {"execute": "qmp_capabilities"})
    read_message(stream)

    if command == "screendump":
        if len(sys.argv) != 4:
            print("screendump needs a file name", file=sys.stderr)
            return 2
        send(
            stream,
            {
                "execute": "screendump",
                "arguments": {"filename": sys.argv[3]},
            },
        )
        response = read_message(stream)
        print(json.dumps(response))
        return 0 if "error" not in response else 1

    if command == "key":
        if len(sys.argv) != 4:
            print("key needs a key name", file=sys.stderr)
            return 2
        send_key(stream, sys.argv[3].split(","))
        return 0

    if command == "type":
        if len(sys.argv) != 4:
            print("type needs text", file=sys.stderr)
            return 2
        for char in sys.argv[3]:
            send_key(stream, char_keys(char))
            time.sleep(0.04)
        return 0

    if command == "move":
        if len(sys.argv) != 5:
            print("move needs X Y", file=sys.stderr)
            return 2
        x, y = float(sys.argv[3]), float(sys.argv[4])
        send_events(stream, [abs_event("x", x), abs_event("y", y)])
        return 0

    if command == "click":
        if len(sys.argv) != 5:
            print("click needs X Y", file=sys.stderr)
            return 2
        x, y = float(sys.argv[3]), float(sys.argv[4])
        send_events(stream, [abs_event("x", x), abs_event("y", y)])
        time.sleep(0.1)
        send_events(stream, [btn_event("left", True)])
        time.sleep(0.08)
        send_events(stream, [btn_event("left", False)])
        return 0

    if command == "drag":
        if len(sys.argv) not in (7, 8):
            print("drag needs X1 Y1 X2 Y2 [STEPS]", file=sys.stderr)
            return 2
        x1, y1, x2, y2 = (float(value) for value in sys.argv[3:7])
        steps = int(sys.argv[7]) if len(sys.argv) == 8 else 20
        send_events(stream, [abs_event("x", x1), abs_event("y", y1)])
        time.sleep(0.15)
        send_events(stream, [btn_event("left", True)])
        time.sleep(0.08)
        for step in range(1, steps + 1):
            ratio = step / steps
            x = x1 + (x2 - x1) * ratio
            y = y1 + (y2 - y1) * ratio
            send_events(stream, [abs_event("x", x), abs_event("y", y)])
            time.sleep(0.02)
        time.sleep(0.1)
        send_events(stream, [btn_event("left", False)])
        return 0

    if command == "quit":
        try:
            send(stream, {"execute": "quit"})
        except (BrokenPipeError, ConnectionResetError):
            pass
        return 0

    print(f"unknown command: {command}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
