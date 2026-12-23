//! Interactive terminal UI built on ratatui and crossterm.
//!
//! Layout follows the mockup in `assets/Main.dc.html`: projects on the
//! left, tasks in the middle, detail and timer on the right.

use std::cmp::Reverse;
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, Weekday};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Cell, Clear, Gauge, List, ListItem, ListState, Paragraph, Row, Table,
    TableState, Wrap,
};
use ratatui::Frame;

use crate::domain::{Data, Priority, Status, Task};
use crate::error::WorkifyError;
use crate::repository::JsonRepository;
use crate::service;

const BG: Color = Color::Rgb(20, 26, 38);
const FG: Color = Color::Rgb(219, 226, 241);
const MUTED: Color = Color::Rgb(142, 154, 181);
const BORDER: Color = Color::Rgb(74, 86, 114);
const ACCENT: Color = Color::Rgb(127, 209, 185);
const SELECTED_BG: Color = Color::Rgb(42, 53, 80);
const DARK: Color = Color::Rgb(16, 21, 31);
const KEY_COLOR: Color = Color::Rgb(242, 204, 107);
const RED: Color = Color::Rgb(255, 143, 135);
const TODAY_GOAL_SECONDS: u64 = 8 * 60 * 60;

/// Run the interactive TUI until the user quits.
pub fn run(repo: JsonRepository) -> Result<(), WorkifyError> {
    let data = repo.load()?;
    let mut app = App::new(data, repo);

    let mut terminal = ratatui::try_init()?;
    let result = run_loop(&mut terminal, &mut app);
    app.stop_timer();
    ratatui::try_restore()?;
    result
}

fn run_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<(), WorkifyError> {
    while !app.should_quit {
        terminal.draw(|frame| app.render(frame))?;
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key);
                }
            }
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

/// Panel holding keyboard focus; `Tab` cycles through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Projects,
    Tasks,
    Detail,
}

impl Focus {
    fn next(self) -> Self {
        match self {
            Focus::Projects => Focus::Tasks,
            Focus::Tasks => Focus::Detail,
            Focus::Detail => Focus::Projects,
        }
    }

    fn prev(self) -> Self {
        match self {
            Focus::Projects => Focus::Detail,
            Focus::Detail => Focus::Tasks,
            Focus::Tasks => Focus::Projects,
        }
    }
}

/// A running focus timer for a task.
#[derive(Debug)]
struct RunningTimer {
    task_id: u32,
    started_at: Instant,
}

