#!/usr/bin/env python3
"""Create case-variant symlinks so Windows-era includes resolve on Linux."""

from __future__ import annotations

import os
import sys


SKIP_DIRS = {".git", "build-android", "android-ndk-r10e"}


def aliases_for(name: str) -> set[str]:
    variants = {name.lower(), name.upper()}
    if name:
        variants.add(name[0].upper() + name[1:])
        variants.add(name[0].lower() + name[1:])
    variants.discard(name)
    return variants


def ensure_alias(directory: str, source: str, alias: str) -> None:
    dest = os.path.join(directory, alias)
    if os.path.lexists(dest):
        return
    os.symlink(source, dest)


def walk(root: str) -> int:
    created = 0
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames[:] = [name for name in dirnames if name not in SKIP_DIRS and not os.path.islink(os.path.join(dirpath, name))]
        for name in list(dirnames) + filenames:
            for alias in aliases_for(name):
                dest = os.path.join(dirpath, alias)
                if os.path.lexists(dest):
                    continue
                os.symlink(name, dest)
                created += 1
    return created


def main() -> int:
    root = sys.argv[1] if len(sys.argv) > 1 else os.getcwd()
    created = walk(root)
    print(f"Created {created} case-alias symlinks under {root}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
