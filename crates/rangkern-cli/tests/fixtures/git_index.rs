pub fn index(mixed: bool) -> Vec<u8> {
    let mut bytes = b"DIRC\0\0\0\x02\0\0\0\0".to_vec();
    if mixed {
        bytes[11] = 7;
        let entries: [(&[u8], u16, u32); 7] = [
            (b"a", 0, 0o100644),
            (b"b", 1, 0o100644),
            (b"b", 2, 0o100755),
            (b"b", 3, 0o100644),
            (b"link", 0, 0o120000),
            (b"sub", 0, 0o160000),
            (b"\xff", 0, 0o100644),
        ];
        for (path, stage, mode) in entries {
            let mut entry = [0u8; 62];
            entry[24..28].copy_from_slice(&mode.to_be_bytes());
            entry[40..60].fill(1);
            let flags = (stage << 12) | path.len() as u16;
            entry[60..62].copy_from_slice(&flags.to_be_bytes());
            bytes.extend(entry);
            bytes.extend(path);
            bytes.extend([0; 8].into_iter().take(8 - (entry.len() + path.len()) % 8));
        }
        // SHA-1 generated independently with Python hashlib.
        bytes.extend([
            141, 249, 230, 72, 116, 12, 139, 15, 57, 5, 180, 19, 219, 150, 170, 7, 44, 249, 158, 67,
        ]);
    } else {
        bytes.extend([
            57, 216, 144, 19, 158, 229, 53, 108, 126, 245, 114, 33, 108, 235, 205, 39, 170, 65,
            249, 223,
        ]);
    }
    bytes
}
