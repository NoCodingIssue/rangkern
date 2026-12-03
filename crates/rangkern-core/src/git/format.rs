use super::Problem;

pub(super) fn single_line(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = text.strip_suffix('\r').unwrap_or(text);
    (!text.is_empty() && !text.contains(['\r', '\n', '\0'])).then_some(text)
}

pub(super) fn valid_reference(reference: &str) -> bool {
    reference.len() <= 1024
        && reference.contains('/')
        && !reference.ends_with('.')
        && !reference.contains("..")
        && !reference.contains("@{")
        && !reference
            .bytes()
            .any(|byte| byte <= b' ' || byte == b'\x7f' || b"~^:?*[\\".contains(&byte))
        && reference.split('/').count() <= 32
        && reference.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 255
                && !part.starts_with('.')
                && !part.ends_with(".lock")
        })
}

pub(super) fn object_id(text: &str) -> Result<String, Problem> {
    valid_id(text)
        .then(|| text.to_ascii_lowercase())
        .ok_or(Problem::InvalidObjectId)
}

fn valid_id(text: &str) -> bool {
    text.len() == 40
        && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        && text.bytes().any(|byte| byte != b'0')
}

pub(super) fn packed_head(bytes: &[u8], target: &str) -> Result<Option<String>, Problem> {
    use Problem::InvalidPackedRefs;
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        return Err(InvalidPackedRefs);
    }
    let data = std::str::from_utf8(bytes).map_err(|_| InvalidPackedRefs)?;
    let mut resolved = None;
    let mut may_peel = false;
    for line in data.lines() {
        if line.starts_with('#') {
            may_peel = false;
            continue;
        }
        if let Some(peeled) = line.strip_prefix('^') {
            if !may_peel || !valid_id(peeled) {
                return Err(InvalidPackedRefs);
            }
            may_peel = false;
            continue;
        }
        let (id, reference) = line.split_once(' ').ok_or(InvalidPackedRefs)?;
        if !valid_id(id) || !valid_reference(reference) {
            return Err(InvalidPackedRefs);
        }
        if reference == target {
            if resolved.is_some() {
                return Err(InvalidPackedRefs);
            }
            resolved = Some(id.to_ascii_lowercase());
        }
        may_peel = true;
    }
    Ok(resolved)
}

pub(super) fn check_config(bytes: &[u8]) -> Result<(), Problem> {
    use Problem::{UnsupportedFormat, UnsupportedLayout};
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut version = false;
    let mut bare = false;
    let mut core = false;
    for raw in bytes.split(|byte| *byte == b'\n') {
        let line = raw.trim_ascii();
        if line.is_empty() || line.starts_with(b"#") || line.starts_with(b";") {
            continue;
        }
        if line.ends_with(b"\\") || line.contains(&0) {
            return Err(UnsupportedFormat);
        }
        if let Some(header) = line.strip_prefix(b"[") {
            let section = config_section(header).ok_or(UnsupportedFormat)?;
            let name = section
                .split(|byte| byte.is_ascii_whitespace() || *byte == b'.')
                .next()
                .filter(|name| {
                    !name.is_empty()
                        && name
                            .iter()
                            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
                })
                .ok_or(UnsupportedFormat)?;
            if [b"extensions".as_slice(), b"include", b"includeif"]
                .iter()
                .any(|blocked| name.eq_ignore_ascii_case(blocked))
            {
                return Err(UnsupportedFormat);
            }
            core = section.eq_ignore_ascii_case(b"core");
            continue;
        }
        if !core {
            continue;
        }
        let key_end = line
            .iter()
            .position(|byte| !byte.is_ascii_alphanumeric() && *byte != b'-')
            .unwrap_or(line.len());
        let key = &line[..key_end];
        if key.eq_ignore_ascii_case(b"worktree") {
            return Err(UnsupportedLayout);
        }
        if !key.eq_ignore_ascii_case(b"repositoryformatversion")
            && !key.eq_ignore_ascii_case(b"bare")
        {
            continue;
        }
        let raw_value = line[key_end..]
            .trim_ascii_start()
            .strip_prefix(b"=")
            .unwrap_or_default();
        let value = raw_value
            .split(|byte| matches!(*byte, b'#' | b';'))
            .next()
            .unwrap_or_default()
            .trim_ascii();
        if key.eq_ignore_ascii_case(b"repositoryformatversion") {
            if version || !matches!(value, b"0" | b"\"0\"") {
                return Err(UnsupportedFormat);
            }
            version = true;
        } else {
            if bare
                || ![b"false".as_slice(), b"no", b"off", b"0"]
                    .iter()
                    .any(|expected| value.eq_ignore_ascii_case(expected))
            {
                return Err(UnsupportedLayout);
            }
            bare = true;
        }
    }
    if !version {
        return Err(UnsupportedFormat);
    }
    Ok(())
}

fn config_section(header: &[u8]) -> Option<&[u8]> {
    let mut quoted = false;
    let mut escaped = false;
    for (index, byte) in header.iter().copied().enumerate() {
        if escaped {
            escaped = false;
        } else if quoted && byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            quoted = !quoted;
        } else if !quoted && byte == b']' {
            let trailing = header[index + 1..].trim_ascii();
            if trailing.is_empty() || trailing.starts_with(b"#") || trailing.starts_with(b";") {
                return Some(header[..index].trim_ascii());
            }
            return None;
        }
    }
    None
}
