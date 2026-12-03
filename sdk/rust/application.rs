use std::{
    fs::File,
    io::{self, Read, Write},
    net::Shutdown,
    os::{fd::AsRawFd, unix::net::UnixStream},
    time::{Duration, Instant},
};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

pub(super) const MAX_FRAME: usize = 4096;
const BOOTSTRAP_LIMIT: usize = 1024;
const TAG: usize = 32;
const HEADER: usize = 9;
const DOMAIN: &[u8] = b"AgentForge application v1\0";
pub(super) const HELLO: u8 = 1;
pub(super) const CHALLENGE: u8 = 2;
pub(super) const FINISH: u8 = 3;
pub(super) const READY: u8 = 4;
pub(super) const REQUEST: u8 = 5;
pub(super) const RESPONSE: u8 = 6;

#[derive(Serialize)]
struct Grant<'a> {
    protocol_version: u16,
    application: &'a str,
    connector: &'a str,
    connector_version: u16,
    session: String,
    capability: &'a str,
    ttl_ms: u32,
    io_ms: u32,
    max_requests: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
}

#[derive(Serialize)]
pub(super) struct Scope {
    pub(super) version: u16,
    pub(super) resource: &'static str,
    pub(super) access: Access,
    pub(super) integer_range: Option<IntegerRange>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Access {
    ReadOnly,
    Mutating,
}

#[derive(Serialize)]
pub(super) struct IntegerRange {
    pub(super) field: &'static str,
    pub(super) min: i32,
    pub(super) max: i32,
}

#[derive(Clone)]
pub(super) struct Offer {
    pub(super) key: [u8; 32],
    pub(super) context: [u8; 32],
    grant: Vec<u8>,
    capability: &'static str,
    expires: Instant,
    io: Duration,
    max_requests: u16,
}

impl Offer {
    pub(super) fn new(
        application: &'static str,
        connector: &'static str,
        capability: &'static str,
        ttl_ms: u32,
        io_ms: u32,
        max_requests: u16,
    ) -> io::Result<Self> {
        Self::with_scope(
            application,
            connector,
            capability,
            ttl_ms,
            io_ms,
            max_requests,
            None,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the fixture offer includes explicit wire budgets"
    )]
    pub(super) fn with_scope(
        application: &'static str,
        connector: &'static str,
        capability: &'static str,
        ttl_ms: u32,
        io_ms: u32,
        max_requests: u16,
        scope: Option<Scope>,
    ) -> io::Result<Self> {
        let token = |value: &str| {
            !value.is_empty()
                && value.len() <= 64
                && value.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
                })
        };
        if ![application, connector, capability].into_iter().all(token)
            || !(1..=60_000).contains(&ttl_ms)
            || !(1..=10_000).contains(&io_ms)
            || !(1..=3000).contains(&max_requests)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let session: String = random::<16>()?
            .into_iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let grant = serde_json::to_vec(&Grant {
            protocol_version: 1,
            application,
            connector,
            connector_version: 1,
            session,
            capability,
            ttl_ms,
            io_ms,
            max_requests,
            scope,
        })
        .map_err(io::Error::other)?;
        let context = Sha256::digest(&grant).into();
        Ok(Self {
            key: random()?,
            context,
            grant,
            capability,
            expires: Instant::now() + Duration::from_millis(ttl_ms.into()),
            io: Duration::from_millis(io_ms.into()),
            max_requests,
        })
    }

    pub(super) fn bootstrap(&self, mut out: impl Write) -> io::Result<()> {
        if self.grant.len() > BOOTSTRAP_LIMIT {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        out.write_all(&self.key)?;
        out.write_all(&(self.grant.len() as u32).to_be_bytes())?;
        out.write_all(&self.grant)
    }

    fn deadline(&self) -> Deadline {
        Deadline {
            expiry: self.expires,
            operation: Instant::now() + self.io,
        }
    }
}

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut value = [0; N];
    File::open("/dev/urandom")?.read_exact(&mut value)?;
    Ok(value)
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Failure {
    Expired,
    Timeout,
    Disconnected,
    Io,
    Authentication,
    Correlation,
    Framing,
    Schema,
    Limit,
    Revoked,
}

