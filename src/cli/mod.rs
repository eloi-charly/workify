pub mod output;

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "workify",
    version,
    about = "A powerful and extensible CLI productivity and task management tool",
    arg_required_else_help = true
)]
pub struct Cli {
    /// Path to the data file (overrides WORKIFY_DATA_DIR)
    #[arg(long, global = true, value_name = "PATH")]
    pub data_file: Option<PathBuf>,

    /// Print machine-readable JSON
    #[arg(long, global = true)]
    pub json: bool,

    /// Disable colored output
    #[arg(long, global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Command,
}

/// Every subcommand workify understands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add a new task
    Add {
        /// Task title
        title: String,
        /// Project the task belongs to
        #[arg(short, long)]
        project: Option<String>,
        /// Tag (repeatable)
        #[arg(short, long)]
        tag: Vec<String>,
        /// Priority level
        #[arg(long, value_enum)]
        priority: Option<PriorityArg>,
        /// Due date (YYYY-MM-DD, today, tomorrow, +3d, +2w)
        #[arg(long)]
        due: Option<String>,
    },
    /// List tasks
    List {
        /// Only tasks of this project
        #[arg(short, long)]
        project: Option<String>,
        /// Only tasks having all these tags (repeatable)
        #[arg(short, long)]
        tag: Vec<String>,
        /// Only tasks with this status
        #[arg(long, value_enum)]
        status: Option<StatusArg>,
        /// Only tasks with this priority
        #[arg(long, value_enum)]
        priority: Option<PriorityArg>,
        /// Case-insensitive substring match on the title
        #[arg(long)]
        search: Option<String>,
        /// Sort order (default: priority, then due date, then id)
        #[arg(long, value_enum)]
        sort: Option<SortArg>,
        /// Include done tasks
        #[arg(short, long)]
        all: bool,
    },
    /// Show a single task
    Show {
        /// Task id
        id: u32,
    },
    /// Edit a task
    Edit {
        /// Task id
        id: u32,
        /// New title
        #[arg(long)]
        title: Option<String>,
        /// New priority
        #[arg(long, value_enum)]
        priority: Option<PriorityArg>,
        /// New due date (empty string clears it)
        #[arg(long)]
        due: Option<String>,
        /// Move to this project
        #[arg(long)]
        project: Option<String>,
        /// Tags to add (repeatable)
        #[arg(short, long)]
        tag: Vec<String>,
    },
    /// Mark a task as in progress
    Start {
        /// Task id
        id: u32,
    },
    /// Mark tasks as done
    Done {
        /// Task ids
        #[arg(required = true, num_args = 1..)]
        ids: Vec<u32>,
    },
    /// Move tasks back to todo
    Reopen {
        /// Task ids
        #[arg(required = true, num_args = 1..)]
        ids: Vec<u32>,
    },
    /// Delete tasks
    Rm {
        /// Task ids
        #[arg(required = true, num_args = 1..)]
        ids: Vec<u32>,
    },
    /// Manage projects
    Project {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    /// Open the interactive TUI
    Ui,
}

/// `workify project` subcommands.
#[derive(Debug, Subcommand)]
pub enum ProjectCommand {
    /// Create a project
    Add {
        /// Project name
        name: String,
    },
    /// List projects
    List,
    /// Delete a project
    Rm {
        /// Project name
        name: String,
    },
}

/// Priority values accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PriorityArg {
    Low,
    Medium,
    High,
}

/// Status values accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StatusArg {
    Todo,
    Doing,
    Done,
}

/// Sort orders accepted on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SortArg {
    Priority,
    Due,
    Created,
}

impl From<PriorityArg> for crate::domain::Priority {
    fn from(arg: PriorityArg) -> Self {
        match arg {
            PriorityArg::Low => Self::Low,
            PriorityArg::Medium => Self::Medium,
            PriorityArg::High => Self::High,
        }
    }
}

impl From<StatusArg> for crate::domain::Status {
    fn from(arg: StatusArg) -> Self {
        match arg {
            StatusArg::Todo => Self::Todo,
            StatusArg::Doing => Self::Doing,
            StatusArg::Done => Self::Done,
        }
    }
}

impl From<SortArg> for crate::service::SortOrder {
    fn from(arg: SortArg) -> Self {
        match arg {
            SortArg::Priority => Self::Priority,
            SortArg::Due => Self::Due,
            SortArg::Created => Self::Created,
        }
    }
}
