#[derive(Default)]
pub(crate) struct Captured {
    pub text: String,
    pub truncated: bool,
    pub invalid_utf8: bool,
}

pub(crate) struct Capture {
    limit: usize,
    bytes: Vec<u8>,
    truncated: bool,
}

impl Capture {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            bytes: Vec::new(),
            truncated: false,
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        let keep = bytes.len().min(self.limit - self.bytes.len());
        let needed = self.bytes.len() + keep;
        if needed > self.bytes.capacity() {
            let capacity = needed.max(self.bytes.capacity() * 2).min(self.limit);
            self.bytes.reserve_exact(capacity - self.bytes.len());
        }
        self.bytes.extend_from_slice(&bytes[..keep]);
        self.truncated |= keep < bytes.len();
    }

    pub(crate) fn finish(self) -> Captured {
        let (text, invalid_utf8) = match String::from_utf8(self.bytes) {
            Ok(text) => (text, false),
            Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
        };
        Captured {
            text,
            truncated: self.truncated,
            invalid_utf8,
        }
    }
}
