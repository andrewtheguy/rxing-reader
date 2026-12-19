//! Golden snapshot of every checked-in fixture under every option
//! combination.
//!
//! The snapshot pins the complete observable result (payload bytes and
//! metadata of every symbol), so an internal change that alters any decode
//! shows up as a diff. After an intended behaviour change, regenerate it with
//! `UPDATE_GOLDEN=1 cargo test -p rxing-reader --test golden` and review the
//! diff.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use common::{Image, Options, decode, describe, fixtures_dir};

const SNAPSHOT: &str = "tests/golden/fixtures.txt";

/// Every image under `tests/fixtures/`, as paths relative to it, sorted.
fn fixture_images() -> Vec<PathBuf> {
    fn visit(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read fixtures dir") {
            let path = entry.expect("read fixtures entry").path();
            if path.is_dir() {
                visit(&path, found);
            } else if matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("png" | "jpg")
            ) {
                found.push(path);
            }
        }
    }
    let root = fixtures_dir();
    let mut found = Vec::new();
    visit(&root, &mut found);
    let mut relative: Vec<PathBuf> = found
        .into_iter()
        .map(|path| path.strip_prefix(&root).expect("under root").to_path_buf())
        .collect();
    relative.sort();
    relative
}

fn render_snapshot() -> String {
    let mut out = String::new();
    for relative in fixture_images() {
        let image = Image::load(&fixtures_dir().join(&relative));
        // Forward slashes on every platform.
        let name = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        writeln!(out, "{name} {}x{}", image.width, image.height).expect("write to string");
        for options in Options::all_combinations() {
            // The order in which symbols are reported is not part of the
            // contract; sort so the snapshot does not depend on it.
            let mut symbols: Vec<String> = decode(&image, options).iter().map(describe).collect();
            symbols.sort();
            writeln!(out, "  {}: {} symbol(s)", options.label(), symbols.len())
                .expect("write to string");
            for symbol in symbols {
                writeln!(out, "    {symbol}").expect("write to string");
            }
        }
    }
    out
}

#[test]
fn fixtures_decode_exactly_as_recorded() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    let actual = render_snapshot();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::write(&path, &actual).expect("write snapshot");
        return;
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .replace("\r\n", "\n");
    if actual != expected {
        let first_difference = actual
            .lines()
            .zip(expected.lines())
            .position(|(a, e)| a != e)
            .map_or_else(
                || "the snapshots differ in length".to_owned(),
                |line| {
                    format!(
                        "first difference at line {}:\n  recorded: {}\n  actual:   {}",
                        line + 1,
                        expected.lines().nth(line).unwrap_or_default(),
                        actual.lines().nth(line).unwrap_or_default()
                    )
                },
            );
        panic!(
            "decode results differ from {SNAPSHOT}; {first_difference}\n\
             rerun with UPDATE_GOLDEN=1 to record the new results if the change is intended"
        );
    }
}
