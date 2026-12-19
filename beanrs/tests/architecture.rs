//! Checks the code against the effects diagram in `docs/architecture/effects.toml`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
struct Diagram {
    effects: BTreeMap<String, Vec<String>>,
    modules: BTreeMap<String, Module>,
    binary: Binary,
}

#[derive(Deserialize)]
struct Module {
    uses: Vec<String>,
    effects: Vec<String>,
}

#[derive(Deserialize)]
struct Binary {
    path: String,
    effects: Vec<String>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn diagram() -> Diagram {
    let text = fs::read_to_string(root().join("docs/architecture/effects.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}

/// Code lines of a file, without comment lines.
fn code_lines(path: &Path) -> Vec<(usize, String)> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
        .map(|(i, l)| (i + 1, l.to_owned()))
        .collect()
}

/// Files of a module: `src/<name>.rs` and everything under `src/<name>/`.
fn module_files(name: &str) -> Vec<PathBuf> {
    let src = root().join("beanrs/src");
    let mut files = rust_files(&src.join(name));
    let single = src.join(format!("{name}.rs"));
    if single.exists() {
        files.push(single);
    }
    files
}

fn effect_violations(diagram: &Diagram, files: &[PathBuf], allowed: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for file in files {
        for (line, text) in code_lines(file) {
            for (effect, patterns) in &diagram.effects {
                let hit = patterns.iter().any(|p| text.contains(p.as_str()));
                if hit && !allowed.contains(effect) {
                    found.push(format!(
                        "{}:{line}: effect `{effect}` is not allowed here",
                        file.display()
                    ));
                }
            }
        }
    }
    found
}

fn use_violations(name: &str, module: &Module, all: &[&String], files: &[PathBuf]) -> Vec<String> {
    let mut found = Vec::new();
    for file in files {
        for (line, text) in code_lines(file) {
            for other in all.iter().filter(|o| o.as_str() != name) {
                let used = text.contains(&format!("crate::{other}"));
                if used && !module.uses.contains(other) {
                    found.push(format!(
                        "{}:{line}: `{name}` must not use `{other}`",
                        file.display()
                    ));
                }
            }
        }
    }
    found
}

#[test]
fn library_modules_use_only_the_modules_and_effects_in_the_diagram() {
    let d = diagram();
    let names: Vec<&String> = d.modules.keys().collect();
    let mut problems = Vec::new();
    for (name, module) in &d.modules {
        let files = module_files(name);
        problems.extend(effect_violations(&d, &files, &module.effects));
        problems.extend(use_violations(name, module, &names, &files));
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn every_library_module_is_in_the_diagram() {
    let d = diagram();
    let src = root().join("beanrs/src");
    let mut missing = Vec::new();
    for entry in fs::read_dir(&src).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let is_module = path.is_dir() || name != "lib";
        if is_module && !d.modules.contains_key(&name) {
            missing.push(name);
        }
    }
    assert!(
        missing.is_empty(),
        "modules missing from effects.toml: {missing:?}"
    );
}

#[test]
fn the_crate_root_has_no_effects() {
    let d = diagram();
    let problems = effect_violations(&d, &[root().join("beanrs/src/lib.rs")], &[]);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn the_binary_has_only_its_listed_effects() {
    let d = diagram();
    let files = rust_files(&root().join(&d.binary.path));
    let problems = effect_violations(&d, &files, &d.binary.effects);
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn the_diagram_has_no_cycles() {
    let d = diagram();
    let order: Vec<&String> = d.modules.keys().collect();
    for (name, module) in &d.modules {
        for used in &module.uses {
            assert!(
                d.modules.contains_key(used),
                "{name} uses unknown module {used}"
            );
            let back = d.modules[used].uses.contains(name);
            assert!(!back, "cycle between {name} and {used}");
        }
    }
    assert!(!order.is_empty());
}
