mod model;
mod store;
mod view;

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{ArgAction, ArgGroup, Parser, Subcommand};
use model::Kind;
use store::Store;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Manage your proposal drafts.
    #[command(subcommand)]
    Draft(DraftCommand),
    /// Manage the systems on both axes of a draft.
    #[command(subcommand)]
    System(SystemCommand),
    /// Record and revise proposed changes.
    #[command(subcommand)]
    Change(ChangeCommand),
}

#[derive(Subcommand)]
enum DraftCommand {
    /// Create an empty draft.
    Create { name: String },
    /// Create or overwrite a draft with its complete saved JSON.
    Set {
        name: String,
        /// Supply the draft JSON, or use - to read from standard input.
        #[arg(long)]
        json: String,
    },
    /// List draft names.
    List,
    /// Show the matrix, or read the changes for one system pair.
    Show {
        name: String,
        /// List change IDs and statements for either ordering of two systems.
        #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
        pair: Option<Vec<String>>,
    },
    /// Give a draft a new name.
    Rename { name: String, new: String },
    /// Delete a draft and all its entries.
    Delete { name: String },
}

#[derive(Subcommand)]
enum SystemCommand {
    /// Add a system to both axes.
    Add { draft: String, name: String },
    /// List systems in a draft.
    List { draft: String },
    /// Rename a system and preserve its change entries.
    Rename {
        draft: String,
        old: String,
        new: String,
    },
    /// Delete a system that has no change entries.
    Delete { draft: String, name: String },
}

#[derive(Subcommand)]
enum ChangeCommand {
    /// Record a proposed change and print its ID.
    Add {
        draft: String,
        system_a: String,
        system_b: String,
        kind: Kind,
        text: String,
    },
    /// Revise an entry by ID, preserving any omitted fields.
    #[command(group(ArgGroup::new("fields").required(true).multiple(true).args(["text", "kind", "pair"])))]
    Edit {
        draft: String,
        id: String,
        /// Replace the statement.
        #[arg(long)]
        text: Option<String>,
        /// Move the entry to another change kind.
        #[arg(long)]
        kind: Option<Kind>,
        /// Move the entry to another system pair.
        #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
        pair: Option<Vec<String>>,
    },
    /// Withdraw an entry from the draft.
    Delete { draft: String, id: String },
}

fn run(command: Command, out: &mut impl Write) -> Result<()> {
    let store = Store::open()?;
    match command {
        Command::Draft(command) => match command {
            DraftCommand::Create { name } => store.create(&name)?,
            DraftCommand::Set { name, json } => {
                let json = if json == "-" {
                    io::read_to_string(io::stdin().lock()).context("read draft JSON from stdin")?
                } else {
                    json
                };
                store.set_json(&name, &json)?;
            }
            DraftCommand::List => {
                for name in store.list()? {
                    writeln!(out, "{name}")?;
                }
            }
            DraftCommand::Show { name, pair } => {
                let draft = store.load(&name)?;
                let display = match pair {
                    Some(systems) => view::pair(&name, &draft, &systems[0], &systems[1])?,
                    None => view::matrix(&name, &draft),
                };
                write!(out, "{display}")?;
            }
            DraftCommand::Rename { name, new } => store.rename(&name, &new)?,
            DraftCommand::Delete { name } => store.delete(&name)?,
        },
        Command::System(command) => match command {
            SystemCommand::Add { draft, name } => {
                store.update(&draft, |draft| draft.add_system(&name))?;
            }
            SystemCommand::List { draft } => {
                for name in store.load(&draft)?.systems {
                    writeln!(out, "{name}")?;
                }
            }
            SystemCommand::Rename { draft, old, new } => {
                store.update(&draft, |draft| draft.rename_system(&old, &new))?;
            }
            SystemCommand::Delete { draft, name } => {
                store.update(&draft, |draft| draft.delete_system(&name))?;
            }
        },
        Command::Change(command) => match command {
            ChangeCommand::Add {
                draft,
                system_a,
                system_b,
                kind,
                text,
            } => {
                let id = store.update(&draft, |draft| {
                    draft.add_change(&system_a, &system_b, kind, &text)
                })?;
                writeln!(out, "{id}")?;
            }
            ChangeCommand::Edit {
                draft,
                id,
                text,
                kind,
                pair,
            } => {
                let pair = pair.as_ref().map(|p| (p[0].as_str(), p[1].as_str()));
                store.update(&draft, |draft| {
                    draft.edit_change(&id, text.as_deref(), kind, pair)
                })?;
            }
            ChangeCommand::Delete { draft, id } => {
                store.update(&draft, |draft| draft.delete_change(&id))?;
            }
        },
    }
    Ok(())
}

fn main() -> ExitCode {
    let command = Cli::parse().command;
    match run(command, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err)
            if err
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("ashtray: {err:#}");
            ExitCode::FAILURE
        }
    }
}
