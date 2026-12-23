//! Interactive terminal UI built on ratatui and crossterm.

use chrono::Local;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};
use ratatui::Frame;

use crate::domain::{Data, Priority, Status, Task};
use crate::error::WorkifyError;
use crate::repository::JsonRepository;
use crate::service;

/// Run the interactive TUI until the user quits.
pub fn run(repo: JsonRepository) -> Result<(), WorkifyError> {
    let data = repo.load()?;
    let mut app = App::new(data, repo);

    let mut terminal = ratatui::try_init()?;
    let result = run_loop(&mut terminal, &mut app);
    ratatui::try_restore()?;
    result
}

fn run_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<(), WorkifyError> {
    while !app.should_quit {
        terminal.draw(|frame| app.render(frame))?;
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key),
            _ => {}
        }
    }
    Ok(())
}

/// Input mode of the TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Normal,
    Search,
    Add,
    Edit,
}

/// All TUI state.
struct App {
    data: Data,
    repo: JsonRepository,
    /// Ids of the tasks currently visible, in display order.
    visible: Vec<u32>,
    /// Index into `visible`.
    selected: usize,
    mode: Mode,
    /// Text buffer for the active input mode.
    input: String,
    /// Active title filter.
    filter: String,
    /// Transient message shown in the help bar.
    status: Option<String>,
    should_quit: bool,
}

impl App {
    fn new(data: Data, repo: JsonRepository) -> Self {
        let mut app = Self {
            data,
            repo,
            visible: Vec::new(),
            selected: 0,
            mode: Mode::Normal,
            input: String::new(),
            filter: String::new(),
            status: None,
            should_quit: false,
        };
        app.refresh();
        app
    }

    /// Recompute the visible task ids and clamp the selection.
    fn refresh(&mut self) {
        let needle = self.filter.to_lowercase();
        self.visible = self
            .data
            .tasks
            .iter()
            .filter(|task| needle.is_empty() || task.title.to_lowercase().contains(&needle))
            .map(|task| task.id)
            .collect();
        if self.visible.is_empty() {
            self.selected = 0;
        } else {
            self.selected = self.selected.min(self.visible.len() - 1);
        }
    }

    fn selected_id(&self) -> Option<u32> {
        self.visible.get(self.selected).copied()
    }

    fn selected_task(&self) -> Option<&Task> {
        self.selected_id()
            .and_then(|id| self.data.tasks.iter().find(|task| task.id == id))
    }

