mod model;
mod output;
mod search;
mod store;
mod view;

use std::io::{self, Write};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{ArgAction, ArgGroup, Args, Parser, Subcommand};
use model::{Draft, Kind, Matrix, Observation};
use store::Store;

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
    Draft(DraftCommand),
    /// Record connections between systems.
    #[command(subcommand)]
    Observation(ObservationCommand),
    /// Manage the systems on both axes of a draft.
    #[command(subcommand)]
    System(SystemCommand),
    /// Manage the layers in a draft.
    #[command(subcommand)]
    Layer(LayerCommand),
    /// Record and revise proposed changes.
    #[command(subcommand)]
    Change(ChangeCommand),
}

#[derive(Subcommand)]
enum DraftCommand {
    #[command(flatten)]
    Document(DocumentCommand),
    /// Show changes across the draft, for one system pair, or in one layer.
    Show {
        #[command(flatten)]
        view: ShowArgs,
        /// Show changes in this layer.
        #[arg(long)]
        layer: Option<String>,
    },
}

#[derive(Subcommand)]
enum ObservationCommand {
    #[command(flatten)]
    Document(DocumentCommand),
    /// Show the overview, or read the connections for one system pair.
    Show(ShowArgs),
    /// Manage the systems on both axes of an observation.
    #[command(subcommand)]
    System(SystemCommand),
    /// Record and revise connections between systems.
    #[command(subcommand)]
    Connection(ConnectionCommand),
}

#[derive(Args)]
struct ShowArgs {
    name: String,
    /// Select either ordering of two systems.
    #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
    pair: Option<Vec<String>>,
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
enum LayerCommand {
    /// Add an empty layer to the draft.
    Add { draft: String, name: String },
    /// List the layers in the draft.
    List { draft: String },
    /// Rename a layer and preserve its changes.
    Rename {
        draft: String,
        old: String,
        new: String,
    },
    /// Delete an empty layer from a draft with multiple layers.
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
        /// State the intended change in one line.
        objective: String,
        /// Select the layer. Required when the draft has multiple layers.
        #[arg(long)]
        layer: Option<String>,
        /// Record affected locations as plain text with one or more lines.
        #[arg(long, value_name = "TEXT")]
        references: Option<String>,
    },
    /// Revise an entry by ID, preserving any omitted fields.
    #[command(group(ArgGroup::new("fields").required(true).multiple(true).args(["objective", "references", "kind", "pair", "layer"])))]
    Edit {
        draft: String,
        id: String,
        /// Replace the objective.
        #[arg(long, visible_alias = "text", value_name = "TEXT")]
        objective: Option<String>,
        /// Replace the references block. Supply an empty value to clear it.
        #[arg(long, value_name = "TEXT")]
        references: Option<String>,
        /// Move the entry to another change kind.
        #[arg(long)]
        kind: Option<Kind>,
        /// Move the entry to another system pair.
        #[arg(long, action = ArgAction::Set, num_args = 2, value_names = ["SYSTEM_A", "SYSTEM_B"])]
        pair: Option<Vec<String>>,
        /// Move the entry to another layer.
        #[arg(long)]
        layer: Option<String>,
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

fn document<D: Matrix>(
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
            objective,
            layer,
            references,
        } => {
            let id = store.update(&draft, |draft| {
                draft.add_change(
                    &system_a,
                    &system_b,
                    kind,
                    &objective,
                    references.as_deref().unwrap_or_default(),
                    layer.as_deref(),
                )
            })?;
            writeln!(out, "{id}")?;
        }
        ChangeCommand::Edit {
            draft,
            id,
            objective,
            references,
            kind,
            pair,
            layer,
        } => {
            store.update(&draft, |draft| {
                draft.edit_change(
                    &id,
                    objective.as_deref(),
                    references.as_deref(),
                    kind,
                    endpoints(pair.as_deref()),
                    layer.as_deref(),
                )
            })?;
        }
        ChangeCommand::Delete { draft, id } => {
            store.update(&draft, |draft| draft.delete_change(&id))?;
        }
    }
    Ok(())
}

fn layer(store: &Store<Draft>, command: LayerCommand, out: &mut impl Write) -> Result<()> {
    match command {
        LayerCommand::Add { draft, name } => store.update(&draft, |d| d.add_layer(&name))?,
        LayerCommand::List { draft } => {
            for name in store.load(&draft)?.layers {
                writeln!(out, "{name}")?;
            }
        }
        LayerCommand::Rename { draft, old, new } => {
            store.update(&draft, |d| d.rename_layer(&old, &new))?;
        }
        LayerCommand::Delete { draft, name } => store.update(&draft, |d| d.delete_layer(&name))?,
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
        Command::Draft(cmd) => {
            let store = Store::<Draft>::open()?;
            match cmd {
                DraftCommand::Document(cmd) => document(&store, cmd, out),
                DraftCommand::Show { view, layer } => {
                    let display = store.load(&view.name)?.show(
                        &view.name,
                        endpoints(view.pair.as_deref()),
                        layer.as_deref(),
                    )?;
                    write!(out, "{display}")?;
                    Ok(())
                }
            }
        }
        Command::System(cmd) => system(&Store::<Draft>::open()?, cmd, out),
        Command::Layer(cmd) => layer(&Store::open()?, cmd, out),
        Command::Change(cmd) => change(&Store::open()?, cmd, out),
        Command::Observation(cmd) => {
            let store = Store::<Observation>::open()?;
            match cmd {
                ObservationCommand::Document(cmd) => document(&store, cmd, out),
                ObservationCommand::Show(view) => {
                    let display = store
                        .load(&view.name)?
                        .show(&view.name, endpoints(view.pair.as_deref()))?;
                    write!(out, "{display}")?;
                    Ok(())
                }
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
