use clap::{Parser, Subcommand};
use rustkins_activity::repository::{git_root, setup_hook, validate_repository};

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
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Validation RustkinsActivity échouée :\n{error}");
        std::process::exit(1);
    }
}
