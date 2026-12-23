<p align="center">
  <img src="assets/logo.png" alt="workify logo" width="210">
</p>

<p align="center">
  <img src="assets/banner.svg" alt="workify banner" width="100%">
</p>

<h1 align="center">workify</h1>

<p align="center">
  <a href="https://github.com/eloi-charly/workify/actions/workflows/ci.yml"><img alt="build" src="https://img.shields.io/github/actions/workflow/status/eloi-charly/workify/ci.yml?style=flat-square"></a>
  <a href="LICENSE"><img alt="license: MIT" src="https://img.shields.io/badge/license-MIT-blue?style=flat-square"></a>
  <a href="https://crates.io/crates/ratatui"><img alt="ratatui on crates.io" src="https://img.shields.io/crates/v/ratatui?style=flat-square&amp;label=ratatui"></a>
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/rust-2024%20edition-orange?style=flat-square">
  <img alt="CLI terminal tool" src="https://img.shields.io/badge/CLI-terminal%20tool-teal?style=flat-square">
</p>

> **workify** — organize tasks, projects and focus time, right from your terminal.

A powerful and extensible CLI productivity and task management tool. Organize tasks, manage projects, track progress, and streamline your daily workflow directly from your terminal — no account, no cloud sync, just one local JSON file that you own.

Built in Rust, workify is fast to start, safe to script, and pleasant to use interactively. Every command is available both as a scriptable CLI and, in the `ui` command, as a full-screen terminal interface with projects, task details, a focus timer and a daily progress bar.

**Contents**

