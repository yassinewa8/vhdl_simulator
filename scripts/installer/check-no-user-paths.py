"""Stops with an error if any of the given files contains a path from this
computer's user folder, which would show the packager's user name.

    python check-no-user-paths.py FILE...
"""

import sys
from pathlib import Path

name = Path.home().name.lower().encode()
for file in sys.argv[1:]:
    contents = Path(file).read_bytes().lower()
    if b"users\\" + name in contents or b"users/" + name in contents:
        sys.exit(f"{file} contains paths from your user folder")
