use clap::{Parser, Subcommand};
use rustkins_activity::drafts::{section_sha256, Change, CreateInput, DraftStore};
use rustkins_activity::publication::Publisher;
use rustkins_activity::repository::{git_root, setup_hook, validate_repository};
use rustkins_activity::validation::parse_document;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Parser)]
#[command(
    name = "rustkins-activity",
    about = "Validation locale du journal RustkinsActivity"
)]
struct Cli {
    /// Configuration commune installée par RustkinsSkills.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Valide toutes les activités du working tree, ou l'index Git avec --staged.
    Validate {
        #[arg(
            long,
            help = "Vérifier les fichiers indexés, pas les fichiers non indexés"
        )]
        staged: bool,
    },
    /// Configure core.hooksPath=.githooks dans ce clone Git.
    Setup,
    /// Publie un brouillon conservé hors du clone sur origin/main.
    Publish {
        #[arg(long)]
        drafts_dir: Option<PathBuf>,
        operation_id: String,
    },
    /// Reprend les transactions interrompues dans ce clone.
    Recover {
        #[arg(long)]
        drafts_dir: Option<PathBuf>,
    },
    /// Recherche les brouillons locaux et les activités publiées du profil.
    Discover {
        #[arg(long)]
        drafts_dir: Option<PathBuf>,
        #[arg(long)]
        profile: Option<String>,
    },
    /// Prépare une création depuis un fichier JSON CreateInput.
    PrepareCreate {
        #[arg(long)]
        drafts_dir: Option<PathBuf>,
        #[arg(long)]
        input: PathBuf,
    },
    /// Prépare un patch ciblé depuis {"path": "activities/...", "changes": [...]}.
    PreparePatch {
        #[arg(long)]
        drafts_dir: Option<PathBuf>,
        #[arg(long)]
        input: PathBuf,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchInput {
    path: String,
    changes: Vec<Change>,
}

#[derive(Default, Deserialize)]
struct ActivityConfig {
    drafts_dir: Option<PathBuf>,
    profile: Option<String>,
    author: Option<String>,
}

fn config_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .ok_or("répertoire personnel introuvable ; fournir --config")?;
    Ok(PathBuf::from(home).join(".rustkins-skills/config.json"))
}

fn read_config(path: &Path, required: bool) -> Result<ActivityConfig, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("configuration {} invalide : {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !required => {
            Ok(ActivityConfig::default())
        }
        Err(error) => Err(format!("configuration {} : {error}", path.display())),
    }
}

fn resolve_drafts_dir(
    explicit: Option<PathBuf>,
    config: &ActivityConfig,
) -> Result<PathBuf, String> {
    explicit
        .or_else(|| config.drafts_dir.clone())
        .ok_or_else(|| "drafts_dir absent de la configuration ; fournir --drafts-dir".into())
}

fn configured_identity(
    request: &mut Value,
    field: &str,
    configured: Option<&str>,
) -> Result<(), String> {
    let object = request
        .as_object_mut()
        .ok_or("le fichier de création doit contenir un objet JSON")?;
    match (object.get(field), configured) {
        (Some(Value::String(actual)), Some(expected)) if actual != expected => Err(format!(
            "{field} ne correspond pas à la configuration locale"
        )),
        (None, Some(value)) => {
            object.insert(field.into(), Value::String(value.into()));
            Ok(())
        }
        (None, None) => Err(format!("{field} absent du fichier et de la configuration")),
        _ => Ok(()),
    }
}

fn git(root: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))?;
    if !output.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn refresh(root: &std::path::Path) -> Result<(), String> {
    git(root, &["fetch", "origin", "main"])?;
    Ok(())
}

fn remote_activity(root: &std::path::Path, path: &str) -> Result<String, String> {
    if !path.starts_with("activities/") || !path.ends_with(".md") || path.contains("..") {
        return Err("chemin d'activité invalide".into());
    }
    git(root, &["show", &format!("origin/main:{path}")])
}

fn activity_json(path: &str, content: &str) -> Result<Value, String> {
    let activity = parse_document(content)?;
    let sections = activity
        .sections
        .iter()
        .map(|(name, text)| {
            (
                name.clone(),
                json!({"text": text, "sha256": section_sha256(text)}),
            )
        })
        .collect::<serde_json::Map<String, Value>>();
    Ok(json!({"path": path, "metadata": activity.metadata, "sections": sections}))
}

