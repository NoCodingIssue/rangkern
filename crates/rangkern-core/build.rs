use std::{env, fs, path::PathBuf};

use sha2::{Digest, Sha256};

fn main() {
    // This allowlist is explicit. The build never loads a bundle or follows
    // paths from its inventory. Compile the exact bytes checked here.
    const SOURCE: &str = "src/registered/git_index_count.rs";
    const INVENTORY: &str = "registered-native.sha256";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed={INVENTORY}");
    let bytes = fs::read(SOURCE).expect("read reviewed native source");
    let pinned = fs::read_to_string(INVENTORY).expect("read native source inventory");
    let actual = format!("{:x}  {SOURCE}\n", Sha256::digest(&bytes));
    assert!(
        pinned == actual,
        "reviewed native source integrity mismatch"
    );
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    fs::write(output.join("registered_git_index_count.rs"), bytes).expect("write checked source");
}
