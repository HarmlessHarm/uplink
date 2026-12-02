//! The example manifests in schema/examples must pass (valid/) or fail (invalid/) the app's checks.

use std::path::Path;
use uplink_core::sync::load_manifest;

fn files(dir: &str) -> Vec<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schema/examples")
        .join(dir);
    let mut out: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    assert!(!out.is_empty());
    out
}

#[test]
fn valid_examples_load() {
    for f in files("valid") {
        load_manifest(&f).unwrap_or_else(|e| panic!("{}: {e:#}", f.display()));
    }
}

#[test]
fn invalid_examples_are_refused() {
    for f in files("invalid") {
        assert!(
            load_manifest(&f).is_err(),
            "{} should be refused",
            f.display()
        );
    }
}
