use pam_codec::{decode_pam_bytes, encode_pam};
use std::path::{Path, PathBuf};

fn collect_pams(directory: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_pams(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pam"))
        {
            out.push(path);
        }
    }
}

#[test]
fn game_samples_round_trip_byte_for_byte() {
    let root = std::env::var_os("PAM_CODEC_SAMPLE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("sample"));
    if !root.exists() && std::env::var_os("PAM_CODEC_SAMPLE_DIR").is_none() {
        // Published crate archives do not include game assets.
        return;
    }
    let mut samples = Vec::new();
    collect_pams(&root, &mut samples);
    assert!(!samples.is_empty(), "no PAM files under {}", root.display());
    samples.sort();
    for path in samples {
        let bytes = std::fs::read(&path).unwrap();
        let pam = decode_pam_bytes(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut encoded = vec![];
        encode_pam(&pam, &mut encoded).unwrap();
        assert!(
            bytes == encoded,
            "{} differs at byte {}",
            path.display(),
            bytes
                .iter()
                .zip(&encoded)
                .position(|(a, b)| a != b)
                .unwrap_or(bytes.len().min(encoded.len()))
        );
    }
}
