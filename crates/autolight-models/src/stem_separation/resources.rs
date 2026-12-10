use super::Model;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::Path};
type Manifest = BTreeMap<String, BTreeMap<String, String>>;
fn files(model: Model) -> BTreeMap<String, String> {
    let mut manifest: Manifest =
        serde_json::from_str(include_str!("../../assets/stem-models.json"))
            .expect("checked-in stem resource manifest");
    manifest
        .remove(model.file())
        .expect("catalog model resource entry")
}
pub fn artifact_digest(model: Model) -> String {
    let mut hash = Sha256::new();
    for (path, digest) in files(model) {
        hash.update(path);
        hash.update(digest);
    }
    hex::encode(hash.finalize())
}
pub(super) fn validate(
    model: Model,
    root: &Path,
    coreml: bool,
    checkpoint: &dyn Fn() -> Result<(), String>,
) -> Result<(), String> {
    for (path, expected) in files(model) {
        if path.ends_with(".onnx") == coreml {
            continue;
        }
        checkpoint()?;
        let file = std::fs::File::open(root.join(&path)).map_err(|e| {
            format!(
                "Missing {} resource {path}: {e}. Run scripts/setup-stem-models.py",
                model.name()
            )
        })?;
        if hash_reader(file, checkpoint)? != expected {
            return Err(format!(
                "{} resource checksum mismatch: {path}. Run scripts/setup-stem-models.py",
                model.name()
            ));
        }
    }
    Ok(())
}
fn hash_reader(
    mut reader: impl Read,
    checkpoint: &dyn Fn() -> Result<(), String>,
) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        checkpoint()?;
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    checkpoint()?;
    Ok(hex::encode(hash.finalize()))
}

#[cfg(test)]
#[path = "../tests/stem_separation/resources.rs"]
mod tests;
