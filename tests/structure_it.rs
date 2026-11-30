// SPDX-License-Identifier: GPL-3.0-or-later
use std::{fs, path::Path};

fn rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn src_structure_rules() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rs_files(&src, &mut files);
    assert!(!files.is_empty());
    for f in files {
        let text = fs::read_to_string(&f).unwrap();
        for bad in ["Command::new", "process::Command"] {
            assert!(!text.contains(bad), "{} uses {bad}", f.display());
        }
        if f.starts_with(src.join("core")) {
            for bad in ["cosmic::", "use cosmic"] {
                assert!(!text.contains(bad), "{} uses {bad}", f.display());
            }
        }
    }
}
