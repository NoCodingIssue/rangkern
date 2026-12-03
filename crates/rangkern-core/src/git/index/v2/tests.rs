use std::{hint::black_box, time::Instant};

use super::*;
use Problem::*;

const REGULAR: u32 = 0o100644;

fn entry(path: &[u8], stage: u16, mode: u32) -> Vec<u8> {
    let mut bytes = vec![0; ENTRY_FIELDS];
    let flags = (stage << 12) | path.len().min(LONG_PATH) as u16;
    bytes[24..28].copy_from_slice(&mode.to_be_bytes());
    bytes[40..60].fill(1);
    bytes[60..62].copy_from_slice(&flags.to_be_bytes());
    bytes.extend_from_slice(path);
    bytes.resize((bytes.len() + 8) & !7, 0);
    bytes
}

fn extension(signature: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = signature.to_vec();
    bytes.extend((payload.len() as u32).to_be_bytes());
    bytes.extend(payload);
    bytes
}

fn index(count: u32, entries: &[u8], extensions: &[u8]) -> Vec<u8> {
    let mut bytes = b"DIRC\0\0\0\x02".to_vec();
    bytes.extend(count.to_be_bytes());
    bytes.extend(entries);
    bytes.extend(extensions);
    let checksum = Sha1::digest(&bytes);
    bytes.extend(checksum);
    bytes
}

#[test]
fn empty_and_mixed_indexes_count_raw_byte_paths_and_merge_stages() {
    let empty = parse(&index(0, &[], &[])).unwrap();
    assert_eq!(empty.summary, Summary::default());
    assert_eq!(empty.conflicts, Conflicts::default());
    let entries = [
        entry(b"a", 0, REGULAR),
        entry(b"conflict", 1, REGULAR),
        entry(b"conflict", 3, 0o100755),
        entry(b"link", 0, 0o120000),
        entry(b"submodule", 0, 0o160000),
        entry(b"\xff", 2, REGULAR),
    ]
    .concat();
    let result = parse(&index(6, &entries, &[])).unwrap();
    assert_eq!(
        result.summary,
        Summary {
            entries: 6,
            paths: 5,
            stage_zero: 3,
            unmerged_paths: 2,
            regular_files: 3,
            executable_files: 1,
            symlinks: 1,
            gitlinks: 1,
        }
    );
    assert_eq!(
        result.conflicts,
        Conflicts {
            unmerged_paths: 2,
            stage_1: 1,
            stage_2: 1,
            stage_3: 1,
            truncated: false,
        }
    );
}

#[test]
fn header_versions_checksums_and_truncation_fail_closed() {
    let entries = entry(b"file", 0, REGULAR);
    let good = index(1, &entries, &[]);
    for end in 0..good.len() {
        assert!(parse(&good[..end]).is_err());
    }
    let mut bytes = good.clone();
    bytes[0] = b'X';
    assert_eq!(parse(&bytes).unwrap_err(), InvalidIndexHeader);
    for version in [0, 3, 4, u8::MAX] {
        bytes = good.clone();
        bytes[7] = version;
        assert_eq!(parse(&bytes).unwrap_err(), UnsupportedIndexVersion);
    }
    bytes = good;
    *bytes.last_mut().unwrap() ^= 1;
    assert_eq!(parse(&bytes).unwrap_err(), IndexChecksumMismatch);
    let mut missing_checksum = index(0, &[], &[]);
    missing_checksum[HEADER..].fill(0);
    assert_eq!(parse(&missing_checksum).unwrap_err(), IndexChecksumMismatch);
}

#[test]
fn invalid_counts_and_limits_reject_before_returning_tallies() {
    let bytes = vec![0; MAX_INDEX + 1];
    assert_eq!(parse(&bytes).unwrap_err(), MetadataTooLarge);
    for count in [MAX_ENTRIES + 1, u32::MAX] {
        assert_eq!(
            parse(&index(count, &[], &[])).unwrap_err(),
            IndexLimitExceeded
        );
    }
    let one = entry(b"a", 0, REGULAR);
    assert_eq!(parse(&index(2, &one, &[])).unwrap_err(), InvalidIndexEntry);
    assert!(parse(&index(0, &one, &[])).is_err());
    assert!(parse(&index(1, &one[..one.len() - 1], &[])).is_err());
}

