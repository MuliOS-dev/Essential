#!/usr/bin/env python3
"""Small QMP client for VM test screenshots and graceful shutdown."""

import json
import socket
import sys


def read_message(stream):
    line = stream.readline()
    if not line:
        raise RuntimeError("QMP connection closed")
    return json.loads(line.decode("utf-8"))


def send(stream, payload):
    stream.write((json.dumps(payload) + "\n").encode("utf-8"))
    stream.flush()


def main():
    if len(sys.argv) < 3:
        print("usage: qmp.py SOCKET screendump FILE | quit", file=sys.stderr)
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
