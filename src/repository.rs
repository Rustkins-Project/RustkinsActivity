use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use walkdir::WalkDir;

use crate::validation::{compile_schema, parse_document, validate_document, validate_update};

fn git_output(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("impossible d'exécuter git : {error}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "git {} a échoué : {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn git_optional(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("git").args(args).current_dir(root).output().ok()?;
    output.status.success().then_some(output.stdout)
}

pub fn git_root() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let output = git_output(&cwd, &["rev-parse", "--show-toplevel"])?;
    let root = String::from_utf8(output).map_err(|error| error.to_string())?;
    Ok(PathBuf::from(root.trim_end()))
}

fn paths_from_nul(bytes: Vec<u8>) -> Result<Vec<String>, String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| {
            String::from_utf8(part.to_vec())
                .map_err(|_| "chemin Git non UTF-8 non pris en charge".to_owned())
        })
        .collect()
}

fn indexed_content(root: &Path, path: &str) -> Result<String, String> {
    let bytes = git_output(root, &["show", &format!(":{path}")])?;
    String::from_utf8(bytes).map_err(|error| format!("{path} : UTF-8 invalide : {error}"))
}

fn worktree_content(root: &Path, path: &str) -> Result<String, String> {
    fs::read_to_string(root.join(path))
        .map_err(|error| format!("{path} : lecture impossible : {error}"))
}

fn indexed_paths(root: &Path) -> Result<Vec<String>, String> {
    if !git_output(root, &["ls-files", "-u", "-z", "--", "activities/"])?.is_empty() {
        return Err("index Git non fusionné : résoudre le conflit avant validation".into());
    }
    let deleted_or_renamed = paths_from_nul(git_output(
        root,
        &[
            "diff", "--cached", "--name-only", "-z", "--find-renames",
            "--diff-filter=DR", "--", "activities/",
        ],
    )?)?;
    let removed: Vec<&str> = deleted_or_renamed
        .iter()
        .map(String::as_str)
        .filter(|path| path.ends_with(".md"))
        .collect();
    if !removed.is_empty() {
        return Err(format!(
            "la suppression ou le déplacement d'une activité n'est pas permis : {}",
            removed.join(", ")
        ));
    }
    let tracked = paths_from_nul(git_output(
        root,
        &["ls-files", "--cached", "-z", "--", "activities/"],
    )?)?;
    Ok(tracked.into_iter().filter(|name| name.ends_with(".md")).collect())
}

fn working_paths(root: &Path) -> Result<Vec<String>, String> {
    let base = root.join("activities");
    if !base.is_dir() {
        return Err("répertoire activities/ introuvable".into());
    }
    let mut paths = Vec::new();
    for entry in WalkDir::new(&base) {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().is_file() || entry.path().extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| error.to_string())?
            .to_str()
            .ok_or_else(|| "chemin non UTF-8 non pris en charge".to_owned())?
            .replace('\\', "/");
        paths.push(relative);
    }
    paths.sort();
    Ok(paths)
}

pub fn validate_repository(root: &Path, staged: bool) -> Result<usize, String> {
    let schema_text = if staged {
        indexed_content(root, "schemas/activity.schema.json")?
    } else {
        worktree_content(root, "schemas/activity.schema.json")?
    };
    let schema: Value =
        serde_json::from_str(&schema_text).map_err(|error| format!("JSON Schema invalide : {error}"))?;
    let validator = compile_schema(&schema)?;

    let paths = if staged { indexed_paths(root)? } else { working_paths(root)? };
    let mut errors = Vec::new();
    let mut seen_ids: HashMap<String, String> = HashMap::new();

    for path in &paths {
        let text = if staged {
            indexed_content(root, path)
        } else {
            worktree_content(root, path)
        };
        let text = match text {
            Ok(text) => text,
            Err(error) => {
                errors.push(error);
                continue;
            }
        };
        match validate_document(path, &text, &validator) {
            Err(problem) => errors.extend(problem.into_iter().map(|error| format!("{path} : {error}"))),
            Ok(activity) => {
                if let Some(id) = activity.field("id") {
                    if let Some(existing) = seen_ids.insert(id.to_owned(), path.clone()) {
                        errors.push(format!("{path} : ID {id} déjà utilisé dans {existing}"));
                    }
                }
                if staged {
                    let reference = format!("HEAD:{path}");
                    if let Some(previous) = git_optional(root, &["show", &reference]) {
                        match String::from_utf8(previous) {
                            Ok(old_content) => {
                                match parse_document(&old_content) {
                                    Ok(old) => errors.extend(validate_update(
                                        &old, &activity, &old_content, &text,
                                    ).into_iter().map(|error| format!("{path} : {error}"))),
                                    Err(error) => errors.push(format!(
                                        "{path} : ancienne fiche illisible : {error}"
                                    )),
                                }
                            }
                            Err(error) => errors.push(format!("{path} : ancien fichier non UTF-8 : {error}")),
                        }
                    }
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(paths.len())
    } else {
        Err(errors.join("\n"))
    }
}

/// Installs the checked-in shell hook without replacing a pre-existing hooks configuration.
pub fn setup_hook(root: &Path) -> Result<(), String> {
    if !root.join(".githooks/pre-commit").is_file() {
        return Err("hook .githooks/pre-commit introuvable".into());
    }
    let current = git_optional(root, &["config", "--local", "--get", "core.hooksPath"])
        .map(|text| String::from_utf8_lossy(&text).trim().to_owned());
    if let Some(existing) = current.as_deref() {
        if existing != ".githooks" {
            return Err(format!(
                "core.hooksPath vaut déjà {existing:?} ; aucun hook existant n'a été remplacé"
            ));
        }
    }
    git_output(root, &["config", "--local", "core.hooksPath", ".githooks"])?;
    Ok(())
}
