//! workify - a powerful and extensible CLI productivity and task management tool.

mod cli;
mod domain;
mod error;
mod infra;
mod repository;
mod service;
mod tui;

use chrono::{Local, NaiveDate};
use clap::Parser;
use std::process::ExitCode;

use cli::{output, Cli, Command, ProjectCommand};
use domain::Data;
use error::WorkifyError;
use repository::JsonRepository;

fn main() -> ExitCode {
    let cli = Cli::parse();

    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Dispatch the parsed command.
fn run(cli: Cli) -> Result<(), WorkifyError> {
    let Cli {
        data_file,
        json,
        no_color,
        command,
    } = cli;
    // --no-color arrives in M4.
    let _ = no_color;

    let repo = JsonRepository::new(infra::resolve_data_file(data_file)?);

    match command {
        Command::Add {
            title,
            project,
            tag,
            priority,
            due,
        } => {
            let due = due.as_deref().map(parse_due).transpose()?;
            let id = with_data(&repo, |data| {
                let project_id = project
                    .as_deref()
                    .map(|name| service::project_id_by_name(data, name))
                    .transpose()?;
                service::add_task(
                    data,
                    service::NewTask {
                        title,
                        project_id,
                        tags: tag,
                        priority: priority.map(Into::into),
                        due,
                    },
                )
            })?;
            println!("Added task #{id}");
        }
        Command::List {
            project,
            tag,
            status,
            priority,
            search,
            sort,
            all,
        } => {
            let options = service::ListOptions {
                all,
                project,
                tags: tag,
                status: status.map(Into::into),
                priority: priority.map(Into::into),
                search,
                sort: sort.map(Into::into),
            };
            let data = repo.load()?;
            let tasks = service::list_tasks(&data, &options)?;
            if json {
                output::print_json(&tasks)?;
            } else {
                output::print_tasks(&tasks);
            }
        }
        Command::Show { id } => {
            let data = repo.load()?;
            let task = service::get_task(&data, id)?;
            if json {
                output::print_json(task)?;
            } else {
                output::print_task(&data, task);
            }
        }
        Command::Done { ids } => {
            let completed = with_data(&repo, |data| {
                let mut completed = Vec::new();
                for &id in &ids {
                    service::complete_task(data, id)?;
                    completed.push(id);
                }
                Ok(completed)
            })?;
            for id in completed {
                println!("Completed task #{id}");
            }
        }
        Command::Rm { ids } => {
            let removed = with_data(&repo, |data| {
                let mut removed = Vec::new();
                for &id in &ids {
                    service::remove_task(data, id)?;
                    removed.push(id);
                }
                Ok(removed)
            })?;
            for id in removed {
                println!("Removed task #{id}");
            }
        }
        Command::Project { command } => match command {
            ProjectCommand::Add { name } => {
                let id = with_data(&repo, |data| service::add_project(data, &name))?;
                println!("Added project #{id} {name}");
            }
            ProjectCommand::List => {
                let data = repo.load()?;
                if json {
                    output::print_json(&data.projects)?;
                } else {
                    output::print_projects(&data.projects);
                }
            }
            ProjectCommand::Rm { name } => {
                let unassigned = with_data(&repo, |data| service::remove_project(data, &name))?;
                println!("Removed project '{name}' ({unassigned} task(s) unassigned)");
            }
        },
        Command::Edit {
            id,
            title,
            priority,
            due,
            project,
            tag,
        } => {
            let due = match due {
                Some(value) if value.trim().is_empty() => Some(None),
                Some(value) => Some(Some(parse_due(&value)?)),
                None => None,
            };
            with_data(&repo, |data| {
                let project_id = project
                    .as_deref()
                    .map(|name| service::project_id_by_name(data, name))
                    .transpose()?;
                service::update_task(
                    data,
                    id,
                    service::TaskUpdate {
                        title,
                        priority: priority.map(Into::into),
                        due,
                        project_id,
                        tags: tag,
                    },
                )
            })?;
            println!("Updated task #{id}");
        }
        Command::Start { id } => {
            with_data(&repo, |data| service::start_task(data, id))?;
            println!("Started task #{id}");
        }
        Command::Reopen { ids } => {
            let reopened = with_data(&repo, |data| {
                let mut reopened = Vec::new();
                for &id in &ids {
                    service::reopen_task(data, id)?;
                    reopened.push(id);
                }
                Ok(reopened)
            })?;
            for id in reopened {
                println!("Reopened task #{id}");
            }
        }
        Command::Ui => tui::run(repo)?,
    }

    Ok(())
}

/// Load the data, run a mutation, and save only if it succeeded.
fn with_data<T>(
    repo: &JsonRepository,
    action: impl FnOnce(&mut Data) -> Result<T, WorkifyError>,
) -> Result<T, WorkifyError> {
    let mut data = repo.load()?;
    let result = action(&mut data)?;
    repo.save(&data)?;
    Ok(result)
}

/// Parse a due date: `YYYY-MM-DD`, `today`, `tomorrow`, `+3d` or `+2w`.
fn parse_due(input: &str) -> Result<NaiveDate, WorkifyError> {
    let input = input.trim().to_lowercase();
    let invalid = || WorkifyError::InvalidDate(input.clone());
    let today = Local::now().date_naive();

    match input.as_str() {
        "today" => return Ok(today),
        "tomorrow" => return Ok(today + chrono::Days::new(1)),
        _ => {}
    }

    if let Some(rest) = input.strip_prefix('+') {
        let (number, unit) = rest.split_at(rest.len().saturating_sub(1));
        let amount: u64 = number.parse().map_err(|_| invalid())?;
        let days = match unit {
            "d" => amount,
            "w" => amount.checked_mul(7).ok_or_else(invalid)?,
            _ => return Err(invalid()),
        };
        return today
            .checked_add_days(chrono::Days::new(days))
            .ok_or_else(invalid);
    }

    NaiveDate::parse_from_str(&input, "%Y-%m-%d").map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Days;

    fn today() -> NaiveDate {
        Local::now().date_naive()
    }

    #[test]
    fn parses_absolute_dates() {
        assert_eq!(
            parse_due("2026-01-15").unwrap(),
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()
        );
    }

    #[test]
    fn parses_relative_dates() {
        assert_eq!(parse_due("today").unwrap(), today());
        assert_eq!(parse_due("tomorrow").unwrap(), today() + Days::new(1));
        assert_eq!(parse_due("+3d").unwrap(), today() + Days::new(3));
        assert_eq!(parse_due("+2w").unwrap(), today() + Days::new(14));
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(parse_due("someday"), Err(WorkifyError::InvalidDate(_))));
        assert!(matches!(parse_due("+3x"), Err(WorkifyError::InvalidDate(_))));
    }
}