#[derive(Clone, Copy)]
struct Deadline {
    expiry: Instant,
    operation: Instant,
}

impl Deadline {
    fn remaining(self) -> Result<Duration, Failure> {
        let now = Instant::now();
        if now >= self.expiry {
            return Err(Failure::Expired);
        }
        if now >= self.operation {
            return Err(Failure::Timeout);
        }
        Ok(self.expiry.min(self.operation).duration_since(now))
    }

    fn classify(self, error: io::Error) -> Failure {
        self.remaining()
            .err()
            .unwrap_or_else(|| match error.kind() {
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Failure::Timeout,
                io::ErrorKind::BrokenPipe
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::NotConnected
                | io::ErrorKind::UnexpectedEof => Failure::Disconnected,
                _ => Failure::Io,
            })
    }
}

pub(super) struct Session {
    socket: UnixStream,
    offer: Offer,
    transcript: [u8; 64],
    next: u64,
    revoked: bool,
}

#[derive(Serialize)]
struct Request<'a, A> {
    capability: &'a str,
    arguments: &'a A,
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Reply<R> {
    Ok { result: R },
    Error { error: Rejection },
}

#[derive(Deserialize, Debug, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Rejection {
    UnauthorizedCapability,
    InvalidArguments,
    LimitExceeded,
    ApplicationUnavailable,
    ScopeViolation,
}

pub(super) trait ResultSchema: DeserializeOwned {
    fn valid(&self) -> bool;
}

impl Session {
    pub(super) fn authenticate(mut socket: UnixStream, offer: Offer) -> Result<Self, Failure> {
        let time = offer.deadline();
        socket.set_nonblocking(true).map_err(|_| Failure::Io)?;
        let client = random::<32>().map_err(|_| Failure::Io)?;
        send(&mut socket, time, &offer, &[], HELLO, 0, &client)?;
        let server = receive(&mut socket, time, &offer, &client, CHALLENGE, 0)?;
        if server.len() != 32 {
            return Err(Failure::Framing);
        }
        let mut transcript = [0; 64];
        transcript[..32].copy_from_slice(&client);
        transcript[32..].copy_from_slice(&server);
        send(&mut socket, time, &offer, &transcript, FINISH, 0, &[])?;
        if !receive(&mut socket, time, &offer, &transcript, READY, 0)?.is_empty() {
            return Err(Failure::Framing);
        }
        Ok(Self {
            socket,
            offer,
            transcript,
            next: 1,
            revoked: false,
        })
    }

    pub(super) fn invoke<R: ResultSchema>(
        &mut self,
        arguments: &impl Serialize,
    ) -> Result<Reply<R>, Failure> {
        let body = serde_json::to_vec(&Request {
            capability: self.offer.capability,
            arguments,
        })
        .map_err(|_| Failure::Schema)?;
        self.exchange(&body)
    }

    pub(super) fn exchange<R: ResultSchema>(
        &mut self,
        payload: &[u8],
    ) -> Result<Reply<R>, Failure> {
        if self.revoked {
            return Err(Failure::Revoked);
        }
        if self.next > u64::from(self.offer.max_requests) {
            self.revoke();
            return Err(Failure::Limit);
        }
        let time = self.offer.deadline();
        let id = self.next;
        let result = send(
            &mut self.socket,
            time,
            &self.offer,
            &self.transcript,
            REQUEST,
            id,
            payload,
        )
        .and_then(|()| {
            receive(
                &mut self.socket,
                time,
                &self.offer,
                &self.transcript,
                RESPONSE,
                id,
            )
        })
        .and_then(|bytes| {
            if !object_only(&bytes) {
                return Err(Failure::Schema);
            }
            let reply: Reply<R> = serde_json::from_slice(&bytes).map_err(|_| Failure::Schema)?;
            if matches!(&reply, Reply::Ok { result } if !result.valid()) {
                return Err(Failure::Schema);
            }
            time.remaining()?;
            Ok(reply)
        });
        if result.is_ok() {
            self.next += 1;
        } else {
            self.revoke();
        }
        result
    }