/// All TUI state.
struct App {
    data: Data,
    repo: JsonRepository,
    /// Ids of the tasks currently visible, in display order.
    visible: Vec<u32>,
    /// Index into `visible`.
    selected: usize,
    /// Index into the project list; 0 means "all projects".
    selected_project: usize,
    focus: Focus,
    mode: Mode,
    /// Text buffer for the active input mode.
    input: String,
    /// Active title filter.
    filter: String,
    timer: Option<RunningTimer>,
    report_open: bool,
    /// Transient message shown in the header.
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
            selected_project: 0,
            focus: Focus::Tasks,
            mode: Mode::Normal,
            input: String::new(),
            filter: String::new(),
            timer: None,
            report_open: false,
            status: None,
            should_quit: false,
        };
        app.refresh();
        app
    }

    /// Id of the project filter, if one is selected.
    fn project_filter(&self) -> Option<u32> {
        if self.selected_project == 0 {
            None
        } else {
            self.data
                .projects
                .get(self.selected_project - 1)
                .map(|project| project.id)
        }
    }

    /// Recompute the visible task ids and clamp the selection.
    fn refresh(&mut self) {
        if self.selected_project > self.data.projects.len() {
            self.selected_project = self.data.projects.len();
        }
        let needle = self.filter.to_lowercase();
        let project_id = self.project_filter();

        let mut tasks: Vec<&Task> = self
            .data
            .tasks
            .iter()
            .filter(|task| project_id.is_none_or(|id| task.project_id == Some(id)))
            .filter(|task| needle.is_empty() || task.title.to_lowercase().contains(&needle))
            .collect();
        tasks.sort_by_key(|task| {
            (
                task.status.is_done(),
                Reverse(task.priority),
                task.due.is_none(),
                task.due,
                task.id,
            )
        });
        self.visible = tasks.into_iter().map(|task| task.id).collect();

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

    /// Persist the current data, reporting failures in the header.
    fn persist(&mut self) {
        if let Err(err) = self.repo.save(&self.data) {
            self.status = Some(format!("save failed: {err}"));
        }
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if self.report_open {
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('r') | KeyCode::Char('q') => {
                    self.report_open = false;
                }
                _ => {}
            }
            return;
        }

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
            KeyCode::Tab => self.focus = self.focus.next(),
            KeyCode::BackTab => self.focus = self.focus.prev(),
            KeyCode::Char('j') | KeyCode::Down => self.move_active(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_active(-1),
            KeyCode::Char('g') | KeyCode::Home => self.jump_active(false),
            KeyCode::Char('G') | KeyCode::End => self.jump_active(true),
            KeyCode::Char(' ') => {
                if self.focus == Focus::Projects {
                    self.focus = Focus::Tasks;
                } else {
                    self.toggle_done();
                }
            }
            KeyCode::Enter => {
                if self.focus == Focus::Projects {
                    self.focus = Focus::Tasks;
                } else {
                    self.toggle_done();
                }
            }
            KeyCode::Char('s') => self.toggle_timer(),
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
            KeyCode::Char('r') => self.report_open = true,
            _ => {}
        }
    }

    fn move_active(&mut self, delta: isize) {
        match self.focus {
            Focus::Projects => self.move_project(delta),
            Focus::Tasks => self.move_selection(delta),
            Focus::Detail => {}
        }
    }

    fn jump_active(&mut self, last: bool) {
        match self.focus {
            Focus::Projects => {
                self.selected_project = if last { self.data.projects.len() } else { 0 };
                self.selected = 0;
                self.refresh();
            }
            Focus::Tasks => {
                self.selected = if last {
                    self.visible.len().saturating_sub(1)
                } else {
                    0
                };
            }
            Focus::Detail => {}
        }
    }

    fn move_project(&mut self, delta: isize) {
        let max = self.data.projects.len() as isize;
        let next = (self.selected_project as isize + delta).clamp(0, max) as usize;
        if next != self.selected_project {
            self.selected_project = next;
            self.selected = 0;
            self.refresh();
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
        if self.timer.as_ref().is_some_and(|timer| timer.task_id == id) {
            self.stop_timer();
        }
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
            self.refresh();
        }
    }

    /// Start the timer on the selected task, or stop it if it is already running there.
    fn toggle_timer(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        if self.timer.as_ref().is_some_and(|timer| timer.task_id == id) {
            self.stop_timer();
            return;
        }

        self.stop_timer();
        match service::start_task(&mut self.data, id) {
            Ok(()) => {
                self.timer = Some(RunningTimer {
                    task_id: id,
                    started_at: Instant::now(),
                });
                self.persist();
            }
            Err(err) => self.status = Some(err.to_string()),
        }
    }

    /// Stop the running timer, record its elapsed time and persist.
    fn stop_timer(&mut self) {
        let Some(timer) = self.timer.take() else {
            return;
        };
        let elapsed = timer.started_at.elapsed().as_secs();
        if elapsed > 0 {
            let _ = service::record_tracked_time(
                &mut self.data,
                timer.task_id,
                elapsed,
                Local::now().date_naive(),
            );
        }
        self.persist();
    }

    fn running_elapsed(&self) -> Option<(u32, u64)> {
        self.timer
            .as_ref()
            .map(|timer| (timer.task_id, timer.started_at.elapsed().as_secs()))
    }

    /// Focused seconds today, including the running timer segment.
    fn today_focus_seconds(&self) -> u64 {
        let recorded = service::focus_seconds_on(&self.data, Local::now().date_naive());
        recorded.saturating_add(self.running_elapsed().map_or(0, |(_, elapsed)| elapsed))
    }

    fn delete_selected(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        if self.timer.as_ref().is_some_and(|timer| timer.task_id == id) {
            self.timer = None;
        }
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
                let mut created_id = None;
                if !title.is_empty() {
                    let result = match self.mode {
                        Mode::Add => {
                            let project_id = self.project_filter();
                            match service::add_task(
                                &mut self.data,
                                service::NewTask {
                                    title,
                                    project_id,
                                    ..Default::default()
                                },
                            ) {
                                Ok(id) => {
                                    created_id = Some(id);
                                    Ok(())
                                }
                                Err(err) => Err(err),
                            }
                        }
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
                            if let Some(id) = created_id {
                                if let Some(position) =
                                    self.visible.iter().position(|visible| *visible == id)
                                {
                                    self.selected = position;
                                }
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
        let area = frame.area();
        frame.render_widget(Block::default().style(Style::new().bg(BG).fg(FG)), area);

        let [header_area, main_area, today_area, footer_area] =
            Layout::vertical([
                Constraint::Length(1),
                Constraint::Min(0),
                Constraint::Length(3),
                Constraint::Length(1),
            ])
            .spacing(1)
            .areas(area);

        let [projects_area, tasks_area, right_area] = Layout::horizontal([
            Constraint::Percentage(18),
            Constraint::Percentage(54),
            Constraint::Percentage(28),
        ])
        .spacing(1)
        .areas(main_area);

        let [detail_area, chrono_area] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(5)])
                .spacing(1)
                .areas(right_area);

        self.render_header(frame, header_area);
        self.render_projects(frame, projects_area);
        self.render_tasks(frame, tasks_area);
        self.render_detail(frame, detail_area);
        self.render_chrono(frame, chrono_area);
        self.render_today(frame, today_area);
        self.render_footer(frame, footer_area);

        if self.report_open {
            self.render_report(frame, area);
        }
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let [left_area, right_area] =
            Layout::horizontal([Constraint::Min(10), Constraint::Length(32)])
                .spacing(1)
                .areas(area);

        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "workify",
                Style::new().fg(FG).add_modifier(Modifier::BOLD),
            ))),
            left_area,
        );

        let right = match &self.status {
            Some(status) => Line::from(Span::styled(status.clone(), Style::new().fg(RED))),
            None => {
                let today = Local::now().date_naive();
                Line::from(Span::styled(
                    format!("{} {}", weekday_fr(today.weekday()), today.format("%d/%m/%Y")),
                    Style::new().fg(MUTED),
                ))
            }
        };
        frame.render_widget(Paragraph::new(right).alignment(Alignment::Right), right_area);
    }

    fn render_projects(&self, frame: &mut Frame, area: Rect) {
        let total = self.data.tasks.len();
        let mut items = vec![project_line(area.width, self.selected_project == 0, "Tous", total)];
        for (index, project) in self.data.projects.iter().enumerate() {
            let count = self
                .data
                .tasks
                .iter()
                .filter(|task| task.project_id == Some(project.id))
                .count();
            items.push(project_line(
                area.width,
                self.selected_project == index + 1,
                &project.name,
                count,
            ));
        }

        let list = List::new(items)
            .block(panel_block("Projets", self.focus == Focus::Projects))
            .highlight_style(
                Style::new()
                    .bg(SELECTED_BG)
                    .fg(FG)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("");

        let mut state = ListState::default();
        state.select(Some(self.selected_project));
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn render_tasks(&self, frame: &mut Frame, area: Rect) {
        let today = Local::now().date_naive();
        let mut rows: Vec<Row> = self
            .visible
            .iter()
            .filter_map(|id| self.data.tasks.iter().find(|task| task.id == *id))
            .map(|task| {
                let marker = match task.status {
                    Status::Todo => "[ ]",
                    Status::Doing => "[▶]",
                    Status::Done => "[x]",
                };
                let due = task
                    .due
                    .map(|date| date.format("%d/%m").to_string())
                    .unwrap_or_else(|| "-".to_string());
                let overdue = task.due.is_some_and(|date| date < today) && !task.status.is_done();

                Row::new(vec![
                    Cell::from(task.id.to_string()),
                    Cell::from(Span::styled(marker, marker_style(task.status))),
                    Cell::from(Span::styled(task.title.clone(), title_style(task.status))),
                    Cell::from(Span::styled(
                        priority_symbol(task.priority),
                        priority_style(task.priority),
                    )),
                    Cell::from(Span::styled(due, due_style(overdue))),
                ])
            })
            .collect();

        if rows.is_empty() {
            rows.push(Row::new(vec![Cell::from(Span::styled(
                "Aucune tâche",
                Style::new().fg(MUTED),
            ))]));
        }

        let header = Row::new(vec!["id", "", "Tâche", "Pri", "Échéance"])
            .style(Style::new().fg(MUTED));

        let table = Table::new(
            rows,
            [
                Constraint::Length(4),
                Constraint::Length(5),
                Constraint::Min(12),
                Constraint::Length(3),
                Constraint::Length(8),
            ],
        )
        .block(panel_block("Tâches", self.focus == Focus::Tasks))
        .header(header)
        .column_spacing(1)
        .row_highlight_style(
            Style::new()
                .bg(ACCENT)
                .fg(DARK)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("");

        let mut state = TableState::default();
        if !self.visible.is_empty() {
            state.select(Some(self.selected));
        }
        frame.render_stateful_widget(table, area, &mut state);
    }

    fn render_detail(&self, frame: &mut Frame, area: Rect) {
        let block = panel_block("Détail", self.focus == Focus::Detail);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let Some(task) = self.selected_task() else {
            frame.render_widget(
                Paragraph::new(Span::styled(
                    "Aucune tâche sélectionnée",
                    Style::new().fg(MUTED),
                )),
                inner,
            );
            return;
        };

        let project = task
            .project_id
            .and_then(|id| self.data.projects.iter().find(|project| project.id == id))
            .map(|project| project.name.as_str())
            .unwrap_or("-");
        let due = task
            .due
            .map(|date| date.format("%d/%m/%Y").to_string())
            .unwrap_or_else(|| "-".to_string());
        let tags = if task.tags.is_empty() {
            "-".to_string()
        } else {
            task.tags.join(", ")
        };

        let [rows_area, description_area] =
            Layout::vertical([Constraint::Length(4), Constraint::Min(0)]).areas(inner);

        let lines = vec![
            kv_line("Projet", project, Style::new().fg(FG), inner.width),
            kv_line(
                "Priorité",
                priority_label_fr(task.priority),
                priority_style(task.priority),
                inner.width,
            ),
            kv_line("Échéance", &due, Style::new().fg(FG), inner.width),
            kv_line("Tags", &tags, Style::new().fg(FG), inner.width),
        ];
        frame.render_widget(Paragraph::new(lines), rows_area);

        let description = task.description.as_deref().unwrap_or("");
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled(description, Style::new().fg(MUTED))),
            ])
            .wrap(Wrap { trim: true }),
            description_area,
        );
    }

    fn render_chrono(&self, frame: &mut Frame, area: Rect) {
        let (big, subtitle, running) = match self.running_elapsed() {
            Some((task_id, elapsed)) => {
                let total = self
                    .data
                    .tasks
                    .iter()
                    .find(|task| task.id == task_id)
                    .map_or(elapsed, |task| task.tracked_seconds.saturating_add(elapsed));
                (
                    format_clock(elapsed),
                    format!("tâche #{task_id} · total {}", format_duration_fr(total)),
                    true,
                )
            }
            None => match self.selected_task() {
                Some(task) => (
                    format_clock(task.tracked_seconds),
                    format!(
                        "tâche #{} · total {}",
                        task.id,
                        format_duration_fr(task.tracked_seconds)
                    ),
                    false,
                ),
                None => ("--:--:--".to_string(), "aucune tâche".to_string(), false),
            },
        };

        let big_style = if running {
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(FG).add_modifier(Modifier::BOLD)
        };
        let paragraph = Paragraph::new(vec![
            Line::from(Span::styled(big, big_style)),
            Line::from(Span::styled(subtitle, Style::new().fg(MUTED))),
        ])
        .block(panel_block("Chrono", false))
        .alignment(Alignment::Center);
        frame.render_widget(paragraph, area);
    }

    fn render_today(&self, frame: &mut Frame, area: Rect) {
        let block = panel_block("Aujourd’hui", false);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let [gauge_area, label_area] =
            Layout::horizontal([Constraint::Min(10), Constraint::Length(18)])
                .spacing(1)
                .areas(inner);

        let seconds = self.today_focus_seconds();
        let percent = ((seconds.saturating_mul(100)) / TODAY_GOAL_SECONDS).min(100) as u16;
        let gauge = Gauge::default()
            .gauge_style(Style::new().fg(ACCENT).bg(SELECTED_BG))
            .percent(percent)
            .label("");
        frame.render_widget(gauge, gauge_area);

        let label = Line::from(vec![
            Span::styled(format_duration_fr(seconds), Style::new().fg(FG)),
            Span::styled(" sur 8 h", Style::new().fg(MUTED)),
        ]);
        frame.render_widget(Paragraph::new(label), label_area);
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect) {
        if matches!(self.mode, Mode::Search | Mode::Add | Mode::Edit) {
            let prompt = match self.mode {
                Mode::Search => "chercher",
                Mode::Add => "nouvelle tâche",
                Mode::Edit => "éditer le titre",
                Mode::Normal => unreachable!(),
            };
            let line = Line::from(vec![
                Span::styled(
                    format!("{prompt}: "),
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("{}▏", self.input)),
            ]);
            frame.render_widget(Paragraph::new(line), area);
            return;
        }

        let shortcuts: [(&str, &str); 8] = [
            ("↑↓", "naviguer"),
            ("Tab", "panneau"),
            ("a", "ajouter"),
            ("Espace", "terminer"),
            ("s", "chrono"),
            ("/", "chercher"),
            ("r", "rapport"),
            ("q", "quitter"),
        ];
        let mut spans = Vec::new();
        for (index, (key, label)) in shortcuts.iter().enumerate() {
            if index > 0 {
                spans.push(Span::raw("  "));
            }
            spans.push(Span::styled(
                *key,
                Style::new().fg(KEY_COLOR).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw(format!(" {label}")));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), area);
    }

    fn render_report(&self, frame: &mut Frame, area: Rect) {
        let popup = centered_rect(70, 55, area);
        frame.render_widget(Clear, popup);

        let today = Local::now().date_naive();
        let open = self
            .data
            .tasks
            .iter()
            .filter(|task| task.status == Status::Todo)
            .count();
        let doing = self
            .data
            .tasks
            .iter()
            .filter(|task| task.status == Status::Doing)
            .count();
        let done = self
            .data
            .tasks
            .iter()
            .filter(|task| task.status.is_done())
            .count();
        let overdue = self
            .data
            .tasks
            .iter()
            .filter(|task| task.due.is_some_and(|date| date < today) && !task.status.is_done())
            .count();
        let tracked_total: u64 = self
            .data
            .tasks
            .iter()
            .map(|task| task.tracked_seconds)
            .sum::<u64>()
            .saturating_add(self.running_elapsed().map_or(0, |(_, elapsed)| elapsed));

        let mut lines = vec![
            Line::from(format!("Tâches : {open} à faire · {doing} en cours · {done} terminées")),
            Line::from(format!("En retard : {overdue}")),
            Line::from(format!(
                "Temps aujourd’hui : {} sur 8 h",
                format_duration_fr(self.today_focus_seconds())
            )),
            Line::from(format!("Temps suivi total : {}", format_duration_fr(tracked_total))),
            Line::from(""),
            Line::from(Span::styled("Projets", Style::new().add_modifier(Modifier::BOLD))),
        ];
        if self.data.projects.is_empty() {
            lines.push(Line::from(Span::styled(
                "Aucun projet",
                Style::new().fg(MUTED),
            )));
        }
        for project in &self.data.projects {
            let count = self
                .data
                .tasks
                .iter()
                .filter(|task| task.project_id == Some(project.id))
                .count();
            lines.push(Line::from(format!("{} : {count}", project.name)));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Échap pour fermer",
            Style::new().fg(MUTED),
        )));

        let paragraph = Paragraph::new(lines)
            .block(panel_block("Rapport", true))
            .wrap(Wrap { trim: true });
        frame.render_widget(paragraph, popup);
    }
}

