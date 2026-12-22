//! Embeds every `locales/<language>/*.ftl` file, so the catalog is part of the binary and a new
//! file needs no table of its own.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    // Asked as the script runs: `env!` would keep the folder of the checkout that compiled it, and
    // checkouts can share one build folder.
    let crate_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let root = crate_dir.join("locales");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = vec![];
    for lang in std::fs::read_dir(&root).expect("locales/") {
        let lang = lang.expect("locales entry").path();
        if !lang.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", lang.display());
        for file in std::fs::read_dir(&lang).expect("a language's folder") {
            let file = file.expect("a catalog file").path();
            if file.extension().is_some_and(|e| e == "ftl") {
                println!("cargo:rerun-if-changed={}", file.display());
                files.push((
                    lang.file_name().unwrap().to_string_lossy().into_owned(),
                    file.file_name().unwrap().to_string_lossy().into_owned(),
                    file,
                ));
            }
        }
    }
    files.sort();
    let mut out = String::from("/// (language, file, text) for every catalog file.\n");
    out.push_str("pub static FILES: &[(&str, &str, &str)] = &[\n");
    for (lang, name, path) in files {
        writeln!(
            out,
            "    ({lang:?}, {name:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("catalog.rs");
    std::fs::write(dest, out).unwrap();
}
