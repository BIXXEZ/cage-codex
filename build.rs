use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(base, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                let rel_norm = rel.to_string_lossy().replace('\\', "/");
                out.push((rel_norm, path));
            }
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist_dir = manifest_dir.join("frontend").join("dist");
    println!("cargo:rerun-if-changed={}", dist_dir.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_file = out_dir.join("embedded_frontend.rs");

    let mut files = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
    }

    let mut code = String::from("pub fn get(rel: &str) -> Option<&'static [u8]> {\n    match rel {\n");
    for (rel_norm, abs_path) in &files {
        println!("cargo:rerun-if-changed={}", abs_path.display());
        let abs_str = abs_path.to_string_lossy().into_owned();
        code.push_str(&format!(
            "        {:?} => Some(include_bytes!({:?})),\n",
            rel_norm, abs_str
        ));
    }
    code.push_str("        _ => None,\n    }\n}\n");

    fs::write(&target_file, code).expect("write embedded_frontend.rs");
}