    /// Persist the current data, reporting failures in the status bar.
    fn persist(&mut self) {
        if let Err(err) = self.repo.save(&self.data) {
            self.status = Some(format!("save failed: {err}"));
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        match self.mode {
            Mode::Normal => self.handle_normal(key),
            Mode::Search => self.handle_search(key),
            Mode::Add | Mode::Edit => self.handle_input(key),
        }
    }

    fn handle_normal(&mut self, key: KeyEvent) {
        self.status = None;
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('j') | KeyCode::Down => self.move_selection(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_selection(-1),
            KeyCode::Char('g') | KeyCode::Home => self.selected = 0,
            KeyCode::Char('G') | KeyCode::End => {
                self.selected = self.visible.len().saturating_sub(1);
            }
            KeyCode::Char(' ') | KeyCode::Enter => self.toggle_done(),
            KeyCode::Char('s') => self.start_selected(),
            KeyCode::Char('a') => {
                self.input.clear();
                self.mode = Mode::Add;
            }
            KeyCode::Char('e') => {
                if let Some(task) = self.selected_task() {
                    self.input = task.title.clone();
                    self.mode = Mode::Edit;
                }
            }
            KeyCode::Char('d') => self.delete_selected(),
            KeyCode::Char('/') => {
                self.input = self.filter.clone();
                self.mode = Mode::Search;
            }
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let max = self.visible.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, max) as usize;
    }

    fn toggle_done(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        let done = self
            .data
            .tasks
            .iter()
            .find(|task| task.id == id)
            .is_some_and(|task| task.status.is_done());
        let result = if done {
            service::reopen_task(&mut self.data, id)
        } else {
            service::complete_task(&mut self.data, id)
        };
        if let Err(err) = result {
            self.status = Some(err.to_string());
        } else {
            self.persist();
        }
    }

    fn start_selected(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        if let Err(err) = service::start_task(&mut self.data, id) {
            self.status = Some(err.to_string());
        } else {
            self.persist();
        }
    }

    fn delete_selected(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        if let Err(err) = service::remove_task(&mut self.data, id) {
            self.status = Some(err.to_string());
        } else {
            self.persist();
            self.refresh();
        }
    }

    fn handle_search(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.status = None;
            }
            KeyCode::Esc => {
                self.filter.clear();
                self.input.clear();
                self.mode = Mode::Normal;
                self.refresh();
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.filter = self.input.clone();
                self.refresh();
            }
            KeyCode::Char(c) => {
                self.input.push(c);
                self.filter = self.input.clone();
                self.refresh();
            }
            _ => {}
        }
    }

    fn handle_input(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                let title = self.input.trim().to_string();
                let was_add = self.mode == Mode::Add;
                if !title.is_empty() {
                    let result = match self.mode {
                        Mode::Add => service::add_task(
                            &mut self.data,
                            service::NewTask {
                                title,
                                ..Default::default()
                            },
                        )
                        .map(|_| ()),
                        Mode::Edit => match self.selected_id() {
                            Some(id) => service::update_task(
                                &mut self.data,
                                id,
                                service::TaskUpdate {
                                    title: Some(title),
                                    ..Default::default()
                                },
                            ),
                            None => Ok(()),
                        },
                        _ => Ok(()),
                    };
                    match result {
                        Ok(()) => {
                            self.persist();
                            self.refresh();
                            if was_add {
                                self.selected = self.visible.len().saturating_sub(1);
                            }
                        }
                        Err(err) => self.status = Some(err.to_string()),
                    }
                }
                self.mode = Mode::Normal;
            }
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Char(c) => self.input.push(c),
            _ => {}
        }
    }

    fn render(&self, frame: &mut Frame) {
        let [header_area, list_area, detail_area, help_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(8),
            Constraint::Length(1),
        ])
        .areas(frame.area());

        self.render_header(frame, header_area);
        self.render_list(frame, list_area);
        self.render_detail(frame, detail_area);
        self.render_help(frame, help_area);
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let done = self
            .data
            .tasks
            .iter()
            .filter(|task| task.status.is_done())
            .count();
        let open = self.data.tasks.len() - done;
        let filter = if self.filter.is_empty() {
            String::new()
        } else {
            format!("  filter: \"{}\"", self.filter)
        };
        let text = format!(
            " workify  {open} open / {} total{filter}",
            self.data.tasks.len()
        );
        frame.render_widget(
            Paragraph::new(text).style(Style::new().add_modifier(Modifier::BOLD)),
            area,
        );
    }

    fn render_list(&self, frame: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .visible
            .iter()
            .filter_map(|id| self.data.tasks.iter().find(|task| task.id == *id))
            .map(|task| ListItem::new(task_line(task)))
            .collect();

        let list = List::new(items)
            .block(Block::bordered().title(" Tasks "))
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED))
            .highlight_symbol("> ");

        let mut state = ListState::default();
        if !self.visible.is_empty() {
            state.select(Some(self.selected));
        }
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn render_detail(&self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered().title(" Details ");
        let paragraph = match self.selected_task() {
            Some(task) => {
                let project = task
                    .project_id
                    .and_then(|id| self.data.projects.iter().find(|project| project.id == id))
                    .map(|project| project.name.as_str())
                    .unwrap_or("-");
                let tags = if task.tags.is_empty() {
                    "-".to_string()
                } else {
                    task.tags.join(", ")
                };
                let due = task
                    .due
                    .map(|date| date.to_string())
                    .unwrap_or_else(|| "-".to_string());
                let created = task.created_at.format("%Y-%m-%d %H:%M");
                let completed = task
                    .completed_at
                    .map(|timestamp| timestamp.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "-".to_string());

                let lines = vec![
                    Line::from(vec![
                        Span::styled(
                            format!("#{} ", task.id),
                            Style::new().add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            task.title.clone(),
                            Style::new().add_modifier(Modifier::BOLD),
                        ),
                    ]),
                    Line::from(format!(
                        "status {}   priority {}   project {project}",
                        status_label(task.status),
                        priority_label(task.priority)
                    )),
                    Line::from(format!("due {due}   tags {tags}")),
                    Line::from(format!("created {created}   completed {completed}")),
                    Line::from(task.description.as_deref().unwrap_or("")),
                ];
                Paragraph::new(lines).block(block)
            }
            None => Paragraph::new("no task selected").block(block),
        };
        frame.render_widget(paragraph, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if matches!(self.mode, Mode::Search | Mode::Add | Mode::Edit) {
            let prompt = match self.mode {
                Mode::Search => "filter",
                Mode::Add => "new task",
                Mode::Edit => "edit title",
                Mode::Normal => unreachable!(),
            };
            let line = Line::from(format!(" {prompt}: {}▏", self.input));
            frame.render_widget(Paragraph::new(line), area);
            return;
        }

        let help = " q quit  j/k move  space done  s start  a add  e edit  d delete  / search";
        let line = match &self.status {
            Some(status) => Line::from(format!("{help}   [{status}]")),
            None => Line::from(help),
        };
        frame.render_widget(
            Paragraph::new(line).style(Style::new().fg(Color::DarkGray)),
            area,
        );
    }
}

