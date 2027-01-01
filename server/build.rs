use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=CLASH_BOT_NN_PATH");
    if env::var_os("CARGO_FEATURE_BOT_NN").is_none() {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let dst = out_dir.join("cocvn_default.cocvn");

    let src = if let Ok(custom) = env::var("CLASH_BOT_NN_PATH") {
        PathBuf::from(custom)
    } else {
        manifest_dir.join("../train-runs/gen6/v1/cocvn_gen6.cocvn")
    };
    println!("cargo:rerun-if-changed={}", src.display());

    let bytes = fs::read(&src).unwrap_or_else(|err| {
        panic!(
            "feature `bot-nn` enabled, but could not read COCVN weights at {}: {err}. \
             Set CLASH_BOT_NN_PATH or fetch v1/cocvn_gen6.cocvn from boardgamers/clash-ai-v1.",
            src.display()
        )
    });
    assert!(
        bytes.starts_with(b"COCVN"),
        "invalid COCVN weights file at {}",
        src.display()
    );
    fs::write(&dst, bytes).expect("write embedded cocvn_default.cocvn into OUT_DIR");
}
