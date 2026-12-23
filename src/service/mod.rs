//! Application services: use cases orchestrating the domain and the repository.

use std::cmp::Reverse;

use chrono::{NaiveDate, Utc};

use crate::domain::{Data, Priority, Project, Status, Task};
use crate::error::WorkifyError;

/// Fields provided when creating a task.
#[derive(Debug, Default)]
pub struct NewTask {
    pub title: String,
    pub project_id: Option<u32>,
    pub tags: Vec<String>,
    pub priority: Option<Priority>,
    pub due: Option<NaiveDate>,
}

/// Fields to change when editing a task; `None` means "leave unchanged".
#[derive(Debug, Default)]
pub struct TaskUpdate {
    pub title: Option<String>,
    pub priority: Option<Priority>,
    /// `Some(None)` clears the due date, `Some(Some(date))` sets it.
    pub due: Option<Option<NaiveDate>>,
    pub project_id: Option<u32>,
    /// Tags to add.
    pub tags: Vec<String>,
}

/// Create a task and return its id.
pub fn add_task(data: &mut Data, new: NewTask) -> Result<u32, WorkifyError> {
    let title = new.title.trim().to_string();
    if title.is_empty() {
        return Err(WorkifyError::EmptyTitle);
    }

    let id = data.allocate_task_id();
    data.tasks.push(Task {
        id,
        title,
        description: None,
        status: Status::Todo,
        priority: new.priority.unwrap_or_default(),
        due: new.due,
        tags: normalize_tags(new.tags),
        project_id: new.project_id,
        created_at: Utc::now(),
        completed_at: None,
        tracked_seconds: 0,
    });
    Ok(id)
}

/// Trim, lowercase, deduplicate and sort tags.
fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut tags: Vec<String> = tags
        .into_iter()
        .map(|tag| tag.trim().to_lowercase())
        .filter(|tag| !tag.is_empty())
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

/// Find a task by id.
pub fn get_task(data: &Data, id: u32) -> Result<&Task, WorkifyError> {
    data.tasks
        .iter()
        .find(|task| task.id == id)
        .ok_or(WorkifyError::TaskNotFound(id))
}

/// Apply a partial update to a task.
pub fn update_task(data: &mut Data, id: u32, update: TaskUpdate) -> Result<(), WorkifyError> {
    let task = data
        .tasks
        .iter_mut()
        .find(|task| task.id == id)
        .ok_or(WorkifyError::TaskNotFound(id))?;

    if let Some(title) = update.title {
        let title = title.trim();
        if title.is_empty() {
            return Err(WorkifyError::EmptyTitle);
        }
        task.title = title.to_string();
    }
    if let Some(priority) = update.priority {
        task.priority = priority;
    }
    if let Some(due) = update.due {
        task.due = due;
    }
    if let Some(project_id) = update.project_id {
        task.project_id = Some(project_id);
    }
    task.tags.extend(normalize_tags(update.tags));
    task.tags.sort();
    task.tags.dedup();

    Ok(())
}

/// Mark a task as in progress.
pub fn start_task(data: &mut Data, id: u32) -> Result<(), WorkifyError> {
    let task = data
        .tasks
        .iter_mut()
        .find(|task| task.id == id)
        .ok_or(WorkifyError::TaskNotFound(id))?;
    task.status = Status::Doing;
    task.completed_at = None;
    Ok(())
}

/// Mark a task as done.
pub fn complete_task(data: &mut Data, id: u32) -> Result<(), WorkifyError> {
    let task = data
        .tasks
        .iter_mut()
        .find(|task| task.id == id)
        .ok_or(WorkifyError::TaskNotFound(id))?;
    if task.status != Status::Done {
        task.status = Status::Done;
        task.completed_at = Some(Utc::now());
    }
    Ok(())
}