fn run() -> Result<(), String> {
    let args = Cli::parse();
    let root = git_root()?;
    let config = if matches!(&args.command, Commands::Validate { .. } | Commands::Setup) {
        ActivityConfig::default()
    } else {
        let explicit = args.config.is_some();
        read_config(&config_path(args.config)?, explicit)?
    };
    match args.command {
        Commands::Validate { staged } => {
            let count = validate_repository(&root, staged)?;
            println!(
                "Validation OK : {count} activité(s) {}.",
                if staged {
                    "indexée(s)"
                } else {
                    "dans le working tree"
                }
            );
        }
        Commands::Setup => {
            setup_hook(&root)?;
            println!("Hook pré-commit activé pour ce clone (core.hooksPath=.githooks).");
        }
        Commands::Publish {
            drafts_dir,
            operation_id,
        } => {
            let drafts_dir = resolve_drafts_dir(drafts_dir, &config)?;
            let commit = Publisher::new(&root, &drafts_dir)
                .map_err(|e| e.to_string())?
                .publish(&operation_id)
                .map_err(|e| e.to_string())?;
            println!("Publication confirmée sur origin/main : {commit}");
        }
        Commands::Recover { drafts_dir } => {
            let drafts_dir = resolve_drafts_dir(drafts_dir, &config)?;
            let recovered = Publisher::new(&root, &drafts_dir)
                .map_err(|e| e.to_string())?
                .recover()
                .map_err(|e| e.to_string())?;
            for (id, commit) in &recovered {
                println!("{id} : publié sur origin/main ({commit})");
            }
            println!("{} transaction(s) récupérée(s).", recovered.len());
        }
        Commands::Discover {
            drafts_dir,
            profile,
        } => {
            let drafts_dir = resolve_drafts_dir(drafts_dir, &config)?;
            let profile = profile
                .or_else(|| config.profile.clone())
                .ok_or("profile absent de la configuration ; fournir --profile")?;
            if !["Timothy", "Alexis", "Loick"].contains(&profile.as_str()) {
                return Err("profile attendu : Timothy, Alexis ou Loick".into());
            }
            let store = DraftStore::new(&drafts_dir, &root).map_err(|e| e.to_string())?;
            // Read remote state without changing the shared working tree or main branch.
            refresh(&root)?;
            let paths = git(
                &root,
                &[
                    "ls-tree",
                    "-r",
                    "--name-only",
                    "origin/main",
                    "--",
                    "activities/",
                ],
            )?;
            let mut activities = Vec::new();
            for path in paths.lines().filter(|p| p.ends_with(".md")) {
                let content = remote_activity(&root, path)?;
                let item = activity_json(path, &content)?;
                if item["metadata"]["profile"] == profile {
                    activities.push(item);
                }
            }
            let mut drafts = Vec::new();
            for draft in store.list().map_err(|e| e.to_string())? {
                let content = draft
                    .content()
                    .map(|c| activity_json(&draft.operation.path, c))
                    .transpose()?;
                let belongs = content
                    .as_ref()
                    .map(|c| c["metadata"]["profile"] == profile)
                    .unwrap_or_else(|| {
                        draft.operation.path.split('/').nth(3) == Some(profile.as_str())
                    });
                if belongs {
                    drafts.push(json!({"operation": draft.operation, "content": content}));
                }
            }
            println!(
                "{}",
                json!({"profile": profile, "drafts": drafts, "activities": activities})
            );
        }
        Commands::PrepareCreate { drafts_dir, input } => {
            let drafts_dir = resolve_drafts_dir(drafts_dir, &config)?;
            let data = fs::read(&input).map_err(|e| format!("{}: {e}", input.display()))?;
            let mut data: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            configured_identity(&mut data, "profile", config.profile.as_deref())?;
            configured_identity(&mut data, "author", config.author.as_deref())?;
            let request: CreateInput = serde_json::from_value(data).map_err(|e| e.to_string())?;
            let store = DraftStore::new(&drafts_dir, &root).map_err(|e| e.to_string())?;
            let draft = store.prepare_create(request).map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string(&draft.operation).map_err(|e| e.to_string())?
            );
        }
        Commands::PreparePatch { drafts_dir, input } => {
            let drafts_dir = resolve_drafts_dir(drafts_dir, &config)?;
            let data = fs::read(&input).map_err(|e| format!("{}: {e}", input.display()))?;
            let request: PatchInput = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            refresh(&root)?;
            let content = remote_activity(&root, &request.path)?;
            let store = DraftStore::new(&drafts_dir, &root).map_err(|e| e.to_string())?;
            let draft = store
                .prepare_patch(&request.path, &content, request.changes)
                .map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::to_string(&draft.operation).map_err(|e| e.to_string())?
            );
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Validation RustkinsActivity échouée :\n{error}");
        std::process::exit(1);
    }
}
