//! Error type shared by the whole crate.

use thiserror::Error;

/// Every failure the CLI can report.
#[derive(Debug, Error)]
pub enum WorkifyError {
    /// Reading or writing the data file failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// The data file contains invalid JSON.
    #[error("invalid data file: {0}")]
    Json(#[from] serde_json::Error),

    /// No data directory could be determined.
    #[error("could not determine the data directory; set WORKIFY_DATA_DIR or pass --data-file")]
    DataDirNotFound,

    /// A task id does not exist.
    #[error("task #{0} not found")]
    TaskNotFound(u32),

    /// A project name does not exist.
    #[error("project '{0}' not found")]
    ProjectNotFound(String),

    /// A project with the same name already exists.
    #[error("project '{0}' already exists")]
    ProjectExists(String),

    /// A task title is empty.
    #[error("task title cannot be empty")]
    EmptyTitle,

    /// A project name is empty.
    #[error("project name cannot be empty")]
    EmptyProjectName,

    /// A due date string could not be parsed.
    #[error("invalid due date: '{0}' (expected YYYY-MM-DD, today, tomorrow, +3d or +2w)")]
    InvalidDate(String),
}