/// Move a task back to todo.
pub fn reopen_task(data: &mut Data, id: u32) -> Result<(), WorkifyError> {
    let task = data
        .tasks
        .iter_mut()
        .find(|task| task.id == id)
        .ok_or(WorkifyError::TaskNotFound(id))?;
    task.status = Status::Todo;
    task.completed_at = None;
    Ok(())
}

/// Focused seconds recorded on `day` (0 when the counter belongs to another day).
pub fn focus_seconds_on(data: &Data, day: NaiveDate) -> u64 {
    if data.focus_date == Some(day) {
        data.focus_seconds_today
    } else {
        0
    }
}

/// Add elapsed focus time to a task and to the daily counter of `day`.
pub fn record_tracked_time(
    data: &mut Data,
    task_id: u32,
    elapsed_seconds: u64,
    day: NaiveDate,
) -> Result<(), WorkifyError> {
    let task = data
        .tasks
        .iter_mut()
        .find(|task| task.id == task_id)
        .ok_or(WorkifyError::TaskNotFound(task_id))?;
    task.tracked_seconds = task.tracked_seconds.saturating_add(elapsed_seconds);

    if data.focus_date != Some(day) {
        data.focus_date = Some(day);
        data.focus_seconds_today = 0;
    }
    data.focus_seconds_today = data.focus_seconds_today.saturating_add(elapsed_seconds);
    Ok(())
}

/// Delete a task.
pub fn remove_task(data: &mut Data, id: u32) -> Result<(), WorkifyError> {
    let before = data.tasks.len();
    data.tasks.retain(|task| task.id != id);
    if data.tasks.len() == before {
        return Err(WorkifyError::TaskNotFound(id));
    }
    Ok(())
}

/// Options for listing tasks.
#[derive(Debug, Default)]
pub struct ListOptions {
    /// Include done tasks.
    pub all: bool,
    /// Only tasks of this project (by name).
    pub project: Option<String>,
    /// Only tasks having all of these tags.
    pub tags: Vec<String>,
    /// Only tasks with this status.
    pub status: Option<Status>,
    /// Only tasks with this priority.
    pub priority: Option<Priority>,
    /// Case-insensitive substring match on the title.
    pub search: Option<String>,
    /// Sort order; `None` sorts by priority, then due date, then id.
    pub sort: Option<SortOrder>,
}

/// Sort orders for task listings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Priority,
    Due,
    Created,
}

/// List tasks matching the given options.
pub fn list_tasks<'a>(
    data: &'a Data,
    options: &ListOptions,
) -> Result<Vec<&'a Task>, WorkifyError> {
    let project_id = options
        .project
        .as_deref()
        .map(|name| project_id_by_name(data, name))
        .transpose()?;

    let tags: Vec<String> = options
        .tags
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .collect();
    let search = options.search.as_ref().map(|term| term.to_lowercase());

    let mut tasks: Vec<&Task> = data
        .tasks
        .iter()
        .filter(|task| options.all || !task.status.is_done())
        .filter(|task| project_id.is_none_or(|id| task.project_id == Some(id)))
        .filter(|task| tags.iter().all(|tag| task.tags.contains(tag)))
        .filter(|task| options.status.is_none_or(|status| task.status == status))
        .filter(|task| options.priority.is_none_or(|priority| task.priority == priority))
        .filter(|task| {
            search
                .as_ref()
                .is_none_or(|term| task.title.to_lowercase().contains(term))
        })
        .collect();

    match options.sort {
        None | Some(SortOrder::Priority) => tasks.sort_by_key(|task| {
            (Reverse(task.priority), task.due.is_none(), task.due, task.id)
        }),
        Some(SortOrder::Due) => tasks.sort_by_key(|task| {
            (task.due.is_none(), task.due, Reverse(task.priority), task.id)
        }),
        Some(SortOrder::Created) => tasks.sort_by_key(|task| (Reverse(task.created_at), task.id)),
    }

    Ok(tasks)
}

