#!/usr/bin/env python3
"""Writes the output that os/tests/ports.rs expects of kilo, from the same
sources built with gcc, on a terminal of 24 rows and 80 columns:

    python3 os/tests/ports/expect.py

It writes kilo.out, what kilo drew, and kilo.saved, the file it saved. Look
at the changes before keeping them. zforth.out comes from zForth the same way:
`zforth -q core.zf < zforth.zf`, without its first line.
"""

import fcntl
import os
import pty
import re
import select
import struct
import subprocess
import sys
import tempfile
import termios
from pathlib import Path

HERE = Path(__file__).parent
KILO = HERE / "../../ports/kilo/kilo.c"


def keys(text):
    """The keys that a part stands for."""
    escapes = {"e": "\x1b", "r": "\r", "t": "\t", "\\": "\\"}
    return re.sub(
        r"\\(?:x(..)|(.))",
        lambda m: chr(int(m[1], 16)) if m[1] else escapes[m[2]],
        text,
    ).encode()


def parts():
    for line in (HERE / "kilo.keys").read_text().splitlines():
        if not line.startswith("#"):
            marker, typed = line.split("\t")
            yield keys(marker), keys(typed)


def frames(output):
    """What each screen changes in the one before, without the messages,
    which go away with time. `frames` in ports.rs does the same."""
    text, before = "", []
    for frame in output.split("\x1b[?25l")[1:]:
        *rows, last = frame.split("\r\n")
        # The cursor is put in its place after the message.
        show = last.index("\x1b[?25h")
        rows.append(last[last.rindex("\x1b[", 0, show) : show])
        text += "--\n"
        for i, row in enumerate(rows):
            if i >= len(before) or before[i] != row:
                text += f"{i + 1}: " + row.replace("\x1b", "^[") + "\n"
        before = rows
    return text


def main():
    with tempfile.TemporaryDirectory() as work:
        kilo = Path(work) / "kilo"
        subprocess.run(["gcc", "-o", kilo, KILO], check=True)
        (Path(work) / "t.c").write_bytes((HERE / "kilo.c").read_bytes())
        pid, terminal = pty.fork()
        if pid == 0:
            size = struct.pack("HHHH", 24, 80, 0, 0)
            fcntl.ioctl(0, termios.TIOCSWINSZ, size)
            os.chdir(work)
            os.execv(kilo, ["kilo", "t.c"])
        output, since = b"", 0

        def more():
            nonlocal output
            if not select.select([terminal], [], [], 10)[0]:
                sys.exit(f"nothing more after {output[-300:]!r}")
            try:
                octets = os.read(terminal, 65536)
            except OSError:  # the program ended
                return False
            output += octets
            return bool(octets)

        for marker, typed in parts():
            while marker not in output[since:]:
                if not more():
                    sys.exit(f"kilo ended before {marker!r}")
            since = len(output)
            os.write(terminal, typed)
        while more():
            pass
        if os.waitpid(pid, 0)[1] != 0:
            sys.exit("kilo failed")
        (HERE / "kilo.out").write_text(frames(output.decode()))
        (HERE / "kilo.saved").write_bytes((Path(work) / "t.c").read_bytes())


main()