    pub(super) fn revoke(&mut self) {
        self.revoked = true;
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}

fn object_only(bytes: &[u8]) -> bool {
    if bytes.trim_ascii_start().first() != Some(&b'{')
        || !rangkern_core::json_within_depth(bytes, 6)
    {
        return false;
    }
    // v1 permits objects and scalar values only. Serde's struct sequence
    // representation is outside this protocol, including inside result fields.
    let mut string = false;
    let mut escaped = false;
    for &byte in bytes {
        if escaped {
            escaped = false;
        } else if string && byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            string = !string;
        } else if !string && byte == b'[' {
            return false;
        }
    }
    true
}

fn mac(offer: &Offer, context: &[u8], prefix: &[u8; 4], body: &[u8]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(&offer.key).expect("fixed key length");
    mac.update(DOMAIN);
    mac.update(&offer.context);
    mac.update(&[context.len() as u8]);
    mac.update(context);
    mac.update(prefix);
    mac.update(body);
    mac
}

fn send(
    socket: &mut UnixStream,
    time: Deadline,
    offer: &Offer,
    context: &[u8],
    kind: u8,
    id: u64,
    payload: &[u8],
) -> Result<(), Failure> {
    if payload.len() > MAX_FRAME - HEADER - TAG {
        return Err(Failure::Framing);
    }
    let len = payload.len() + HEADER + TAG;
    let prefix = (len as u32).to_be_bytes();
    let mut frame = Vec::with_capacity(4 + len);
    frame.extend(prefix);
    frame.push(kind);
    frame.extend(id.to_be_bytes());
    frame.extend(payload);
    let authentication = mac(offer, context, &prefix, &frame[4..])
        .finalize()
        .into_bytes();
    frame.extend(authentication);
    let mut rest = frame.as_slice();
    while !rest.is_empty() {
        time.remaining()?;
        match socket.write(rest) {
            Ok(0) => return Err(Failure::Disconnected),
            Ok(n) => rest = &rest[n..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                poll(socket, time, libc::POLLOUT)?
            }
            Err(error) => return Err(time.classify(error)),
        }
    }
    time.remaining().map(|_| ())
}

fn receive(
    socket: &mut UnixStream,
    time: Deadline,
    offer: &Offer,
    context: &[u8],
    kind: u8,
    id: u64,
) -> Result<Vec<u8>, Failure> {
    let mut prefix = [0; 4];
    read(socket, time, &mut prefix)?;
    let len = u32::from_be_bytes(prefix) as usize;
    if !(HEADER + TAG..=MAX_FRAME).contains(&len) {
        return Err(Failure::Framing);
    }
    let mut data = vec![0; len];
    read(socket, time, &mut data)?;
    let (body, tag) = data.split_at(len - TAG);
    mac(offer, context, &prefix, body)
        .verify_slice(tag)
        .map_err(|_| Failure::Authentication)?;
    if body[0] != kind || body[1..HEADER] != id.to_be_bytes() {
        return Err(Failure::Correlation);
    }
    Ok(body[HEADER..].to_vec())
}

fn read(socket: &mut UnixStream, time: Deadline, mut rest: &mut [u8]) -> Result<(), Failure> {
    while !rest.is_empty() {
        time.remaining()?;
        match socket.read(rest) {
            Ok(0) => return Err(Failure::Disconnected),
            Ok(n) => rest = &mut rest[n..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                poll(socket, time, libc::POLLIN)?
            }
            Err(error) => return Err(time.classify(error)),
        }
    }
    time.remaining().map(|_| ())
}

fn poll(socket: &UnixStream, time: Deadline, events: libc::c_short) -> Result<(), Failure> {
    let mut one = libc::pollfd {
        fd: socket.as_raw_fd(),
        events,
        revents: 0,
    };
    loop {
        let millis = time.remaining()?.as_nanos().div_ceil(1_000_000) as libc::c_int;
        // SAFETY: one is a live pollfd for the borrowed socket and bounded timeout.
        match unsafe { libc::poll(&mut one, 1, millis) } {
            0 => continue,
            n if n > 0 && one.revents & libc::POLLNVAL != 0 => return Err(Failure::Io),
            n if n > 0 => return Ok(()),
            _ => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(time.classify(error));
                }
            }
        }
    }
}