/// Resolve a project name to its id.
pub fn project_id_by_name(data: &Data, name: &str) -> Result<u32, WorkifyError> {
    data.projects
        .iter()
        .find(|project| project.name == name)
        .map(|project| project.id)
        .ok_or_else(|| WorkifyError::ProjectNotFound(name.to_string()))
}

/// Create a project and return its id.
pub fn add_project(data: &mut Data, name: &str) -> Result<u32, WorkifyError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WorkifyError::EmptyProjectName);
    }
    if data.projects.iter().any(|project| project.name.eq_ignore_ascii_case(name)) {
        return Err(WorkifyError::ProjectExists(name.to_string()));
    }

    let id = data.allocate_project_id();
    data.projects.push(Project {
        id,
        name: name.to_string(),
        description: None,
    });
    Ok(id)
}

/// Delete a project and unassign its tasks. Returns how many tasks were unassigned.
pub fn remove_project(data: &mut Data, name: &str) -> Result<usize, WorkifyError> {
    let id = data
        .projects
        .iter()
        .find(|project| project.name == name)
        .map(|project| project.id)
        .ok_or_else(|| WorkifyError::ProjectNotFound(name.to_string()))?;

    data.projects.retain(|project| project.id != id);

    let mut unassigned = 0;
    for task in &mut data.tasks {
        if task.project_id == Some(id) {
            task.project_id = None;
            unassigned += 1;
        }
    }
    Ok(unassigned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_task(title: &str) -> NewTask {
        NewTask {
            title: title.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn add_task_allocates_ids_and_defaults() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("First")).unwrap();

        assert_eq!(id, 1);
        let task = &data.tasks[0];
        assert_eq!(task.status, Status::Todo);
        assert_eq!(task.priority, Priority::Medium);
    }

    #[test]
    fn add_task_normalizes_tags() {
        let mut data = Data::new();
        let task = NewTask {
            tags: vec![" Rust ".to_string(), "rust".to_string(), String::new(), "CLI".to_string()],
            ..new_task("Tagged")
        };
        add_task(&mut data, task).unwrap();

        assert_eq!(data.tasks[0].tags, vec!["cli".to_string(), "rust".to_string()]);
    }

    #[test]
    fn add_task_rejects_empty_title_without_wasting_an_id() {
        let mut data = Data::new();
        assert!(add_task(&mut data, new_task("   ")).is_err());
        assert_eq!(data.next_task_id, 1);
    }

    #[test]
    fn complete_task_marks_done() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Finish me")).unwrap();

        complete_task(&mut data, id).unwrap();

        let task = &data.tasks[0];
        assert_eq!(task.status, Status::Done);
        assert!(task.completed_at.is_some());
    }

    #[test]
    fn complete_unknown_task_fails() {
        let mut data = Data::new();
        assert!(matches!(
            complete_task(&mut data, 42),
            Err(WorkifyError::TaskNotFound(42))
        ));
    }

    #[test]
    fn list_tasks_hides_done_by_default() {
        let mut data = Data::new();
        let open = add_task(&mut data, new_task("Open")).unwrap();
        let closed = add_task(&mut data, new_task("Closed")).unwrap();
        complete_task(&mut data, closed).unwrap();

        let default_ids: Vec<u32> = list_tasks(&data, &ListOptions::default())
            .unwrap()
            .iter()
            .map(|task| task.id)
            .collect();
        let all_ids: Vec<u32> = list_tasks(
            &data,
            &ListOptions {
                all: true,
                ..Default::default()
            },
        )
        .unwrap()
        .iter()
        .map(|task| task.id)
        .collect();

        assert_eq!(default_ids, vec![open]);
        assert_eq!(all_ids, vec![open, closed]);
    }

    #[test]
    fn remove_project_unassigns_tasks() {
        let mut data = Data::new();
        let project_id = add_project(&mut data, "workify").unwrap();
        let task = NewTask {
            project_id: Some(project_id),
            ..new_task("Linked")
        };
        add_task(&mut data, task).unwrap();

        let unassigned = remove_project(&mut data, "workify").unwrap();

        assert_eq!(unassigned, 1);
        assert!(data.projects.is_empty());
        assert_eq!(data.tasks[0].project_id, None);
    }

    #[test]
    fn filters_by_project_name() {
        let mut data = Data::new();
        let project_id = add_project(&mut data, "workify").unwrap();
        let task = NewTask {
            project_id: Some(project_id),
            ..new_task("In project")
        };
        add_task(&mut data, task).unwrap();
        add_task(&mut data, new_task("Loose")).unwrap();

        let options = ListOptions {
            project: Some("workify".to_string()),
            ..Default::default()
        };
        let titles: Vec<&str> = list_tasks(&data, &options)
            .unwrap()
            .iter()
            .map(|task| task.title.as_str())
            .collect();

        assert_eq!(titles, vec!["In project"]);
    }

    #[test]
    fn unknown_project_filter_fails() {
        let data = Data::new();
        let options = ListOptions {
            project: Some("nope".to_string()),
            ..Default::default()
        };
        assert!(matches!(
            list_tasks(&data, &options),
            Err(WorkifyError::ProjectNotFound(_))
        ));
    }

    #[test]
    fn filters_by_all_tags() {
        let mut data = Data::new();
        let task = NewTask {
            tags: vec!["rust".to_string(), "cli".to_string()],
            ..new_task("Both")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            tags: vec!["rust".to_string()],
            ..new_task("One")
        };
        add_task(&mut data, task).unwrap();

        let options = ListOptions {
            tags: vec!["rust".to_string(), "CLI".to_string()],
            ..Default::default()
        };
        let titles: Vec<&str> = list_tasks(&data, &options)
            .unwrap()
            .iter()
            .map(|task| task.title.as_str())
            .collect();

        assert_eq!(titles, vec!["Both"]);
    }

    #[test]
    fn search_is_case_insensitive() {
        let mut data = Data::new();
        add_task(&mut data, new_task("Write Filters")).unwrap();
        add_task(&mut data, new_task("Review domain")).unwrap();

        let options = ListOptions {
            search: Some("filters".to_string()),
            ..Default::default()
        };
        let titles: Vec<&str> = list_tasks(&data, &options)
            .unwrap()
            .iter()
            .map(|task| task.title.as_str())
            .collect();

        assert_eq!(titles, vec!["Write Filters"]);
    }

    #[test]
    fn default_sort_is_priority_then_due_then_id() {
        let mut data = Data::new();
        let task = NewTask {
            priority: Some(Priority::Low),
            ..new_task("Low")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            due: Some(NaiveDate::from_ymd_opt(2026, 1, 10).unwrap()),
            ..new_task("Medium early due")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            priority: Some(Priority::High),
            due: Some(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()),
            ..new_task("High later due")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            priority: Some(Priority::High),
            due: Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()),
            ..new_task("High early due")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            priority: Some(Priority::High),
            ..new_task("High undated")
        };
        add_task(&mut data, task).unwrap();

        let titles: Vec<&str> = list_tasks(&data, &ListOptions::default())
            .unwrap()
            .iter()
            .map(|task| task.title.as_str())
            .collect();

        assert_eq!(
            titles,
            vec![
                "High early due",
                "High later due",
                "High undated",
                "Medium early due",
                "Low",
            ]
        );
    }

    #[test]
    fn due_sort_puts_soonest_first_and_undated_last() {
        let mut data = Data::new();
        let task = NewTask {
            due: Some(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()),
            ..new_task("Later")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            due: Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()),
            ..new_task("Sooner")
        };
        add_task(&mut data, task).unwrap();
        let task = NewTask {
            priority: Some(Priority::High),
            ..new_task("Undated")
        };
        add_task(&mut data, task).unwrap();

        let options = ListOptions {
            sort: Some(SortOrder::Due),
            ..Default::default()
        };
        let titles: Vec<&str> = list_tasks(&data, &options)
            .unwrap()
            .iter()
            .map(|task| task.title.as_str())
            .collect();

        assert_eq!(titles, vec!["Sooner", "Later", "Undated"]);
    }

    #[test]
    fn created_sort_puts_newest_first() {
        let mut data = Data::new();
        let oldest = add_task(&mut data, new_task("Oldest")).unwrap();
        let newest = add_task(&mut data, new_task("Newest")).unwrap();
        let middle = add_task(&mut data, new_task("Middle")).unwrap();
        data.tasks[0].created_at = chrono::DateTime::from_timestamp(1_000, 0).unwrap();
        data.tasks[1].created_at = chrono::DateTime::from_timestamp(3_000, 0).unwrap();
        data.tasks[2].created_at = chrono::DateTime::from_timestamp(2_000, 0).unwrap();

        let options = ListOptions {
            sort: Some(SortOrder::Created),
            ..Default::default()
        };
        let ids: Vec<u32> = list_tasks(&data, &options)
            .unwrap()
            .iter()
            .map(|task| task.id)
            .collect();

        assert_eq!(ids, vec![newest, middle, oldest]);
    }

    #[test]
    fn update_task_changes_fields() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Draft")).unwrap();

        update_task(
            &mut data,
            id,
            TaskUpdate {
                title: Some("Final".to_string()),
                priority: Some(Priority::High),
                due: Some(Some(NaiveDate::from_ymd_opt(2026, 1, 15).unwrap())),
                project_id: None,
                tags: vec!["Rust".to_string()],
            },
        )
        .unwrap();

        let task = &data.tasks[0];
        assert_eq!(task.title, "Final");
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.due, NaiveDate::from_ymd_opt(2026, 1, 15));
        assert_eq!(task.tags, vec!["rust".to_string()]);
    }

    #[test]
    fn update_task_can_clear_due_date() {
        let mut data = Data::new();
        let task = NewTask {
            due: Some(NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()),
            ..new_task("Scheduled")
        };
        let id = add_task(&mut data, task).unwrap();

        update_task(
            &mut data,
            id,
            TaskUpdate {
                due: Some(None),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(data.tasks[0].due, None);
    }

    #[test]
    fn update_task_rejects_empty_title() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Kept")).unwrap();

        let result = update_task(
            &mut data,
            id,
            TaskUpdate {
                title: Some("   ".to_string()),
                ..Default::default()
            },
        );

        assert!(matches!(result, Err(WorkifyError::EmptyTitle)));
        assert_eq!(data.tasks[0].title, "Kept");
    }

    #[test]
    fn start_and_reopen_transition_status() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Move me")).unwrap();

        start_task(&mut data, id).unwrap();
        assert_eq!(data.tasks[0].status, Status::Doing);

        complete_task(&mut data, id).unwrap();
        reopen_task(&mut data, id).unwrap();
        assert_eq!(data.tasks[0].status, Status::Todo);
        assert_eq!(data.tasks[0].completed_at, None);
    }

    #[test]
    fn record_tracked_time_updates_task_and_daily_counter() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Timed")).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();

        record_tracked_time(&mut data, id, 150, day).unwrap();

        assert_eq!(data.tasks[0].tracked_seconds, 150);
        assert_eq!(focus_seconds_on(&data, day), 150);
    }

    #[test]
    fn record_tracked_time_resets_daily_counter_on_new_day() {
        let mut data = Data::new();
        let id = add_task(&mut data, new_task("Timed")).unwrap();
        let day1 = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let day2 = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();

        record_tracked_time(&mut data, id, 100, day1).unwrap();
        record_tracked_time(&mut data, id, 30, day2).unwrap();

        assert_eq!(data.tasks[0].tracked_seconds, 130);
        assert_eq!(focus_seconds_on(&data, day1), 0);
        assert_eq!(focus_seconds_on(&data, day2), 30);
    }
}
