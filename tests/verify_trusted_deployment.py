"""Independent disposable consent, source and Monterey peer probes. No UI approval."""

import ctypes as C
import hashlib
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
from time import perf_counter_ns
from types import ModuleType

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sdk/python"))
from application_transport import read_bootstrap
from fixture_imports import load_fixture_module
from session_consent import PendingConsent


def rejection(action):
    try:
        action()
    except (OSError, ValueError):
        return
    raise AssertionError("invalid source was accepted")


def bootstrap_bench():
    samples = []
    data = b'{"fixture":true}'
    key = b"b" * 32
    for _ in range(100):
        read, write = os.pipe()
        with os.fdopen(write, "wb") as sender:
            sender.write(key + struct.pack(">I", len(data)) + data)
        with os.fdopen(read, "rb") as reader:
            start_ns = perf_counter_ns()
            assert read_bootstrap(reader) == (key, data)
            samples.append(perf_counter_ns() - start_ns)
    samples.sort()
    print(f"Ready pipe bootstrap read/close median/p95 {samples[49]/1000:.3f}/{samples[94]/1000:.3f} µs")


def state_checks():
    events = []

    def start():
        events.append("start")
        return lambda: events.append("stop")

    def close():
        events.append("close")

    consent = PendingConsent(start, close)
    assert consent.state == "pending" and not events and not consent.revoke()
    assert consent.reject() and consent.state == "rejected" and events == ["close"]
    assert not consent.approve() and not consent.revoke()

    events.clear()
    consent = PendingConsent(start, close)
    assert consent.approve() and not consent.approve() and not consent.reject()
    assert consent.revoke() and consent.state == "revoked" and not consent.revoke()
    assert events == ["start", "stop", "close"]

    events.clear()
    expired = PendingConsent(start, close, decision_seconds=0)
    assert not expired.approve() and expired.state == "approval_expired" and events == ["close"]
    failed = PendingConsent(lambda: (_ for _ in ()).throw(ValueError()), close)
    assert not failed.approve() and failed.state == "failed"

    def percentile(values, fraction):
        return sorted(values)[int(len(values) * fraction) - 1] / 1000

    approvals, revocations = [], []
    for _ in range(200):
        session = PendingConsent(lambda: lambda: None, lambda: None)
        start_ns = perf_counter_ns()
        assert session.approve()
        approvals.append(perf_counter_ns() - start_ns)
        start_ns = perf_counter_ns()
        assert session.revoke()
        revocations.append(perf_counter_ns() - start_ns)
    for label, values in (("approval", approvals), ("revocation", revocations)):
        print(f"Synthetic {label} state transition median/p95 {percentile(values, .5):.3f}/"
              f"{percentile(values, .95):.3f} µs")


def source_checks(root):
    names = ("af_deployment_test_dep", "af_deployment_test_connector")
    dep, connector = (root / f"{name}.py" for name in names)
    dep_bytes = b"STATUS = 'reviewed'\n"
    connector_bytes = f"from {names[0]} import STATUS\nRESULT = STATUS\n".encode()
    dep.write_bytes(dep_bytes)
    connector.write_bytes(connector_bytes)
    dep_pin = hashlib.sha256(dep_bytes).hexdigest()
    connector_pin = hashlib.sha256(connector_bytes).hexdigest()
    try:
        for name, path, pin in ((names[0], dep, dep_pin), (names[1], connector, connector_pin)):
            original = path.read_bytes()
            path.write_bytes(b"raise AssertionError('substituted code must not execute')\n")
            rejection(lambda: load_fixture_module(name, path, pin))
            path.write_bytes(original)
            assert name not in sys.modules
        alias = root / "alias.py"
        alias.symlink_to(dep)
        rejection(lambda: load_fixture_module(names[0], alias, dep_pin))
        alias.unlink()
        os.link(dep, alias)
        rejection(lambda: load_fixture_module(names[0], dep, dep_pin))
        alias.unlink()
        sys.modules[names[0]] = ModuleType(names[0])
        rejection(lambda: load_fixture_module(names[0], dep, dep_pin))
        del sys.modules[names[0]]
        shadow = root / "shadow"
        shadow.mkdir()
        (shadow / dep.name).write_bytes(b"raise AssertionError('ambient import')\n")
        sys.path.insert(0, str(shadow))
        try:
            load_fixture_module(names[0], dep, dep_pin)
            loaded = load_fixture_module(names[1], connector, connector_pin)
        finally:
            sys.path.pop(0)
        assert loaded.RESULT == "reviewed"
        assert not (root / "__pycache__").exists()
    finally:
        for name in names:
            sys.modules.pop(name, None)
    print("Connector/dependency substitutions, module preload and path aliases rejected")


