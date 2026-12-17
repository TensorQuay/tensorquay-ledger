"""Open a connection to a PostgreSQL on this machine as a role, and print the server's first answer.

    python3 first_answer.py PORT ROLE

It prints 10 when the server asks the role to prove who it is (a password exchange), 0 when it lets the role in
with no password, and "refused" for anything else. It sends no password and signs in to nothing.
"""
import socket
import struct
import sys

port, role = int(sys.argv[1]), sys.argv[2].encode()
link = socket.create_connection(("127.0.0.1", port), timeout=5)
body = struct.pack("!I", 196608) + b"user\0" + role + b"\0database\0postgres\0\0"
link.sendall(struct.pack("!I", len(body) + 4) + body)
kind = link.recv(1)
length = struct.unpack("!I", link.recv(4))[0]
rest = link.recv(length - 4)
link.close()
print(struct.unpack("!I", rest[:4])[0] if kind == b"R" else "refused")