fn task_line(task: &Task) -> Line<'static> {
    let marker = match task.status {
        Status::Todo => "[ ]",
        Status::Doing => "[~]",
        Status::Done => "[x]",
    };
    let priority = match task.priority {
        Priority::High => "high",
        Priority::Medium => "med ",
        Priority::Low => "low ",
    };
    let due = task
        .due
        .map(|date| date.to_string())
        .unwrap_or_else(|| "-".to_string());
    let overdue = task
        .due
        .is_some_and(|date| date < Local::now().date_naive())
        && !task.status.is_done();

    Line::from(vec![
        Span::styled(marker, status_style(task.status)),
        Span::raw(format!(" #{:<3} ", task.id)),
        Span::styled(priority.to_string(), priority_style(task.priority)),
        Span::raw(" "),
        Span::styled(format!("{due:<10}"), due_style(overdue)),
        Span::raw("  "),
        Span::styled(task.title.clone(), title_style(task.status)),
    ])
}

fn status_style(status: Status) -> Style {
    match status {
        Status::Todo => Style::new().fg(Color::Gray),
        Status::Doing => Style::new().fg(Color::Yellow),
        Status::Done => Style::new().fg(Color::Green),
    }
}

fn priority_style(priority: Priority) -> Style {
    match priority {
        Priority::High => Style::new().fg(Color::Red),
        Priority::Medium => Style::new().fg(Color::Yellow),
        Priority::Low => Style::new().fg(Color::DarkGray),
    }
}

fn due_style(overdue: bool) -> Style {
    if overdue {
        Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(Color::DarkGray)
    }
}

fn title_style(status: Status) -> Style {
    if status.is_done() {
        Style::new().add_modifier(Modifier::DIM | Modifier::CROSSED_OUT)
    } else {
        Style::new()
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
        Priority::Medium => "medium",
        Priority::High => "high",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use tempfile::TempDir;

    fn app_with(titles: &[&str]) -> (App, TempDir) {
        let dir = TempDir::new().unwrap();
        let repo = JsonRepository::new(dir.path().join("data.json"));
        let mut data = Data::new();
        for title in titles {
            service::add_task(
                &mut data,
                service::NewTask {
                    title: title.to_string(),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        (App::new(data, repo), dir)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn type_str(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    #[test]
    fn search_filters_visible_tasks() {
        let (mut app, _dir) = app_with(&["Write filters", "Review domain"]);
        press(&mut app, KeyCode::Char('/'));
        type_str(&mut app, "filt");

        assert_eq!(app.visible.len(), 1);

        press(&mut app, KeyCode::Enter);
        assert_eq!(app.filter, "filt");
    }

    #[test]
    fn escape_cancels_search() {
        let (mut app, _dir) = app_with(&["Write filters", "Review domain"]);
        press(&mut app, KeyCode::Char('/'));
        type_str(&mut app, "filt");
        press(&mut app, KeyCode::Esc);

        assert_eq!(app.filter, "");
        assert_eq!(app.visible.len(), 2);
    }

    #[test]
    fn navigation_clamps_at_bounds() {
        let (mut app, _dir) = app_with(&["One", "Two"]);
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected, 1);

        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn space_toggles_done_and_persists() {
        let (mut app, dir) = app_with(&["Finish me"]);
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(app.data.tasks[0].status, Status::Done);

        let loaded = JsonRepository::new(dir.path().join("data.json"))
            .load()
            .unwrap();
        assert_eq!(loaded.tasks[0].status, Status::Done);
    }

    #[test]
    fn add_mode_creates_task() {
        let (mut app, _dir) = app_with(&[]);
        press(&mut app, KeyCode::Char('a'));
        type_str(&mut app, "Fresh task");
        press(&mut app, KeyCode::Enter);

        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.data.tasks.len(), 1);
        assert_eq!(app.data.tasks[0].title, "Fresh task");
    }

    #[test]
    fn edit_mode_prefills_and_cancels() {
        let (mut app, _dir) = app_with(&["Old title"]);
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.input, "Old title");

        press(&mut app, KeyCode::Esc);
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.data.tasks[0].title, "Old title");
    }

    #[test]
    fn delete_removes_selected_task() {
        let (mut app, _dir) = app_with(&["A", "B"]);
        press(&mut app, KeyCode::Char('d'));

        assert_eq!(app.data.tasks.len(), 1);
        assert_eq!(app.data.tasks[0].title, "B");
    }
}
