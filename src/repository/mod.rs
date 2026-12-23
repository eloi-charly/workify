//! Persistence: load and save the JSON data file.

use std::fs;
use std::path::PathBuf;

use crate::domain::Data;
use crate::error::WorkifyError;

/// JSON-file backed storage for the application data.
#[derive(Debug, Clone)]
pub struct JsonRepository {
    path: PathBuf,
}

impl JsonRepository {
    /// Create a repository for the given data file path.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Load the data file, or return empty data when it does not exist yet.
    pub fn load(&self) -> Result<Data, WorkifyError> {
        match fs::read_to_string(&self.path) {
            Ok(contents) => Ok(serde_json::from_str(&contents)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Data::new()),
            Err(err) => Err(err.into()),
        }
    }

    /// Save the data atomically: write a temporary file, then rename it over the target.
    pub fn save(&self, data: &Data) -> Result<(), WorkifyError> {
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }

        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(data)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn load_missing_file_returns_empty_data() {
        let dir = tempdir().unwrap();
        let repo = JsonRepository::new(dir.path().join("data.json"));
        assert_eq!(repo.load().unwrap(), Data::new());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempdir().unwrap();
        let repo = JsonRepository::new(dir.path().join("nested").join("data.json"));
        let mut data = Data::new();
        data.allocate_task_id();

        repo.save(&data).unwrap();

        assert_eq!(repo.load().unwrap(), data);
    }

    #[test]
    fn load_corrupted_json_fails() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("data.json");
        fs::write(&path, "not json").unwrap();

        let repo = JsonRepository::new(path);
        assert!(repo.load().is_err());
    }
}
