//! What the test files share: reading a Horizons table, arcseconds, and a cache of frozen traffic that
//! cannot reach the network.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;

/// A program that does not exist, for a `Store` in a test: whatever becomes of nebo's own rules, the test
/// has nothing to fetch with.
pub const NO_CURL: &str = "nebo-tests-do-not-fetch";

/// The frozen traffic of the fixtures laid out as nebo's cache, in a folder of the test's own. The fixture
/// folder itself is never anybody's cache: nothing can then be written into it. Every file is as if fetched
/// this minute, whatever the age of the checkout (a copy keeps its date on some systems and not on others).
pub fn lay_out_cache(cache: &Path) {
    std::fs::create_dir_all(cache).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/traffic");
    let copy = |from: &Path, name: &str| {
        std::fs::copy(from, cache.join(name)).unwrap();
        fetched(&cache.join(name), 0);
    };
    for f in std::fs::read_dir(&fixtures).unwrap().map(|f| f.unwrap().path()) {
        let name = f.file_name().unwrap().to_str().unwrap().to_string();
        if name.starts_with("cad-") || name.starts_with("track-") {
            copy(&f, &name);
        }
    }
    for group in ["stations", "visual"] {
        copy(&fixtures.join("gp.csv"), &format!("gp-{group}.csv"));
    }
}

/// Makes a file in a cache look as if it had been written `minutes` ago.
pub fn fetched(file: &Path, minutes: u64) {
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(60 * minutes);
    std::fs::File::options().write(true).open(file).unwrap().set_modified(then).unwrap();
}

/// That cache in the build's temporary folder (`target/tmp`), under a name of the test's own, read offline;
/// and where it is, to be removed when the test is done.
pub fn frozen_cache(name: &str) -> (nebo::store::Store, std::path::PathBuf) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    lay_out_cache(&root);
    (nebo::store::Store { root: Some(root.clone()), offline: true, timeout: 1, curl: NO_CURL }, root)
}

/// The rows of a Horizons CSV table (a path under tests/fixtures/) as maps from column name to text; the
/// unnamed flag columns get "flag1"..
pub fn table(file: &str) -> Vec<HashMap<String, String>> {
    let path = format!("{}/tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let lines: Vec<&str> = text.lines().collect();
    let soe = lines.iter().position(|l| l.starts_with("$$SOE")).expect("no $$SOE");
    let eoe = lines.iter().position(|l| l.starts_with("$$EOE")).expect("no $$EOE");
    let mut flags = 0;
    let header: Vec<String> = lines[soe - 2]
        .split(',')
        .map(|h| {
            let h = h.trim();
            if h.is_empty() {
                flags += 1;
                format!("flag{flags}")
            } else {
                h.to_string()
            }
        })
        .collect();
    lines[soe + 1..eoe]
        .iter()
        .map(|l| header.iter().cloned().zip(l.split(',').map(|v| v.trim().to_string())).collect())
        .collect()
}

pub fn num(row: &HashMap<String, String>, key: &str) -> f64 {
    row.get(key).unwrap_or_else(|| panic!("no column {key}")).parse().unwrap_or(f64::NAN)
}

pub fn arcsec(rad: f64) -> f64 {
    rad.to_degrees() * 3600.0
}
