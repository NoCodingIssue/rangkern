"""Application-owned consent lifecycle for a single pending session."""

import time


class PendingConsent:
    """One main-thread decision. The application supplies scoped start and cleanup."""

    def __init__(self, start, close, *, decision_seconds=90):
        self.state = "pending"
        self._start = start
        self._close = close
        self._expires = time.monotonic() + decision_seconds
        self._stop = None

    def approve(self):
        if self.state != "pending" or not self.check_deadline():
            return False
        start, self._start = self._start, None
        self.state = "starting"
        try:
            self._stop = start()
        except (OSError, ValueError, ReferenceError, RuntimeError):
            self.end("failed")
            return False
        self.state = "active"
        return True

    def reject(self):
        if self.state == "pending":
            self.end("rejected")
            return True
        return False

    def revoke(self):
        if self.state == "active":
            self.end("revoked")
            return True
        return False

    def check_deadline(self):
        if self.state == "pending" and time.monotonic() >= self._expires:
            self.end("approval_expired")
            return False
        return True

    def end(self, reason):
        close, self._close = self._close, None
        stop, self._stop = self._stop, None
        self._start = None
        if close is not None:
            self.state = reason
            try:
                if stop is not None:
                    stop()
            finally:
                close()
