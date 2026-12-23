//! Infrastructure: data path resolution and environment handling.

use std::path::PathBuf;

use crate::error::WorkifyError;

/// Environment variable pointing at the data directory.
pub const DATA_DIR_ENV: &str = "WORKIFY_DATA_DIR";

/// File name of the data file inside the data directory.
pub const DATA_FILE_NAME: &str = "data.json";

/// Resolve the data file path.
///
/// Precedence:
/// 1. the `--data-file` flag (an explicit file path),
/// 2. the `WORKIFY_DATA_DIR` environment variable (a directory),
/// 3. the platform default: `dirs::data_dir()/workify/data.json`.
pub fn resolve_data_file(flag: Option<PathBuf>) -> Result<PathBuf, WorkifyError> {
    if let Some(path) = flag {
        return Ok(path);
    }

    if let Some(dir) = std::env::var_os(DATA_DIR_ENV).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(dir).join(DATA_FILE_NAME));
    }

    let dir = dirs::data_dir().ok_or(WorkifyError::DataDirNotFound)?;
    Ok(dir.join("workify").join(DATA_FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_flag_wins() {
        let flag = Some(PathBuf::from("custom/place.json"));
        assert_eq!(
            resolve_data_file(flag).unwrap(),
            PathBuf::from("custom/place.json")
        );
    }
}