- [Features](#features)
- [Installation](#installation)
- [How to Use](#how-to-use)
- [Demo](#demo)
- [License](#license)

## Features

- **Tasks** with status (`todo`, `doing`, `done`), priority, due dates, tags, project and description.
- **Rich listing**: filter by project, tags, status or priority, search titles, and sort by priority, due date or creation date.
- **Flexible due dates**: absolute dates (`2027-01-15`) or natural shortcuts (`today`, `tomorrow`, `+3d`, `+2w`).
- **Projects** to group related work, with counts and one-command filtering.
- **Interactive TUI** (powered by [ratatui](https://ratatui.rs)): project and task panels, details pane, live search, focus timer and daily goal progress.
- **Focus timer**: start a timer on any task, track time per task and see your progress toward an 8-hour daily goal.
- **Scriptable**: machine-readable JSON output with `--json`, stable exit codes and predictable messages.
- **Safe storage**: atomic writes, a versioned data file, and automatic creation on first use. Works fully offline.

## Installation

### Install with Scoop (Windows)

The easiest way on Windows is [Scoop](https://scoop.sh) — no Rust toolchain needed. If Scoop is not installed yet, run this once from a regular (non-admin) PowerShell, then reopen the terminal:

```powershell
Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser
Invoke-RestMethod -Uri https://get.scoop.sh | Invoke-Expression
```

Then add the bucket (only once per machine) and install workify:

```powershell
scoop bucket add eloi-charly https://github.com/eloi-charly/workify
scoop install eloi-charly/workify
workify --version
```

Update later with `scoop update workify`, remove with `scoop uninstall workify`.

### Prerequisites

You need [Rust](https://www.rust-lang.org/tools/install) (which provides `cargo`). On every platform, install it with rustup:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Linux / macOS
```

On Windows, download and run `rustup-init.exe` from <https://www.rust-lang.org/tools/install>, then open a **new** terminal.

### Install from source (Windows, Linux, macOS)

```bash
git clone https://github.com/eloi-charly/workify.git
cd workify
cargo install --path .
```

`cargo install` compiles workify in release mode and copies the binary to your Cargo bin directory (`~/.cargo/bin` on Linux/macOS, `%USERPROFILE%\.cargo\bin` on Windows). Make sure that directory is in your `PATH` (see below), then verify:

```bash
workify --version
workify --help
```

> Installation from [crates.io](https://crates.io) (`cargo install workify`) will be available once the first release is published.

### Windows

After `cargo install --path .`, open a new PowerShell window and run `workify --version`. If Windows reports that `workify` is not recognized, add the Cargo bin directory to your `PATH` for the current session:

```powershell
$env:Path += ";$env:USERPROFILE\.cargo\bin"
```

To make it permanent, open **Settings → System → About → Advanced system settings → Environment Variables**, edit `Path` in your user variables, and add `%USERPROFILE%\.cargo\bin`.

Alternatively, build without installing and run the binary directly:

```powershell
cargo build --release
.\target\release\workify.exe --help
```

### Linux

If `workify` is not found after installation, add the Cargo bin directory to your `PATH`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Add the same line to `~/.bashrc` (or `~/.zshrc`) to make it permanent, then open a new terminal.

### macOS

Same as Linux — add the Cargo bin directory to your `PATH` (macOS uses zsh by default):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Add the line to `~/.zprofile` to make it permanent, then open a new terminal.

## How to Use

### Quick start

```bash
workify project add rust-basics
workify add "Understand ownership and references" --project rust-basics --priority high --due +2d --tag rust --tag ownership
workify add "Learn basic Rust syntax" --priority high --due tomorrow --tag rust --tag basics
workify list
workify start 1
workify done 1
workify list --all
```

### Global options

These flags work with every subcommand and can be placed before or after it:

| Option | Description |
| --- | --- |
| `--data-file <PATH>` | Use a specific data file (highest priority, see [Data file](#data-file)). |
| `--json` | Print machine-readable JSON (`list`, `show`, `project list`). |
| `--no-color` | Disable colored output. |
| `-h`, `--help` | Show help for workify or a subcommand. |
| `-V`, `--version` | Print the version. |

The `WORKIFY_DATA_DIR` environment variable points to a *directory* containing `data.json` and is used when `--data-file` is not given:

```bash
export WORKIFY_DATA_DIR="$HOME/my-workify-data"   # Linux / macOS
```

```powershell
$env:WORKIFY_DATA_DIR = "C:\Users\you\my-workify-data"   # Windows (PowerShell)
```

### Commands

| Command | Description |
| --- | --- |
| `add <title>` | Create a task. Options: `-p/--project <name>`, `-t/--tag <tag>` (repeatable), `--priority low\|medium\|high`, `--due <date>`. |
| `list` | List tasks (open tasks by default). Filters: `-p/--project`, `-t/--tag`, `--status`, `--priority`, `--search`, `--sort priority\|due\|created`, `-a/--all` to include done tasks. |
| `show <id>` | Display one task in detail. |
| `edit <id>` | Update fields: `--title`, `--priority`, `--due` (empty string clears it), `--project`, `-t/--tag` (adds tags). |
| `start <id>` | Mark a task as in progress (`doing`). |
| `done <id>...` | Mark one or more tasks as done. |
| `reopen <id>...` | Move tasks back to `todo`. |
| `rm <id>...` | Delete one or more tasks. |
| `project add <name>` | Create a project. |
| `project list` | List projects with their task counts. |
| `project rm <name>` | Delete a project; its tasks become unassigned. |
| `ui` | Open the interactive terminal UI. |

Examples:

```bash
workify add "Review pull requests" --priority medium --due +5d --tag team
workify list --tag rust --status todo --sort due
workify list --search parser --all
workify edit 3 --priority high --due +1w --tag urgent
workify edit 3 --due ""
workify done 1 2 3
workify rm 4
workify project list
```

### Due dates

The `--due` option accepts:

- an absolute date: `2027-01-15`
- `today` and `tomorrow`
- relative offsets: `+3d` (in 3 days), `+2w` (in 2 weeks)

### Data file

workify stores everything in a single JSON file. It is resolved in this order:

1. `--data-file <PATH>` — an explicit file path.
2. `WORKIFY_DATA_DIR` — a directory containing `data.json`.
3. The platform default data directory:

| OS | Default location |
| --- | --- |
| Windows | `%APPDATA%\workify\data.json` |
| Linux | `~/.local/share/workify/data.json` |
| macOS | `~/Library/Application Support/workify/data.json` |

The file (and its parent directories) are created automatically on the first write. Saves are atomic: data is written to a temporary file and renamed over the original, so a crash cannot corrupt your tasks.

### Interactive TUI (`workify ui`)

Run `workify ui` for the full-screen interface: projects on the left, tasks in the center, details and the focus timer on the right, and your daily progress at the bottom.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Navigate in the focused panel |
| `Tab` / `Shift+Tab` | Switch panel (Projects / Tasks / Detail) |
| `g` / `G` | Jump to first / last item |
| `Space` or `Enter` | Mark the selected task done (or reopen it) |
| `s` | Start/stop the focus timer on the selected task |
| `a` | Add a task |
| `e` | Edit the selected task title |
| `d` | Delete the selected task |
| `/` | Search tasks by title (live filtering) |
| `r` | Show the report (counts, overdue tasks, tracked time) |
| `q` | Quit |

Pressing `s` starts a focus timer on the selected task (and marks it `doing`); pressing it again stops the timer and records the elapsed time on the task and in the daily total shown in the **Today** progress bar at the bottom ("Aujourd'hui" in the UI, daily goal: 8 hours).

Every change made in the TUI is saved immediately.

### JSON output

`list`, `show` and `project list` accept `--json` for scripting and piping:

```bash
workify list --json | jq '.[].title'
workify show 1 --json
```

```json
{
  "id": 1,
  "title": "Understand ownership and references",
  "description": null,
  "status": "todo",
  "priority": "high",
  "due": "2026-12-25",
  "tags": ["ownership", "rust"],
  "project_id": 1,
  "created_at": "2026-12-23T09:11:45Z",
  "completed_at": null,
  "tracked_seconds": 0
}
```

## Demo

The interactive TUI (`workify ui`):

<p align="center">
  <img src="assets/screenshots/tui.svg" alt="workify TUI screenshot" width="100%">
</p>

A CLI session:

<p align="center">
  <img src="assets/screenshots/cli.svg" alt="workify CLI session screenshot" width="100%">
</p>

## License

workify is released under the **MIT License**. See the [LICENSE](LICENSE) file for the full text.
