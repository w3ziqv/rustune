// Reuse the local atomic installer. The final archive hash cannot be embedded
// in the executable in that same archive. The updater verifies its own hash.
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=scripts/install.py");
    println!("cargo:rerun-if-changed=scripts/activate-update.py");
    let script = fs::read_to_string("scripts/install.py").unwrap();
    let (library, _) = script
        .split_once("\ndef main():")
        .expect("installer entry point");
    let (before, rest) = library.split_once("def download(").unwrap();
    let (_, after) = rest.split_once("def unpack(").unwrap();
    let common = before
        .lines()
        .filter(|l| !l.starts_with("SHA256 = "))
        .collect::<Vec<_>>()
        .join("\n");
    let activate = fs::read_to_string("scripts/activate-update.py").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("activate.py"),
        format!("{common}\n\ndef unpack({after}\n{activate}"),
    )
    .unwrap();
}