fn panel_block(title: &str, focused: bool) -> Block<'static> {
    let color = if focused { ACCENT } else { BORDER };
    Block::default()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
        .border_style(Style::new().fg(color))
        .title_style(Style::new().fg(color))
        .style(Style::new().bg(BG).fg(FG))
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let [vertical] = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .areas(area);
    let [horizontal] = Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .areas(vertical);
    horizontal
}

/// One project row: optional cursor, name on the left, count on the right.
fn project_line(width: u16, selected: bool, name: &str, count: usize) -> ListItem<'static> {
    let prefix = if selected { "▸ " } else { "  " };
    let count_text = count.to_string();
    let inner = width.saturating_sub(2) as usize;
    let used = prefix.chars().count() + name.chars().count() + count_text.len();
    let spaces = inner.saturating_sub(used + 1).max(1);
    ListItem::new(format!(
        "{prefix}{name}{}{count_text}",
        " ".repeat(spaces)
    ))
}

/// One label/value row with the value pushed to the right edge.
fn kv_line(label: &str, value: &str, value_style: Style, width: u16) -> Line<'static> {
    let spaces = (width as usize)
        .saturating_sub(label.chars().count() + value.chars().count() + 1)
        .max(1);
    Line::from(vec![
        Span::styled(label.to_string(), Style::new().fg(MUTED)),
        Span::raw(" ".repeat(spaces)),
        Span::styled(value.to_string(), value_style),
    ])
}

