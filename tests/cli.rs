//! End-to-end tests driving the real binary.

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn workify(dir: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("workify").unwrap();
    cmd.arg("--data-file").arg(dir.path().join("data.json"));
    cmd
}

#[test]
fn add_then_list_round_trips() {
    let dir = TempDir::new().unwrap();

    workify(&dir)
        .args(["add", "Write integration tests"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Added task #1"));

    workify(&dir)
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("Write integration tests"));
}

#[test]
fn data_file_is_created_on_first_write() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("data.json");

    workify(&dir).args(["add", "Persisted"]).assert().success();

    assert!(path.exists());
}

#[test]
fn done_hides_task_from_default_list() {
    let dir = TempDir::new().unwrap();
    workify(&dir).args(["add", "Finish me"]).assert().success();

    workify(&dir)
        .args(["done", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Completed task #1"));

    workify(&dir)
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("No tasks."));

    workify(&dir)
        .args(["list", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Finish me"));
}

#[test]
fn rm_deletes_task() {
    let dir = TempDir::new().unwrap();
    workify(&dir).args(["add", "Temporary"]).assert().success();

    workify(&dir)
        .args(["rm", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Removed task #1"));

    workify(&dir)
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("No tasks."));
}

#[test]
fn show_unknown_id_fails() {
    let dir = TempDir::new().unwrap();

    workify(&dir)
        .args(["show", "42"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("task #42 not found"));
}

#[test]
fn invalid_due_date_fails() {
    let dir = TempDir::new().unwrap();

    workify(&dir)
        .args(["add", "Bad date", "--due", "someday"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid due date"));
}

#[test]
fn add_with_project_requires_existing_project() {
    let dir = TempDir::new().unwrap();

    workify(&dir)
        .args(["add", "Orphan", "--project", "nope"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("project 'nope' not found"));

    workify(&dir)
        .args(["project", "add", "workify"])
        .assert()
        .success();

    workify(&dir)
        .args(["add", "Attached", "--project", "workify"])
        .assert()
        .success();
}

#[test]
fn edit_updates_task_fields() {
    let dir = TempDir::new().unwrap();
    workify(&dir).args(["add", "Draft"]).assert().success();

    workify(&dir)
        .args([
            "edit",
            "1",
            "--title",
            "Final",
            "--priority",
            "high",
            "--due",
            "2026-01-15",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Updated task #1"));

    workify(&dir)
        .args(["show", "1"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("Final")
                .and(predicate::str::contains("high"))
                .and(predicate::str::contains("2026-01-15")),
        );
}

#[test]
fn start_and_reopen_cycle() {
    let dir = TempDir::new().unwrap();
    workify(&dir).args(["add", "Work"]).assert().success();

    workify(&dir)
        .args(["start", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Started task #1"));
    workify(&dir)
        .args(["show", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Status:      doing"));

    workify(&dir).args(["done", "1"]).assert().success();
    workify(&dir)
        .args(["reopen", "1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Reopened task #1"));
    workify(&dir)
        .args(["show", "1"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("Status:      todo")
                .and(predicate::str::contains("Completed:   -")),
        );
}

#[test]
fn list_json_outputs_valid_json() {
    let dir = TempDir::new().unwrap();
    workify(&dir).args(["add", "Json me"]).assert().success();

    let assert = workify(&dir).args(["list", "--json"]).assert().success();
    let value: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).unwrap();

    assert_eq!(value[0]["title"], "Json me");
}