#[test]
fn path_order_duplicates_and_stage_zero_mixing_are_rejected() {
    for (first, second) in [(0, 0), (0, 2), (3, 3), (3, 2), (2, 0)] {
        let entries = [entry(b"a", first, REGULAR), entry(b"a", second, REGULAR)].concat();
        assert_eq!(
            parse(&index(2, &entries, &[])).unwrap_err(),
            InvalidIndexEntry
        );
    }
    let reversed = [entry(b"z", 0, REGULAR), entry(b"a", 0, REGULAR)].concat();
    assert_eq!(
        parse(&index(2, &reversed, &[])).unwrap_err(),
        InvalidIndexEntry
    );
}

#[test]
fn malformed_modes_names_flags_and_padding_are_rejected() {
    for path in [
        b"".as_slice(),
        b"/a",
        b"a/",
        b"a//b",
        b"a/../b",
        b"a/./b",
        b"a/.git/b",
        b"a\0b",
    ] {
        let bytes = entry(path, 0, REGULAR);
        assert_eq!(
            parse(&index(1, &bytes, &[])).unwrap_err(),
            InvalidIndexEntry
        );
    }
    let mut bytes = entry(b"entry", 0, 0o100777);
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        InvalidIndexEntry
    );
    bytes[24..28].copy_from_slice(&REGULAR.to_be_bytes());
    bytes[60] |= 0x40;
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        InvalidIndexEntry
    );
    bytes[60] = 0x80;
    assert!(parse(&index(1, &bytes, &[])).is_ok());
    *bytes.last_mut().unwrap() = 1;
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        InvalidIndexEntry
    );
    *bytes.last_mut().unwrap() = 0;
    bytes[61] = 4;
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        InvalidIndexEntry
    );
}

#[test]
fn sentinel_names_are_bounded_and_must_agree_with_the_flags() {
    for len in [LONG_PATH - 1, LONG_PATH, MAX_PATH] {
        let bytes = entry(&vec![b'a'; len], 0, REGULAR);
        assert!(parse(&index(1, &bytes, &[])).is_ok());
    }
    let bytes = entry(&vec![b'a'; MAX_PATH + 1], 0, REGULAR);
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        IndexLimitExceeded
    );
    let mut bytes = entry(b"a", 0, REGULAR);
    bytes[60..62].copy_from_slice(&(LONG_PATH as u16).to_be_bytes());
    assert_eq!(
        parse(&index(1, &bytes, &[])).unwrap_err(),
        InvalidIndexEntry
    );
}

#[test]
fn unsupported_index_extensions_and_sparse_modes_fail_closed() {
    let replacement = entry(b"", 0, REGULAR);
    let split = extension(b"link", &[0; 20]);
    assert_eq!(
        parse(&index(1, &replacement, &split)).unwrap_err(),
        SplitIndex
    );
    let sparse = extension(b"sdir", &[]);
    assert_eq!(parse(&index(0, &[], &sparse)).unwrap_err(), SparseIndex);
    assert_eq!(
        parse(&index(1, &entry(b"dir/", 0, 0o040000), &[])).unwrap_err(),
        SparseIndex
    );
    let required = extension(b"abcd", &[]);
    assert_eq!(
        parse(&index(0, &[], &required)).unwrap_err(),
        UnsupportedIndexExtension
    );
}

#[test]
fn optional_extension_boundaries_duplicates_sizes_and_counts_are_checked() {
    let tree = extension(b"TREE", b"opaque cache data");
    let unknown = extension(b"Zzzz", &[]);
    assert!(parse(&index(0, &[], &[tree.clone(), unknown].concat())).is_ok());
    for short in [
        tree[..7].to_vec(),
        tree[..tree.len() - 1].to_vec(),
        [tree.clone(), tree].concat(),
    ] {
        assert_eq!(
            parse(&index(0, &[], &short)).unwrap_err(),
            InvalidIndexExtension
        );
    }
    let mut huge = b"TREE".to_vec();
    huge.extend(u32::MAX.to_be_bytes());
    assert_eq!(
        parse(&index(0, &[], &huge)).unwrap_err(),
        IndexLimitExceeded
    );
    let many = (0..=MAX_EXTENSIONS)
        .flat_map(|i| extension(&[b'Z', i as u8, 0, 0], &[]))
        .collect::<Vec<_>>();
    assert_eq!(
        parse(&index(0, &[], &many)).unwrap_err(),
        IndexLimitExceeded
    );
}