fn marker_style(status: Status) -> Style {
    match status {
        Status::Todo => Style::new().fg(FG),
        Status::Doing => Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        Status::Done => Style::new().fg(MUTED),
    }
}

fn title_style(status: Status) -> Style {
    if status.is_done() {
        Style::new().fg(MUTED).add_modifier(Modifier::CROSSED_OUT)
    } else {
        Style::new().fg(FG)
    }
}

fn priority_symbol(priority: Priority) -> &'static str {
    match priority {
        Priority::High => "▲",
        Priority::Medium => "■",
        Priority::Low => "▽",
    }
}

fn priority_style(priority: Priority) -> Style {
    match priority {
        Priority::High => Style::new().fg(RED).add_modifier(Modifier::BOLD),
        Priority::Medium => Style::new().fg(FG),
        Priority::Low => Style::new().fg(MUTED),
    }
}

fn due_style(overdue: bool) -> Style {
    if overdue {
        Style::new().fg(RED).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(MUTED)
    }
}

fn priority_label_fr(priority: Priority) -> &'static str {
    match priority {
        Priority::Low => "bas",
        Priority::Medium => "moyen",
        Priority::High => "haut",
    }
}

fn weekday_fr(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "lun.",
        Weekday::Tue => "mar.",
        Weekday::Wed => "mer.",
        Weekday::Thu => "jeu.",
        Weekday::Fri => "ven.",
        Weekday::Sat => "sam.",
        Weekday::Sun => "dim.",
    }
}

