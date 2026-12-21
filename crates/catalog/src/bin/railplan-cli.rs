//! Small command-line helper for catalogues.
//!
//!   railplan-cli list <file.xtp>              parts with their end poses
//!   railplan-cli check <dir>                  parse every .xtp in a folder
//!   railplan-cli gen-trix <marklin.xtp> <out> generate the Trix C file

use catalog::{Catalog, trix};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list", file] => list(Path::new(file)),
        ["check", dir] => check(Path::new(dir)),
        ["gen-trix", src, dst] => gen_trix(Path::new(src), Path::new(dst)),
        _ => {
            eprintln!("usage: railplan-cli list <file.xtp> | check <dir> | gen-trix <marklin.xtp> <out.xtp>");
            ExitCode::FAILURE
        }
    }
}

fn list(file: &Path) -> ExitCode {
    match Catalog::load(file) {
        Ok(cat) => {
            println!("{} — {} pièces", cat.name, cat.parts.len());
            for p in &cat.parts {
                let ends: Vec<String> = p
                    .ends
                    .iter()
                    .map(|e| format!("({:.1},{:.1} {:.1}°)", e.pos.x, e.pos.y, e.heading.to_degrees()))
                    .collect();
                println!("{:<8} {:<10?} {:<45} {}", p.article, p.kind, p.description, ends.join(" "));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {e}", file.display());
            ExitCode::FAILURE
        }
    }
}

fn check(dir: &Path) -> ExitCode {
    let mut files = 0;
    let mut parts = 0;
    let mut skipped = 0;
    let mut empty = 0;
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries.iter().filter(|p| p.extension().is_some_and(|e| e == "xtp")) {
        files += 1;
        match Catalog::load(path) {
            Ok(c) => {
                parts += c.parts.len();
                skipped += c.skipped.len();
            }
            Err(_) => empty += 1,
        }
    }
    println!("{files} fichiers, {parts} pièces, {skipped} pièces ignorées, {empty} fichiers sans voie");
    ExitCode::SUCCESS
}

fn gen_trix(src: &Path, dst: &Path) -> ExitCode {
    let text = match std::fs::read(src) {
        Ok(b) => catalog::decode(&b),
        Err(e) => {
            eprintln!("{}: {e}", src.display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(dst, trix::derive_trix_c(&text)) {
        eprintln!("{}: {e}", dst.display());
        return ExitCode::FAILURE;
    }
    println!("écrit {}", dst.display());
    ExitCode::SUCCESS
}
