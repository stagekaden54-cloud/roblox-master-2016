#!/usr/bin/env python3
"""Create include-case symlinks so Windows-era includes resolve on Linux."""

from __future__ import annotations

import os
import re
import sys


SKIP_DIRS = {
    ".git",
    "build-android",
    "android-ndk-r10e",
    "res",
    "assets",
    "NativeShell",
    "RobloxHybrid",
    "google_play_services",
}
SOURCE_EXTS = {".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".hxx", ".inl", ".mm", ".m"}
HEADER_EXTS = {".h", ".hh", ".hpp", ".hxx", ".inl"}
INCLUDE_RE = re.compile(r'^\s*#\s*include\s*[<"]([^>"]+)[>"]')


def aliases_for(name: str) -> set[str]:
    variants = {name.lower(), name.upper()}
    if name:
        variants.add(name[0].upper() + name[1:])
        variants.add(name[0].lower() + name[1:])
    variants.discard(name)
    return variants


def ensure_symlink(directory: str, source: str, alias: str) -> bool:
    dest = os.path.join(directory, alias)
    if alias == source or os.path.lexists(dest):
        return False
    os.symlink(source, dest)
    return True


def iter_real_entries(root: str):
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames[:] = [
            name
            for name in dirnames
            if name not in SKIP_DIRS and not os.path.islink(os.path.join(dirpath, name))
        ]
        yield dirpath, dirnames, filenames


def create_simple_aliases(root: str) -> int:
    created = 0
    for dirpath, dirnames, filenames in iter_real_entries(root):
        for name in dirnames:
            for alias in aliases_for(name):
                if ensure_symlink(dirpath, name, alias):
                    created += 1
        for name in filenames:
            ext = os.path.splitext(name)[1].lower()
            if ext not in HEADER_EXTS:
                continue
            for alias in aliases_for(name):
                if ensure_symlink(dirpath, name, alias):
                    created += 1
    return created


def index_suffixes(root: str) -> dict[str, str]:
    index: dict[str, str] = {}
    for dirpath, dirnames, filenames in iter_real_entries(root):
        for name in list(dirnames) + filenames:
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, root).replace("\\", "/")
            parts = rel.split("/")
            for i in range(len(parts)):
                suffix = "/".join(parts[i:]).lower()
                index.setdefault(suffix, full)
    return index


def ensure_include_path(actual_path: str, requested: str) -> int:
    created = 0
    actual_parts = actual_path.replace("\\", "/").split("/")
    requested_parts = requested.replace("\\", "/").split("/")
    if len(requested_parts) > len(actual_parts):
        return 0
    start = len(actual_parts) - len(requested_parts)
    current = "/".join(actual_parts[:start]) or "/"
    for actual_part, requested_part in zip(actual_parts[start:], requested_parts):
        if actual_part != requested_part:
            if ensure_symlink(current, actual_part, requested_part):
                created += 1
        current = os.path.join(current, requested_part if os.path.lexists(os.path.join(current, requested_part)) else actual_part)
    return created


def create_cmake_path_aliases(root: str) -> int:
    created = 0
    path_re = re.compile(r'(?:\.\./)+[A-Za-z0-9_./-]+|[A-Za-z0-9_.-]+/[A-Za-z0-9_./-]+')
    for dirpath, _, filenames in iter_real_entries(root):
        for name in filenames:
            if not (name == "CMakeLists.txt" or name.endswith(".cmake")):
                continue
            cmake_path = os.path.join(dirpath, name)
            try:
                text = open(cmake_path, "r", encoding="utf-8", errors="ignore").read()
            except OSError:
                continue
            for match in path_re.findall(text):
                requested = match.replace("\\", "/")
                candidate = os.path.normpath(os.path.join(dirpath, requested))
                if os.path.exists(candidate):
                    continue
                parent = os.path.dirname(candidate)
                wanted = os.path.basename(candidate)
                if not os.path.isdir(parent):
                    # Resolve parent components case-insensitively.
                    probe = root if not os.path.isabs(candidate) else os.path.abspath(os.sep)
                    resolved_parent = dirpath
                    parts = os.path.normpath(os.path.join(dirpath, os.path.dirname(requested))).split(os.sep)
                    current = "/" if candidate.startswith("/") else ""
                    ok = True
                    built = dirpath
                    for part in os.path.normpath(requested).split("/"):
                        if part in ("", "."):
                            continue
                        if part == "..":
                            built = os.path.dirname(built)
                            continue
                        entries = []
                        try:
                            entries = os.listdir(built)
                        except OSError:
                            ok = False
                            break
                        match_name = next((entry for entry in entries if entry.lower() == part.lower()), None)
                        if match_name is None:
                            ok = False
                            break
                        if match_name != part:
                            if ensure_symlink(built, match_name, part):
                                created += 1
                        built = os.path.join(built, part if os.path.lexists(os.path.join(built, part)) else match_name)
                    if not ok:
                        continue
                elif not os.path.exists(candidate):
                    try:
                        entries = os.listdir(parent)
                    except OSError:
                        continue
                    match_name = next((entry for entry in entries if entry.lower() == wanted.lower()), None)
                    if match_name and match_name != wanted:
                        if ensure_symlink(parent, match_name, wanted):
                            created += 1
    return created


def create_include_aliases(root: str) -> int:
    index = index_suffixes(root)
    created = 0
    for dirpath, _, filenames in iter_real_entries(root):
        for name in filenames:
            ext = os.path.splitext(name)[1].lower()
            if ext not in SOURCE_EXTS:
                continue
            path = os.path.join(dirpath, name)
            try:
                with open(path, "r", encoding="utf-8", errors="ignore") as handle:
                    lines = handle.readlines()
            except OSError:
                continue
            for line in lines:
                match = INCLUDE_RE.match(line)
                if not match:
                    continue
                requested = match.group(1).replace("\\", "/")
                if requested.startswith("/") or ".." in requested.split("/"):
                    continue
                actual = index.get(requested.lower())
                if not actual:
                    continue
                created += ensure_include_path(actual, requested)
    return created


def main() -> int:
    root = sys.argv[1] if len(sys.argv) > 1 else os.getcwd()
    simple = create_simple_aliases(root)
    cmake_aliases = create_cmake_path_aliases(root)
    precise = create_include_aliases(root)
    print(
        f"Created {simple} simple, {cmake_aliases} cmake, and {precise} include-driven case aliases under {root}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
