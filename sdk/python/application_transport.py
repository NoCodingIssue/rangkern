"""Bounded application transport for a preconnected local socket and private grant."""

from hashlib import sha256
from hmac import compare_digest, digest
import json
import os
import select
from secrets import token_bytes
import socket
import struct
import time


MAX_FRAME = 4096
DOMAIN = b"AgentForge application v1\0"
HELLO, CHALLENGE, FINISH, READY, REQUEST, RESPONSE = range(1, 7)


class Rejected(Exception):
    """An allowlisted operation could not return a complete result."""


class ScopeViolation(Exception):
    """An operation is outside the application-approved resource scope."""


class InvalidArguments(Exception):
    """A request object did not satisfy the selected operation's schema."""


def read_bootstrap(stream, timeout_seconds=8):
    """Read and close one owned pipe record within a single monotonic deadline."""
    deadline = time.monotonic() + timeout_seconds
    with stream:
        fd = stream.fileno()
        os.set_blocking(fd, False)

        def read(size):
            data = bytearray()
            while len(data) < size:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not select.select([fd], [], [], remaining)[0]:
                    raise ValueError("bootstrap timeout")
                try:
                    chunk = os.read(fd, size - len(data))
                except BlockingIOError:
                    continue
                if not chunk:
                    break
                data.extend(chunk)
            return bytes(data)

        key, prefix = read(32), read(4)
        if len(key) != 32 or len(prefix) != 4:
            raise ValueError("truncated bootstrap")
        size = struct.unpack(">I", prefix)[0]
        if not 1 <= size <= 1024:
            raise ValueError("bootstrap size")
        grant = read(size)
        if len(grant) != size or read(1):
            raise ValueError("bootstrap framing")
        return key, grant


def _object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate key")
        result[key] = value
    return result


def _bad_constant(_):
    raise ValueError("invalid number")


def _decode(data, *, allow_arrays=False):
    if data.lstrip()[:1] != b"{":
        raise ValueError("expected object")
    depth = 0
    string = escaped = False
    for byte in data:
        if escaped:
            escaped = False
        elif string and byte == 92:
            escaped = True
        elif byte == 34:
            string = not string
        elif not string and (byte == 123 or allow_arrays and byte == 91):
            depth += 1
            if depth > 6:
                raise ValueError("nesting limit")
        elif not string and (byte == 125 or allow_arrays and byte == 93):
            depth -= 1
        elif not string and byte == 91:
            raise ValueError("arrays are outside v1")
    return json.loads(data.decode("utf-8", "strict"), object_pairs_hook=_object,
                      parse_constant=_bad_constant)


def _grant(raw, application, connector, operations):
    grant = _decode(raw)
    expected = {"protocol_version", "application", "connector", "connector_version", "session",
                "capability", "ttl_ms", "io_ms", "max_requests"}
    if (set(grant) - {"scope"} != expected or grant["application"] != application
            or grant["connector"] != connector):
        raise ValueError("grant identity")
    for key, limit in (("protocol_version", 1), ("connector_version", 1), ("ttl_ms", 60_000),
                       ("io_ms", 10_000), ("max_requests", 3000)):
        if type(grant[key]) is not int or not 1 <= grant[key] <= limit:
            raise ValueError("grant budget")
    session, capability = grant["session"], grant["capability"]
    if type(session) is not str or len(session) != 32 or any(c not in "0123456789abcdef" for c in session):
        raise ValueError("session identifier")
    if type(capability) is not str or capability not in operations:
        raise ValueError("capability grant")
    return grant


def _scope(scope):
    if (type(scope) is not dict or set(scope) != {"version", "resource", "access", "integer_range"}
            or type(scope["version"]) is not int or scope["version"] != 1):
        raise ValueError("scope schema")
    resource = scope["resource"]
    if (type(resource) is not str or not 1 <= len(resource) <= 64 or not resource.isascii()
            or not all(c.islower() or c.isdigit() or c in "._-" for c in resource)):
        raise ValueError("scope resource")
    access, interval = scope["access"], scope["integer_range"]
    if access == "read_only" and interval is None:
        return (1, resource, access, None)
    if (access != "mutating" or type(interval) is not dict
            or set(interval) != {"field", "min", "max"}):
        raise ValueError("scope access")
    field, low, high = interval["field"], interval["min"], interval["max"]
    if (type(field) is not str or not 1 <= len(field) <= 32 or not field.isascii()
            or not field.isidentifier() or type(low) is not int or type(high) is not int
            or not -(2 ** 31) <= low <= high < 2 ** 31):
        raise ValueError("scope interval")
    return (1, resource, access, (field, low, high))


class Approval:
    """One-use application-owned approval. The caller binds its resource identity."""

    def __init__(self, capability, scope, *, ttl_ms, io_ms, max_requests):
        self._scope = _scope(scope)
        self._capability = capability
        self._ceilings = (ttl_ms, io_ms, max_requests)
        self._used = False
        self._until = time.monotonic() + ttl_ms / 1000

    def claim(self, grant):
        if (self._used or time.monotonic() >= self._until
                or grant["capability"] != self._capability or _scope(grant.get("scope")) != self._scope
                or any(grant[k] > top for k, top in zip(("ttl_ms", "io_ms", "max_requests"), self._ceilings))):
            raise ValueError("unapproved scope")
        self._used = True
        return self._scope[3], self._until


