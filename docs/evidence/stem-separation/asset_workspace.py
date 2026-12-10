"""Validate the local trees used by the stem asset tools."""

import os
import stat
import sys
from pathlib import Path

DEFAULT_ROOT = Path.home() / ".cache/autolight/stem-eval"


def checked_directory(path):
    """Create a private directory or reuse one maintained by the current user."""
    path = Path(os.path.abspath(path.expanduser()))
    # macOS exposes its system temporary directories under both paths.
    if sys.platform == "darwin" and path.parts[1:2] in (("tmp",), ("var",)):
        path = Path("/private").joinpath(*path.parts[1:])

    owner = os.geteuid()
    for directory in (*reversed(path.parents), path):
        try:
            info = directory.lstat()
        except FileNotFoundError:
            directory.mkdir(mode=0o700, exist_ok=True)
            info = directory.lstat()
        # A trusted sticky parent (such as /tmp) protects the owned child
        # against renames by other users. The workspace itself must be private to writes.
        is_parent = directory != path
        writable = info.st_mode & 0o022
        sticky_parent = is_parent and info.st_mode & stat.S_ISVTX
        owners = (0, owner) if is_parent else (owner,)
        if (
            not stat.S_ISDIR(info.st_mode)
            or info.st_uid not in owners
            or (writable and not sticky_parent)
        ):
            raise ValueError(f"Use a directory protected from other users' writes: {directory}")
    return path


def check_tree(path):
    """Reject links, special files and entries that other users could modify."""
    try:
        info = path.lstat()
    except FileNotFoundError:
        return
    mode = info.st_mode
    if info.st_uid != os.geteuid() or mode & 0o022:
        raise ValueError(f"Use an asset tree protected from other users' writes: {path}")
    if stat.S_ISDIR(mode):
        for child in path.iterdir():
            check_tree(child)
    elif not stat.S_ISREG(mode) or info.st_nlink != 1:
        raise ValueError(f"Expected a directory or a regular file without hard links: {path}")


def checked_workspace(root, *trees):
    root = checked_directory(root)
    for tree in trees:
        check_tree(root / tree)
    return root
