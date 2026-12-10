use sha2::{Digest, Sha256};
fn main() {
    build_stem_bridge();
    for (name, expected) in [
        (
            "mel_spectrogram.onnx",
            "fdd59e65c515331308e4c8841edf99972deca646bdf6197744c2a5b7755e3de9",
        ),
        (
            "beat_this.onnx",
            "5f810debe53459b559127fb55bbad40035bb47cc567b20e501670f968c770f02",
        ),
    ] {
        let path = format!("assets/beat-this/{name}");
        println!("cargo:rerun-if-changed={path}");
        let bytes = std::fs::read(&path).unwrap_or_else(|_| {
            panic!(
                "Run python3 scripts/fetch-beat-models.py from the repository root before building."
            )
        });
        assert_eq!(
            hex::encode(Sha256::digest(bytes)),
            expected,
            "Model checksum mismatch: {name}"
        );
    }
}

fn build_stem_bridge() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let source = "native/stem_coreml.m";
    println!("cargo:rerun-if-changed={source}");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let object = out.join("stem_coreml.o");
    let arch = if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    assert!(
        std::process::Command::new("xcrun")
            .args([
                "clang",
                "-O2",
                "-fobjc-arc",
                "-mmacosx-version-min=13.0",
                "-arch",
                arch,
                "-c",
                source,
                "-o"
            ])
            .arg(&object)
            .status()
            .expect("Xcode command line tools required")
            .success(),
        "Cannot compile Core ML bridge"
    );
    assert!(
        std::process::Command::new("ar")
            .arg("crs")
            .arg(out.join("libautolight_stem.a"))
            .arg(object)
            .status()
            .expect("ar required")
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=autolight_stem");
    println!("cargo:rustc-link-lib=framework=CoreML");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
