use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

pub const MAX_FRAME: usize = 128 * 1024;
pub const MAX_RESPONSE: usize = 256 * 1024;

pub enum Frame {
    Message,
    Eof,
    Incomplete,
    TooLarge,
}

pub fn read_frame(input: &mut impl BufRead, frame: &mut Vec<u8>) -> io::Result<Frame> {
    frame.clear();
    loop {
        let bytes = match input.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if bytes.is_empty() {
            return Ok(if frame.is_empty() {
                Frame::Eof
            } else {
                Frame::Incomplete
            });
        }
        let delimiter = bytes.iter().position(|byte| *byte == b'\n');
        let count = delimiter.unwrap_or(bytes.len());
        if count > MAX_FRAME - frame.len() {
            return Ok(Frame::TooLarge);
        }
        reserve(frame, count, MAX_FRAME);
        frame.extend_from_slice(&bytes[..count]);
        input.consume(count + usize::from(delimiter.is_some()));
        if delimiter.is_some() {
            return Ok(Frame::Message);
        }
    }
}

#[derive(Default)]
pub(super) struct ResponseBuffer(Vec<u8>);

impl ResponseBuffer {
    pub(super) fn write_to(&mut self, out: &mut impl Write, response: &Value) -> io::Result<()> {
        self.0.clear();
        if serde_json::to_writer(&mut *self, response).is_err() {
            self.0.clear();
            let error = rpc_error(
                &response["id"],
                -32603,
                "Response exceeds the server limit",
                None,
            );
            serde_json::to_writer(&mut *self, &error).map_err(io::Error::other)?;
        }
        out.write_all(&self.0)?;
        out.write_all(b"\n")?;
        if self.0.capacity() > 16 * 1024 {
            self.0 = Vec::new();
        }
        out.flush()
    }
}

impl Write for ResponseBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_RESPONSE - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        reserve(&mut self.0, bytes.len(), MAX_RESPONSE);
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn reserve(buffer: &mut Vec<u8>, additional: usize, limit: usize) {
    let needed = buffer.len() + additional;
    if needed > buffer.capacity() {
        let capacity = needed.max(buffer.capacity() * 2).min(limit);
        buffer.reserve_exact(capacity - buffer.len());
    }
}

pub fn rpc_error(id: &Value, code: i32, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({"jsonrpc":"2.0", "id":id, "error":{"code":code,"message":message}});
    if let Some(data) = data {
        error["error"]["data"] = data;
    }
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_response_is_replaced_before_any_bytes_are_emitted() {
        let mut bytes = Vec::new();
        let id = json!(7);
        let response = json!({"jsonrpc":"2.0","id":id,"result":{"text":"a".repeat(MAX_RESPONSE)}});
        ResponseBuffer::default()
            .write_to(&mut bytes, &response)
            .unwrap();
        let decoded: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(decoded["id"], id);
        assert_eq!(decoded["error"]["code"], -32603);
        assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 1);
    }

    #[test]
    fn reused_response_storage_discards_large_capacity_and_clears_wire_bytes() {
        let mut buffer = ResponseBuffer::default();
        let mut out = Vec::new();
        buffer
            .write_to(&mut out, &json!({"id": 1, "text": "x".repeat(16 * 1024)}))
            .unwrap();
        assert_eq!(buffer.0.capacity(), 0);
        out.clear();
        buffer.write_to(&mut out, &json!({"id": 2})).unwrap();
        let capacity = buffer.0.capacity();
        buffer.write_to(&mut out, &json!({"id": 3})).unwrap();
        assert_eq!(buffer.0.capacity(), capacity);
        assert_eq!(out, b"{\"id\":2}\n{\"id\":3}\n");
    }

    #[test]
    fn frame_exact_limit_does_not_hold_back_the_next_frame() {
        let mut bytes = vec![b' '; MAX_FRAME];
        bytes.extend_from_slice(b"\n{}\n");
        let mut reader = bytes.as_slice();
        let mut frame = Vec::new();
        assert!(matches!(
            read_frame(&mut reader, &mut frame).unwrap(),
            Frame::Message
        ));
        assert_eq!(frame.len(), MAX_FRAME);
        assert!(matches!(
            read_frame(&mut reader, &mut frame).unwrap(),
            Frame::Message
        ));
        assert_eq!(frame, b"{}");
    }
}
