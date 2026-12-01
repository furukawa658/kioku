mod markdown;
mod mcp_v1;
mod store;
mod terminal;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use markdown::NewLesson;
use store::KiokuStore;

#[derive(Debug, Parser)]
#[command(name = "kioku-core", version)]
#[command(about = "Markdown-native automatic memory core for AI coding agents")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Mcp {
        #[arg(long)]
        project_dir: Option<PathBuf>,
    },
    Sync {
        #[arg(long)]
        dir: PathBuf,
    },
    List {
        #[arg(long)]
        dir: PathBuf,
    },
    Search(SearchArgs),
    MatchContext {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        files: Option<String>,
        #[arg(long)]
        command: Option<String>,
        #[arg(long)]
        error: Option<String>,
        #[arg(long, default_value_t = false)]
        json: bool,
    },
    SaveLesson {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "failure")]
        outcome: String,
        #[arg(long)]
        cause: String,
        #[arg(long)]
        lesson: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        evidence: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long = "trigger", action = clap::ArgAction::Append)]
        triggers: Vec<String>,
        #[arg(long = "file", action = clap::ArgAction::Append)]
        files: Vec<String>,
        #[arg(long, default_value = "project")]
        scope: String,
    },
    Invalidate {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        replaced_by: Option<String>,
    },
    TerminalEvent,
    PrepareTerminalLesson,
    SeedGit {
        #[arg(long)]
        workspace_dir: PathBuf,
        #[arg(long)]
        target_dir: PathBuf,
    },
}

#[derive(Debug, Args)]
struct SearchArgs {
    #[arg(long)]
    dir: PathBuf,
    #[arg(long)]
    query: String,
    #[arg(long)]
    concept: Option<String>,
    #[arg(long, default_value_t = 10)]
    limit: usize,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Commands::Mcp { project_dir } => return mcp_v1::serve(project_dir, default_user_dir()),
        Commands::Sync { dir } => {
            let mut store = KiokuStore::open(dir)?;
            let report = store.sync()?;
            println!("{}", serde_json::to_string(&report)?);
        }
        Commands::List { dir } => {
            let mut store = KiokuStore::open(dir)?;
            store.sync()?;
            println!("{}", serde_json::to_string(&store.list_active())?);
        }
        Commands::Search(args) => {
            let mut store = KiokuStore::open(args.dir)?;
            store.sync()?;
            let hits = store.search(&args.query, args.concept.as_deref(), args.limit);
            println!("{}", serde_json::to_string(&hits)?);
        }
        Commands::MatchContext {
            dir,
            files,
            command,
            error,
            json,
        } => {
            let mut store = KiokuStore::open(dir)?;
            store.sync()?;
            let files: Vec<String> = files
                .map(|value| {
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let hits = store.match_context(&files, command.as_deref(), error.as_deref())?;
            if json {
                println!("{}", serde_json::to_string(&hits)?);
            } else {
                for hit in hits {
                    println!("[{}] {}: {}", hit.meta.id, hit.title, hit.lesson);
                }
            }
        }
        Commands::SaveLesson {
            dir,
            title,
            outcome,
            cause,
            lesson,
            evidence,
            source,
            triggers,
            files,
            scope,
        } => {
            let mut store = KiokuStore::open(dir)?;
            let input = NewLesson {
                title: &title,
                outcome: &outcome,
                cause: &cause,
                lesson: &lesson,
                evidence: &evidence,
                triggers: &triggers,
                files: &files,
                scope: &scope,
            };
            let saved = if let Some(source) = source {
                let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
                store.save_unique(&source, &now, input)?.0
            } else {
                store.save(input)?
            };
            println!("{}", serde_json::to_string(&saved)?);
        }
        Commands::Invalidate {
            dir,
            id,
            reason,
            replaced_by,
        } => {
            let mut store = KiokuStore::open(dir)?;
            store.sync()?;
            println!(
                "{{\"archived\":{}}}",
                store.invalidate(&id, &reason, replaced_by.as_deref())?
            );
        }
        Commands::TerminalEvent => {
            let input = terminal::read_json::<terminal::TerminalEventInput>()?;
            println!(
                "{}",
                serde_json::to_string(&terminal::analyze_event(input))?
            );
        }
        Commands::PrepareTerminalLesson => {
            let input = terminal::read_json::<terminal::TerminalLessonInput>()?;
            println!(
                "{}",
                serde_json::to_string(&terminal::prepare_lesson(input))?
            );
        }
        Commands::SeedGit {
            workspace_dir,
            target_dir,
        } => {
            let report = terminal::seed_git(&workspace_dir, &target_dir)?;
            println!("{}", serde_json::to_string(&report)?);
        }
    }
    Ok(())
}

fn default_user_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".kioku")
}