#[test]
fn offset_extensions_validate_real_boundaries_counts_and_header_hash() {
    let a = entry(b"a", 0, REGULAR);
    let b = entry(b"b", 0, REGULAR);
    let entries = [a.clone(), b].concat();
    let table = |second, count| {
        let payload: Vec<_> = [1u32, HEADER as u32, 1, second, count]
            .into_iter()
            .flat_map(u32::to_be_bytes)
            .collect();
        extension(b"IEOT", &payload)
    };
    let valid_table = table((HEADER + a.len()) as u32, 1);
    let trailer = |end: u32| {
        let mut payload = end.to_be_bytes().to_vec();
        payload.extend(Sha1::digest(&valid_table[..8]));
        extension(b"EOIE", &payload)
    };
    let end = (HEADER + entries.len()) as u32;
    let good = [valid_table.clone(), trailer(end)].concat();
    assert!(parse(&index(2, &entries, &good)).is_ok());
    let mut bad_header_hash = good;
    *bad_header_hash.last_mut().unwrap() ^= 1;
    for bad in [
        table(u32::MAX, 1),
        table((HEADER + a.len()) as u32, u32::MAX),
        [valid_table.clone(), trailer(end - 1)].concat(),
        bad_header_hash,
        [trailer(end), extension(b"TREE", &[])].concat(),
    ] {
        assert_eq!(
            parse(&index(2, &entries, &bad)).unwrap_err(),
            InvalidIndexExtension
        );
    }
}

#[test]
#[ignore = "opt-in release benchmark for byte parsing and checksum"]
fn benchmark_index_v2() {
    for count in [100, 1_000, 10_000] {
        let entries: Vec<_> = (0..count)
            .flat_map(|n| entry(format!("file{n:06}").as_bytes(), 0, REGULAR))
            .collect();
        let bytes = index(count, &entries, &[]);
        let mut samples = Vec::new();
        for sample in 0..55 {
            let start = Instant::now();
            black_box(parse(black_box(&bytes)).unwrap());
            if sample >= 5 {
                samples.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        samples.sort_by(f64::total_cmp);
        let median = (samples[24] + samples[25]) / 2.0;
        println!(
            "{count} entries, {} bytes: {median:.3} / {:.3} ms",
            bytes.len(),
            samples[47]
        );
    }

    use crate::git::generated_count;
    let empty = serde_json::json!({});
    let count =
        generated_count::execute(generated_count::Request::empty(), || Ok(10_000), ()).unwrap();
    let mut binding_samples = Vec::new();
    let mut serialization_samples = Vec::new();
    for sample in 0..55 {
        let start = Instant::now();
        for _ in 0..1024 {
            let request = generated_count::Request::validate(black_box(Some(&empty))).unwrap();
            black_box(generated_count::execute(request, || Ok(black_box(10_000)), ()).unwrap());
        }
        let binding_ns = start.elapsed().as_secs_f64() * 1e9 / 1024.0;
        let start = Instant::now();
        for _ in 0..1024 {
            black_box(serde_json::to_vec(black_box(&count)).unwrap());
        }
        let serialization_ns = start.elapsed().as_secs_f64() * 1e9 / 1024.0;
        if sample >= 5 {
            binding_samples.push(binding_ns);
            serialization_samples.push(serialization_ns);
        }
    }
    for (label, samples) in [
        ("generated request and normalization", &mut binding_samples),
        ("compact JSON serialization", &mut serialization_samples),
    ] {
        samples.sort_by(f64::total_cmp);
        println!(
            "{label}: {:.1} / {:.1} ns per call",
            (samples[24] + samples[25]) / 2.0,
            samples[47]
        );
    }
}