class Peer:
    def __init__(self, channel, key, raw_grant, application, connector, operations, *, approval=None, mutations=()):
        if len(key) != 32 or not 1 <= len(raw_grant) <= 1024:
            raise ValueError("invalid bootstrap")
        grant = _grant(raw_grant, application, connector, operations)
        if channel.family != socket.AF_UNIX or channel.getsockopt(socket.SOL_SOCKET, socket.SO_TYPE) != socket.SOCK_STREAM:
            raise ValueError("invalid channel")
        channel.getpeername()
        channel.setblocking(False)
        channel.set_inheritable(False)
        if grant["capability"] in mutations and (approval is None or _scope(grant.get("scope"))[2] != "mutating"):
            raise ValueError("mutation requires approval")
        if "scope" in grant and (_scope(grant["scope"])[2] == "mutating") != (grant["capability"] in mutations):
            raise ValueError("capability and access mismatch")
        if approval is None and "scope" in grant:
            raise ValueError("scope requires application approval")
        self.interval, approved_until = approval.claim(grant) if approval is not None else (None, float("inf"))
        self.channel = channel
        self.key = key
        self.context = sha256(raw_grant).digest()
        self.nonces = b""
        self.kind = HELLO
        self.seq = 1
        self.capability = grant["capability"]
        self.operation = operations[self.capability]
        now = time.monotonic()
        self.expiry = min(now + grant["ttl_ms"] / 1000, approved_until)
        self.io = grant["io_ms"] / 1000
        self.deadline = now + self.io
        self.quota = grant["max_requests"]
        self.input = bytearray()
        self.target = 4
        self.pending = b""
        self.close_after_reply = False
        self.closed = False

    def expired(self):
        now = time.monotonic()
        return now >= self.expiry or (self.deadline is not None and now >= self.deadline)

    def pump(self):
        """Consume at most one frame and attempt at most one write. Returns session liveness."""
        if self.closed:
            return False
        try:
            if self.expired():
                self.close()
                return False
            if not self.pending:
                self._receive()
            if self.pending:
                written = self.channel.send(self.pending)
                if written == 0:
                    self.close()
                    return False
                self.pending = self.pending[written:]
                if not self.pending:
                    if self.close_after_reply:
                        self.close()
                    elif self.kind == REQUEST:
                        self.deadline = None
        except (BlockingIOError, InterruptedError):
            pass
        except (ValueError, OSError):
            self.close()
        return not self.closed

    def _receive(self):
        # First the total length, then only this frame. A third receive would
        # allow read-ahead into the next request.
        for _ in range(2):
            part = self.channel.recv(self.target - len(self.input))
            if not part:
                self.close()
                return
            if self.deadline is None:
                self.deadline = time.monotonic() + self.io
            self.input.extend(part)
            if len(self.input) != self.target:
                return
            if self.target == 4:
                length = struct.unpack(">I", self.input)[0]
                if not 41 <= length <= MAX_FRAME:
                    raise ValueError("frame length")
                self.target += length
            else:
                frame = bytes(self.input)
                self.input.clear()
                self.target = 4
                self._handle(frame)
                return

    def _tag(self, content):
        return digest(self.key, DOMAIN + self.context + bytes([len(self.nonces)]) + self.nonces + content, "sha256")

    def _reply(self, kind, seq, body):
        length = 41 + len(body)
        if length > MAX_FRAME:
            raise ValueError("reply limit")
        data = struct.pack(">IBQ", length, kind, seq) + body
        self.pending = data + self._tag(data)

    def _handle(self, frame):
        if self.expired() or not compare_digest(self._tag(frame[:-32]), frame[-32:]):
            raise ValueError("authentication")
        kind, seq = struct.unpack_from(">BQ", frame, 4)
        payload = frame[13:-32]
        if kind != self.kind or seq != (self.seq if kind == REQUEST else 0):
            raise ValueError("correlation")
        if kind == HELLO:
            if len(payload) != 32:
                raise ValueError("hello")
            server = token_bytes(32)
            self.nonces = payload
            self._reply(CHALLENGE, 0, server)
            self.nonces += server
            self.kind = FINISH
        elif kind == FINISH:
            if payload:
                raise ValueError("finish")
            self._reply(READY, 0, b"")
            self.kind = REQUEST
        else:
            request = _decode(payload)
            if set(request) != {"capability", "arguments"} or type(request["capability"]) is not str:
                raise ValueError("request schema")
            if request["capability"] != self.capability:
                reply = {"status": "error", "error": "unauthorized_capability"}
            elif type(request["arguments"]) is not dict:
                reply = {"status": "error", "error": "invalid_arguments"}
            else:
                try:
                    arguments = request["arguments"]
                    if self.interval is not None:
                        field, low, high = self.interval
                        if type(arguments.get(field)) is not int:
                            raise InvalidArguments()
                        if not low <= arguments[field] <= high:
                            raise ScopeViolation()
                    reply = {"status": "ok", "result": self.operation(arguments)}
                except InvalidArguments:
                    reply = {"status": "error", "error": "invalid_arguments"}
                except ScopeViolation:
                    reply = {"status": "error", "error": "scope_violation"}
                except Rejected:
                    reply = {"status": "error", "error": "limit_exceeded"}
                except (ReferenceError, RuntimeError):
                    reply = {"status": "error", "error": "application_unavailable"}
            if self.expired():
                self.close()
                return
            self._reply(RESPONSE, seq, json.dumps(reply, separators=(",", ":"), allow_nan=False).encode())
            self.close_after_reply = self.seq >= self.quota
            self.seq += 1

    def close(self):
        if not self.closed:
            self.closed = True
            self.channel.close()
            self.key = self.nonces = self.pending = b""
            self.input.clear()