/// Format a duration as `HH:MM:SS`.
fn format_clock(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Format a duration in French, e.g. `3 h 10` or `42 min`.
fn format_duration_fr(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours > 0 {
        format!("{hours} h {minutes:02}")
    } else {
        format!("{minutes} min")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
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

    fn render_to_string(app: &App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| app.render(frame)).unwrap();

        let buffer = terminal.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                if let Some(cell) = buffer.cell((x, y)) {
                    text.push_str(cell.symbol());
                }
            }
            text.push('\n');
        }
        text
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
    fn tab_cycles_focus() {
        let (mut app, _dir) = app_with(&["One"]);
        assert_eq!(app.focus, Focus::Tasks);

        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::Detail);

        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::Projects);

        press(&mut app, KeyCode::Tab);
        assert_eq!(app.focus, Focus::Tasks);
    }

    #[test]
    fn project_navigation_filters_tasks() {
        let dir = TempDir::new().unwrap();
        let repo = JsonRepository::new(dir.path().join("data.json"));
        let mut data = Data::new();
        let workify = service::add_project(&mut data, "workify").unwrap();
        service::add_task(
            &mut data,
            service::NewTask {
                title: "In workify".to_string(),
                project_id: Some(workify),
                ..Default::default()
            },
        )
        .unwrap();
        service::add_task(
            &mut data,
            service::NewTask {
                title: "Loose".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
        let mut app = App::new(data, repo);
        app.focus = Focus::Projects;

        press(&mut app, KeyCode::Char('j'));
        assert_eq!(app.selected_project, 1);
        assert_eq!(app.visible.len(), 1);
        assert_eq!(app.selected_task().unwrap().title, "In workify");

        press(&mut app, KeyCode::Char('k'));
        assert_eq!(app.visible.len(), 2);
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
    fn timer_records_tracked_time_on_stop() {
        let (mut app, dir) = app_with(&["Timed task"]);
        press(&mut app, KeyCode::Char('s'));
        assert!(app.timer.is_some());
        assert_eq!(app.data.tasks[0].status, Status::Doing);

        app.timer.as_mut().unwrap().started_at = Instant::now() - Duration::from_secs(65);
        press(&mut app, KeyCode::Char('s'));

        assert!(app.timer.is_none());
        assert!(app.data.tasks[0].tracked_seconds >= 65);

        let loaded = JsonRepository::new(dir.path().join("data.json"))
            .load()
            .unwrap();
        assert!(loaded.tasks[0].tracked_seconds >= 65);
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

    #[test]
    fn renders_the_mockup_panels() {
        let (app, _dir) = app_with(&["Corriger l’API paiement"]);
        let text = render_to_string(&app, 110, 40);

        assert!(text.contains("workify"), "missing header:\n{text}");
        assert!(text.contains("Projets"), "missing projects panel:\n{text}");
        assert!(text.contains("Tous"), "missing all-projects row:\n{text}");
        assert!(text.contains("Tâches"), "missing tasks panel:\n{text}");
        assert!(text.contains("Tâche"), "missing task column:\n{text}");
        assert!(text.contains("Corriger l’API paiement"), "missing task:\n{text}");
        assert!(text.contains("Détail"), "missing detail panel:\n{text}");
        assert!(text.contains("Chrono"), "missing chrono panel:\n{text}");
        assert!(text.contains("Aujourd’hui"), "missing today panel:\n{text}");
        assert!(text.contains("naviguer"), "missing footer shortcuts:\n{text}");
        assert!(text.contains("quitter"), "missing footer shortcuts:\n{text}");
    }
}
