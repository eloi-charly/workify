use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::domain::{Project, Task};

/// Current on-disk schema version.
pub const DATA_VERSION: u32 = 1;

/// Everything persisted in the data file: the aggregate root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Data {
    pub version: u32,
    pub next_task_id: u32,
    pub next_project_id: u32,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    /// Day the daily focus counter belongs to.
    #[serde(default)]
    pub focus_date: Option<NaiveDate>,
    /// Focused seconds recorded on `focus_date`.
    #[serde(default)]
    pub focus_seconds_today: u64,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            version: DATA_VERSION,
            next_task_id: 1,
            next_project_id: 1,
            projects: Vec::new(),
            tasks: Vec::new(),
            focus_date: None,
            focus_seconds_today: 0,
        }
    }
}

impl Data {
    /// Empty data with id counters starting at 1.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve and return the next task id.
    pub fn allocate_task_id(&mut self) -> u32 {
        let id = self.next_task_id;
        self.next_task_id += 1;
        id
    }

    /// Reserve and return the next project id.
    pub fn allocate_project_id(&mut self) -> u32 {
        let id = self.next_project_id;
        self.next_project_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Priority, Status, Task};
    use chrono::{DateTime, NaiveDate};

    fn sample_task(id: u32) -> Task {
        Task {
            id,
            title: "Learn ownership".to_string(),
            description: None,
            status: Status::Doing,
            priority: Priority::High,
            due: NaiveDate::from_ymd_opt(2026, 1, 15),
            tags: vec!["rust".to_string()],
            project_id: None,
            created_at: DateTime::from_timestamp(1_500_000_000, 0).unwrap(),
            completed_at: None,
            tracked_seconds: 0,
        }
    }

    #[test]
    fn allocate_task_id_is_sequential() {
        let mut data = Data::new();
        assert_eq!(data.allocate_task_id(), 1);
        assert_eq!(data.allocate_task_id(), 2);
        assert_eq!(data.next_task_id, 3);
    }

    #[test]
    fn round_trips_through_json() {
        let mut data = Data::new();
        let id = data.allocate_task_id();
        data.tasks.push(sample_task(id));
        let project_id = data.allocate_project_id();
        data.projects.push(Project {
            id: project_id,
            name: "workify".to_string(),
            description: Some("The todo CLI itself".to_string()),
        });

        let json = serde_json::to_string_pretty(&data).unwrap();
        let back: Data = serde_json::from_str(&json).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn serializes_to_the_agreed_json_shape() {
        let mut data = Data::new();
        let id = data.allocate_task_id();
        data.tasks.push(sample_task(id));

        let value = serde_json::to_value(&data).unwrap();
        let task = &value["tasks"][0];
        assert_eq!(task["status"], "doing");
        assert_eq!(task["priority"], "high");
        assert_eq!(task["due"], "2026-01-15");
        assert!(task["created_at"].is_string());
        assert_eq!(task["completed_at"], serde_json::Value::Null);
    }
}
