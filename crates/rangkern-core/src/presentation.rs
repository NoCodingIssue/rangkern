//! Reversible offline JSON presentation. References only resolve within one packet.

use crate::{StrictJson, adapter::Manifest, json_within_depth, strict_json::Object};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cmp::Reverse,
    collections::HashMap,
    io::{self, Write},
    ops::Range,
    path::Path,
};

const PROFILE: &str = "refs-v1";
const DOCUMENT_BYTES: usize = 512 * 1024;
const PACKET_BYTES: usize = 1024 * 1024;
const DOCUMENT_DEPTH: usize = 32;
const MIN_FRAGMENT_BYTES: usize = 128;
const MAX_FRAGMENT_BYTES: usize = 16 * 1024;
const MAX_FRAGMENTS: usize = 64;
const MAX_PIECES: usize = 2049;

#[derive(Clone, Copy)]
pub enum Action {
    Pack,
    Expand,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    InvalidArguments,
    UnreadableInput,
    SizeLimit,
    InvalidDocument,
    InvalidPacket,
    UnknownProfile,
    MissingReference,
    IntegrityMismatch,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet<T> {
    profile: T,
    document_sha256: String,
    dictionary: Vec<Object<Fragment<T>>>,
    pieces: Vec<Piece<T>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fragment<T> {
    sha256: String,
    json: T,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Piece<T> {
    Literal(T),
    Reference(u8),
}

pub fn transform(action: Action, path: &Path) -> Result<Vec<u8>, Issue> {
    let limit = match action {
        Action::Pack => DOCUMENT_BYTES,
        Action::Expand => PACKET_BYTES,
    };
    let bytes = Manifest::read_bounded(path, limit).map_err(|error| match error {
        crate::adapter::ManifestError::TooLarge => Issue::SizeLimit,
        _ => Issue::UnreadableInput,
    })?;
    match action {
        Action::Pack => pack(&bytes),
        Action::Expand => expand(&bytes),
    }
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn valid_json(bytes: &[u8]) -> bool {
    json_within_depth(bytes, DOCUMENT_DEPTH) && serde_json::from_slice::<StrictJson>(bytes).is_ok()
}

// Use raw spans after strict validation. Quote boundaries are ASCII, so all spans
// are UTF-8 boundaries. Preserving lexemes protects numeric and signed payloads.
fn value_spans(document: &str) -> Vec<Range<usize>> {
    let bytes = document.as_bytes();
    let mut start = Vec::new();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let range = match bytes[i] {
            b'[' | b'{' => {
                start.push(i);
                None
            }
            b']' | b'}' => start.pop().map(|open| open..i + 1),
            b'"' => {
                let open = i;
                i += 1;
                while bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let next = bytes[i + 1..]
                    .iter()
                    .find(|byte| !byte.is_ascii_whitespace());
                (next != Some(&b':')).then_some(open..i + 1)
            }
            _ => None,
        };
        if let Some(range) = range
            && (MIN_FRAGMENT_BYTES..=MAX_FRAGMENT_BYTES).contains(&range.len())
        {
            spans.push(range);
        }
        i += 1;
    }
    spans.sort_unstable_by_key(|span| (span.start, Reverse(span.end)));
    spans
}

fn pack(bytes: &[u8]) -> Result<Vec<u8>, Issue> {
    let document = std::str::from_utf8(bytes).map_err(|_| Issue::InvalidDocument)?;
    if !valid_json(bytes) {
        return Err(Issue::InvalidDocument);
    }
    let spans = value_spans(document);
    let mut entries: HashMap<&str, (usize, Option<u8>)> = HashMap::new();
    for span in &spans {
        entries.entry(&document[span.clone()]).or_default().0 += 1;
    }
    let mut packet = Packet {
        profile: PROFILE,
        document_sha256: digest(bytes),
        dictionary: Vec::new(),
        pieces: Vec::new(),
    };
    let mut cursor = 0;
    for span in spans {
        if packet.pieces.len() + 2 >= MAX_PIECES {
            break;
        }
        if span.start < cursor {
            continue;
        }
        let fragment = &document[span.clone()];
        let (count, entry) = entries.get_mut(fragment).ok_or(Issue::InvalidDocument)?;
        if *count < 2 {
            continue;
        }
        let index = match *entry {
            Some(index) => index,
            None if packet.dictionary.len() < MAX_FRAGMENTS => {
                let index = packet.dictionary.len() as u8;
                packet.dictionary.push(Object(Fragment {
                    sha256: digest(fragment.as_bytes()),
                    json: fragment,
                }));
                *entry = Some(index);
                index
            }
            None => continue,
        };
        if cursor < span.start {
            packet
                .pieces
                .push(Piece::Literal(&document[cursor..span.start]));
        }
        packet.pieces.push(Piece::Reference(index));
        cursor = span.end;
    }
    if cursor < document.len() {
        packet.pieces.push(Piece::Literal(&document[cursor..]));
    }
    let mut output = PacketBuffer(Vec::new());
    serde_json::to_writer(&mut output, &packet).map_err(|_| Issue::SizeLimit)?;
    output.write_all(b"\n").map_err(|_| Issue::SizeLimit)?;
    Ok(output.0)
}

struct PacketBuffer(Vec<u8>);

impl Write for PacketBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > PACKET_BYTES - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn expand(bytes: &[u8]) -> Result<Vec<u8>, Issue> {
    if !json_within_depth(bytes, 4) {
        return Err(Issue::InvalidPacket);
    }
    let Object(packet): Object<Packet<String>> =
        serde_json::from_slice(bytes).map_err(|_| Issue::InvalidPacket)?;
    if packet.profile != PROFILE {
        return Err(Issue::UnknownProfile);
    }
    if packet.dictionary.len() > MAX_FRAGMENTS || packet.pieces.len() > MAX_PIECES {
        return Err(Issue::SizeLimit);
    }
    for Object(fragment) in &packet.dictionary {
        let bytes = fragment.json.as_bytes();
        if !(MIN_FRAGMENT_BYTES..=MAX_FRAGMENT_BYTES).contains(&bytes.len()) {
            return Err(Issue::SizeLimit);
        }
        if digest(bytes) != fragment.sha256 {
            return Err(Issue::IntegrityMismatch);
        }
        if !valid_json(bytes) {
            return Err(Issue::InvalidPacket);
        }
    }
    let mut output = Vec::new();
    for piece in &packet.pieces {
        let text = match piece {
            Piece::Literal(text) => text,
            Piece::Reference(index) => {
                &packet
                    .dictionary
                    .get(usize::from(*index))
                    .ok_or(Issue::MissingReference)?
                    .0
                    .json
            }
        };
        if text.len() > DOCUMENT_BYTES - output.len() {
            return Err(Issue::SizeLimit);
        }
        output.extend_from_slice(text.as_bytes());
    }
    if digest(&output) != packet.document_sha256 {
        return Err(Issue::IntegrityMismatch);
    }
    if !valid_json(&output) {
        return Err(Issue::InvalidDocument);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn fixture() -> Vec<u8> {
        let literal =
            serde_json::to_string(&"Unicode é and quoted \"[ ]\" \\ text\n".repeat(9)).unwrap();
        format!(" {{\n\"schema\":[{{\"evidence\":{literal},\"truncated\":false}}],\n\"error\":{literal},\n\"result\":1.000e2}}\n").into_bytes()
    }

    #[test]
    fn presentation_is_deterministic_and_byte_reversible() {
        let document = fixture();
        let packet = pack(&document).unwrap();
        assert!(packet.len() < document.len());
        assert_eq!(pack(&document).unwrap(), packet);
        assert_eq!(expand(&packet).unwrap(), document);
        assert_eq!(
            expand(&pack(b"\t[false, null, 1000000000000000000000, -0, 0.12e2]\r\n").unwrap())
                .unwrap(),
            b"\t[false, null, 1000000000000000000000, -0, 0.12e2]\r\n"
        );
    }

    #[test]
    fn presentation_does_not_resolve_missing_stale_or_substituted_content() {
        let mut packet: Value = serde_json::from_slice(&pack(&fixture()).unwrap()).unwrap();
        let encoded = |packet: &Value| serde_json::to_vec(packet).unwrap();
        let fragments = packet["dictionary"].take();
        packet["dictionary"] = json!([]);
        assert_eq!(expand(&encoded(&packet)), Err(Issue::MissingReference));
        packet["dictionary"] = fragments;
        let mut positional = packet.clone();
        let fragment = &packet["dictionary"][0];
        positional["dictionary"][0] = json!([fragment["sha256"], fragment["json"]]);
        assert_eq!(expand(&encoded(&positional)), Err(Issue::InvalidPacket));
        let positional = json!([
            packet["profile"],
            packet["document_sha256"],
            packet["dictionary"],
            packet["pieces"]
        ]);
        assert_eq!(expand(&encoded(&positional)), Err(Issue::InvalidPacket));
        packet["dictionary"][0]["json"] = json!("x".repeat(200));
        assert_eq!(expand(&encoded(&packet)), Err(Issue::IntegrityMismatch));
        packet["profile"] = json!("experimental-v2");
        assert_eq!(expand(&encoded(&packet)), Err(Issue::UnknownProfile));
        assert_eq!(expand(br#"{"profile":"refs-v1","profile":"refs-v1","document_sha256":"","dictionary":[],"pieces":[]}"#), Err(Issue::InvalidPacket));
    }

    #[test]
    fn presentation_rejects_invalid_document_and_expansion_amplification() {
        assert_eq!(pack(br#"{"x":1,"x":2}"#), Err(Issue::InvalidDocument));
        assert_eq!(pack(&[255]), Err(Issue::InvalidDocument));
        let deep = "[".repeat(DOCUMENT_DEPTH + 1) + &"]".repeat(DOCUMENT_DEPTH + 1);
        assert_eq!(pack(deep.as_bytes()), Err(Issue::InvalidDocument));
        let fragment = format!("\"{}\"", "x".repeat(MAX_FRAGMENT_BYTES - 2));
        let packet = json!({"profile":PROFILE,"document_sha256":"",
            "dictionary":[{"sha256":digest(fragment.as_bytes()),"json":fragment}],
            "pieces":vec![0;DOCUMENT_BYTES/MAX_FRAGMENT_BYTES+1]});
        assert_eq!(
            expand(&serde_json::to_vec(&packet).unwrap()),
            Err(Issue::SizeLimit)
        );
    }
}
