mod model;
mod output;
mod search;
mod store;
mod view;

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{ArgAction, ArgGroup, Parser, Subcommand};
use model::{Draft, Kind, Matrix, Observation};
use store::Store;
use view::ShowMatrix;

#[derive(Parser)]
#[command(version, about, max_term_width = usize::from(output::MAX_WIDTH))]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Browse saved drafts and observations, or find matching entries.
    Search(search::Search),
    /// Manage your proposal drafts.
    #[command(subcommand)]
    Draft(DocumentCommand),
    /// Record connections between systems.
    #[command(subcommand)]
    Observation(ObservationCommand),
    /// Manage the systems on both axes of a draft.
    #[command(subcommand)]
    System(SystemCommand),
    /// Record and revise proposed changes.
    #[command(subcommand)]
    Change(ChangeCommand),
}

#[derive(Subcommand)]
enum ObservationCommand {
    #[command(flatten)]
    Document(DocumentCommand),
    /// Manage the systems on both axes of an observation.
    #[command(subcommand)]
    System(SystemCommand),
    /// Record and revise connections between systems.
    #[command(subcommand)]
    Connection(ConnectionCommand),
}

#[derive(Subcommand)]
enum DocumentCommand {
    /// Create an empty matrix.
    Create { name: String },
    /// Create or replace a matrix with its complete saved JSON.
    Set {
        name: String,
        /// Supply the saved JSON, or use - to read from standard input.
        #[arg(long)]
        json: String,
    },
    /// List saved matrix names.
    List,
    /// Show the overview, or read the entries for one system pair.
    Show {
        name: String,
        /// List IDs and statements for either ordering of two systems.
        #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
        pair: Option<Vec<String>>,
    },
    /// Give the matrix a new name.
    Rename { name: String, new: String },
    /// Delete the matrix and all its entries.
    Delete { name: String },
}

#[derive(Subcommand)]
enum SystemCommand {
    /// Add a system to both axes.
    Add { matrix: String, name: String },
    /// List systems in the matrix.
    List { matrix: String },
    /// Rename a system and preserve its entries.
    Rename {
        matrix: String,
        old: String,
        new: String,
    },
    /// Delete a system that has no entries.
    Delete { matrix: String, name: String },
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

#[derive(Subcommand)]
enum ConnectionCommand {
    /// Record a connection and print its ID.
    Add {
        observation: String,
        system_a: String,
        system_b: String,
        description: String,
    },
    /// Revise a connection by ID. Supply at least one field.
    #[command(group(ArgGroup::new("fields").required(true).multiple(true).args(["description", "pair"])))]
    Edit {
        observation: String,
        id: String,
        #[arg(long)]
        description: Option<String>,
        #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
        pair: Option<Vec<String>>,
    },
    /// Delete one recorded connection.
    Delete { observation: String, id: String },
}

fn endpoints(pair: Option<&[String]>) -> Option<(&str, &str)> {
    pair.map(|p| (p[0].as_str(), p[1].as_str()))
}

fn document<D: ShowMatrix>(
    store: &Store<D>,
    command: DocumentCommand,
    out: &mut impl Write,
) -> Result<()> {
    match command {
        DocumentCommand::Create { name } => store.create(&name)?,
        DocumentCommand::Set { name, json } => {
            let json = if json == "-" {
                io::read_to_string(io::stdin().lock()).context("read JSON from stdin")?
            } else {
                json
            };
            store.set_json(&name, &json)?;
        }
        DocumentCommand::List => {
            for name in store.list()? {
                writeln!(out, "{name}")?;
            }
        }
        DocumentCommand::Show { name, pair } => {
            let display = store.load(&name)?.show(&name, endpoints(pair.as_deref()))?;
            write!(out, "{display}")?;
        }
        DocumentCommand::Rename { name, new } => store.rename(&name, &new)?,
        DocumentCommand::Delete { name } => store.delete(&name)?,
    }
    Ok(())
}

fn system<D: Matrix>(store: &Store<D>, command: SystemCommand, out: &mut impl Write) -> Result<()> {
    match command {
        SystemCommand::Add { matrix, name } => {
            store.update(&matrix, |matrix| matrix.add_system(&name))?;
        }
        SystemCommand::List { matrix } => {
            for name in store.load(&matrix)?.systems() {
                writeln!(out, "{name}")?;
            }
        }
        SystemCommand::Rename { matrix, old, new } => {
            store.update(&matrix, |matrix| matrix.rename_system(&old, &new))?;
        }
        SystemCommand::Delete { matrix, name } => {
            store.update(&matrix, |matrix| matrix.delete_system(&name))?;
        }
    }
    Ok(())
}

fn change(store: &Store<Draft>, command: ChangeCommand, out: &mut impl Write) -> Result<()> {
    match command {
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
            store.update(&draft, |draft| {
                draft.edit_change(&id, text.as_deref(), kind, endpoints(pair.as_deref()))
            })?;
        }
        ChangeCommand::Delete { draft, id } => {
            store.update(&draft, |draft| draft.delete_change(&id))?;
        }
    }
    Ok(())
}

fn connection(
    store: &Store<Observation>,
    command: ConnectionCommand,
    out: &mut impl Write,
) -> Result<()> {
    match command {
        ConnectionCommand::Add {
            observation,
            system_a,
            system_b,
            description,
        } => {
            let id = store.update(&observation, |obs| {
                obs.add_connection(&system_a, &system_b, &description)
            })?;
            writeln!(out, "{id}")?;
        }
        ConnectionCommand::Edit {
            observation,
            id,
            description,
            pair,
        } => {
            store.update(&observation, |obs| {
                obs.edit_connection(&id, description.as_deref(), endpoints(pair.as_deref()))
            })?;
        }
        ConnectionCommand::Delete { observation, id } => {
            store.update(&observation, |obs| obs.delete_connection(&id))?;
        }
    }
    Ok(())
}

fn run(command: Command, out: &mut impl Write) -> Result<()> {
    match command {
        Command::Search(search) => search.run(out),
        Command::Draft(cmd) => document(&Store::<Draft>::open()?, cmd, out),
        Command::System(cmd) => system(&Store::<Draft>::open()?, cmd, out),
        Command::Change(cmd) => change(&Store::open()?, cmd, out),
        Command::Observation(cmd) => {
            let store = Store::<Observation>::open()?;
            match cmd {
                ObservationCommand::Document(cmd) => document(&store, cmd, out),
                ObservationCommand::System(cmd) => system(&store, cmd, out),
                ObservationCommand::Connection(cmd) => connection(&store, cmd, out),
            }
        }
    }
}

fn main() -> ExitCode {
    let command = Cli::try_parse()
        .unwrap_or_else(|err| output::exit_with_usage(&err))
        .command;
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
            let message = output::wrap_message(&format!("ashtray: {err:#}"));
            let _ = io::stderr().lock().write_all(message.as_bytes());
            ExitCode::FAILURE
        }
    }
}
