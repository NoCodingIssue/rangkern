"""Load known fixture modules from the exact bytes checked against a review digest."""

import hashlib
import importlib.machinery
import importlib.util
import os
import stat
import sys


MAX_BYTES = 64 * 1024


class _VerifiedLoader(importlib.machinery.SourceFileLoader):
    def __init__(self, name, path, source):
        super().__init__(name, path)
        self._source = source

    def get_code(self, fullname):
        return self.source_to_code(self._source, self.path)


def load_fixture_module(name, path, expected):
    """Caller must supply an independently reviewed name, path and SHA-256."""
    if name in sys.modules:
        raise ValueError("module already present")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as stream:
        metadata = os.fstat(stream.fileno())
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
            raise ValueError("invalid source file")
        source = stream.read(MAX_BYTES + 1)
    if len(source) > MAX_BYTES or hashlib.sha256(source).hexdigest() != expected:
        raise ValueError("fixture source integrity")
    loader = _VerifiedLoader(name, os.fspath(path), source)
    spec = importlib.util.spec_from_file_location(name, path, loader=loader)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    try:
        loader.exec_module(module)
    except Exception:
        sys.modules.pop(name, None)
        raise
    return module