def code_requirement(target, requirement):
    return subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "--verbose=3",
                           "-R=" + requirement, str(target)], capture_output=True, timeout=10)


def audit_guest(token, requirement):
    security = C.CDLL("/System/Library/Frameworks/Security.framework/Security")
    cf = C.CDLL("/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")
    obj, index = C.c_void_p, C.c_long
    cf.CFDataCreate.argtypes, cf.CFDataCreate.restype = (obj, C.c_char_p, index), obj
    cf.CFDictionaryCreateMutable.argtypes = (obj, index, obj, obj)
    cf.CFDictionaryCreateMutable.restype = obj
    cf.CFDictionarySetValue.argtypes = (obj, obj, obj)
    cf.CFStringCreateWithCString.argtypes = (obj, C.c_char_p, C.c_uint32)
    cf.CFStringCreateWithCString.restype = obj
    cf.CFRelease.argtypes = (obj,)
    cf.CFRelease.restype = cf.CFDictionarySetValue.restype = None
    security.SecCodeCopyGuestWithAttributes.argtypes = (obj, obj, C.c_uint32, C.POINTER(obj))
    security.SecCodeCheckValidity.argtypes = (obj, C.c_uint32, obj)
    security.SecRequirementCreateWithString.argtypes = (obj, C.c_uint32, C.POINTER(obj))
    key = obj.in_dll(security, "kSecGuestAttributeAudit")
    attrs = cf.CFDictionaryCreateMutable(None, 1, None, None)
    value = cf.CFDataCreate(None, token, len(token))
    code, rule = obj(), obj()
    text = cf.CFStringCreateWithCString(None, requirement.encode("ascii"), 0x08000100)
    try:
        assert security.SecRequirementCreateWithString(text, 0, C.byref(rule)) == 0
        cf.CFDictionarySetValue(attrs, key, value)
        lookup = security.SecCodeCopyGuestWithAttributes(None, attrs, 0, C.byref(code))
        checked = security.SecCodeCheckValidity(code, 0, rule) if lookup == 0 and code.value else None
        return lookup, checked
    finally:
        if code.value:
            cf.CFRelease(code)
        if rule.value:
            cf.CFRelease(rule)
        cf.CFRelease(text)
        cf.CFRelease(attrs)
        cf.CFRelease(value)


def monterey_checks():
    if sys.platform != "darwin":
        return
    condition = 'anchor apple and identifier "com.apple.cat"'
    assert code_requirement("/bin/cat", condition).returncode == 0
    assert code_requirement("/bin/echo", condition).returncode != 0
    with subprocess.Popen(["/bin/cat"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, env={}) as child:
        try:
            assert code_requirement(child.pid, condition).returncode == 0
        finally:
            child.stdin.close()
    left, right = socket.socketpair()
    with left, right:
        def attributes():
            return struct.unpack("i", left.getsockopt(0, 2, 4))[0], left.getsockopt(0, 6, 32)

        creation = attributes()
        assert creation[0] == os.getpid()
        with subprocess.Popen(["/bin/cat"], stdin=right, stdout=right, env={}) as child:
            left.settimeout(5)
            right.close()
            try:
                left.sendall(b"known")
                assert left.recv(5, socket.MSG_WAITALL) == b"known"
                active = attributes()
                assert active[0] == child.pid and active[1] != creation[1]
                assert audit_guest(active[1], condition) == (0, 0)
                reversed_condition = 'anchor apple and identifier "com.apple.echo"'
                lookup, rejected_code = audit_guest(active[1], reversed_condition)
                assert lookup == 0 and rejected_code != 0
                print(f"Inherited endpoint updated its PID and audit token after peer I/O. "
                      f"Dynamic audit-token guest requirement passed; different identity returned {rejected_code}.")
            finally:
                left.close()
        assert child.returncode == 0
    print("Apple signed fixture passed the dynamic requirement. Different Apple binary rejected.")


if __name__ == "__main__":
    bootstrap_bench()
    state_checks()
    with tempfile.TemporaryDirectory(prefix="rangkern-deployment-") as directory:
        source_checks(Path(directory))
    monterey_checks()
