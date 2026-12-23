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
