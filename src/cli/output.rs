//! Rendering: tables, colors and JSON output.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use crate::domain::{Data, Priority, Project, Status, Task};
use crate::error::WorkifyError;

/// Print a summary table of tasks.
pub fn print_tasks(tasks: &[&Task]) {
    if tasks.is_empty() {
        println!("No tasks.");
        return;
    }

    let id_width = tasks
        .iter()
        .map(|task| task.id.to_string().len())
        .max()
        .unwrap_or(1)
        .max(2);

    println!(
        "{:>id_width$}  {:<4}  {:<6}  {:<10}  {}",
        "ID", "PRI", "STATUS", "DUE", "TITLE"
    );
    for task in tasks {
        println!(
            "{:>id_width$}  {:<4}  {:<6}  {:<10}  {}",
            task.id,
            priority_label(task.priority),
            status_label(task.status),
            due_label(task.due),
            task.title
        );
    }
}

/// Print the full detail of a single task.
pub fn print_task(data: &Data, task: &Task) {
    println!("Task #{}", task.id);
    println!("  Title:       {}", task.title);
    println!("  Status:      {}", status_label(task.status));
    println!("  Priority:    {}", priority_label(task.priority));
    println!("  Project:     {}", project_label(data, task));
    println!("  Due:         {}", due_label(task.due));
    println!("  Tags:        {}", tags_label(&task.tags));
    println!("  Created:     {}", timestamp_label(Some(task.created_at)));
    println!("  Completed:   {}", timestamp_label(task.completed_at));
    if let Some(description) = &task.description {
        println!("  Description: {description}");
    }
}

/// Print all projects, one per line.
pub fn print_projects(projects: &[Project]) {
    if projects.is_empty() {
        println!("No projects.");
        return;
    }
    for project in projects {
        match &project.description {
            Some(description) => println!("{:>3}  {} - {}", project.id, project.name, description),
            None => println!("{:>3}  {}", project.id, project.name),
        }
    }
}

fn status_label(status: Status) -> &'static str {
    match status {
        Status::Todo => "todo",
        Status::Doing => "doing",
        Status::Done => "done",
    }
}

fn priority_label(priority: Priority) -> &'static str {
    match priority {
        Priority::Low => "low",
        Priority::Medium => "med",
        Priority::High => "high",
    }
}

fn project_label<'a>(data: &'a Data, task: &Task) -> &'a str {
    task.project_id
        .and_then(|id| data.projects.iter().find(|project| project.id == id))
        .map(|project| project.name.as_str())
        .unwrap_or("-")
}

fn due_label(due: Option<NaiveDate>) -> String {
    due.map(|date| date.to_string())
        .unwrap_or_else(|| "-".to_string())
}

fn tags_label(tags: &[String]) -> String {
    if tags.is_empty() {
        "-".to_string()
    } else {
        tags.join(", ")
    }
}

fn timestamp_label(timestamp: Option<DateTime<Utc>>) -> String {
    timestamp
        .map(|value| value.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "-".to_string())
}

/// Print any serializable value as pretty JSON.
pub fn print_json<T: Serialize>(value: &T) -> Result<(), WorkifyError> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}
