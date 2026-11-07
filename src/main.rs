use clap::{Parser, Subcommand};
use rustkins_activity::publication::Publisher;
use rustkins_activity::repository::{git_root, setup_hook, validate_repository};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rustkins-activity",
    about = "Validation locale du journal RustkinsActivity"
)]
struct Cli {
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
        drafts_dir: PathBuf,
        operation_id: String,
    },
    /// Reprend les transactions interrompues dans ce clone.
    Recover {
        #[arg(long)]
        drafts_dir: PathBuf,
    },
}

fn run() -> Result<(), String> {
    let args = Cli::parse();
    let root = git_root()?;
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
            let commit = Publisher::new(&root, &drafts_dir)
                .map_err(|e| e.to_string())?
                .publish(&operation_id)
                .map_err(|e| e.to_string())?;
            println!("Publication confirmée sur origin/main : {commit}");
        }
        Commands::Recover { drafts_dir } => {
            let recovered = Publisher::new(&root, &drafts_dir)
                .map_err(|e| e.to_string())?
                .recover()
                .map_err(|e| e.to_string())?;
            for (id, commit) in &recovered {
                println!("{id} : publié sur origin/main ({commit})");
            }
            println!("{} transaction(s) récupérée(s).", recovered.len());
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
