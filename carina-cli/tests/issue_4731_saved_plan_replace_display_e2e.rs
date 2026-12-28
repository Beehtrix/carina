//! Saved-plan apply must redraw a replaced resource with the same rows as `plan` (#4731).
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use tempfile::TempDir;

struct Scenario {
    _temp: TempDir,
    project: PathBuf,
}

fn config(replacement_key: &str) -> String {
    format!(
        "let a = mock.test.resource {{\n  name = \"a\"\n  replacement_key = \"{replacement_key}\"\n}}\n"
    )
}

fn consumer_config(name: &str, replacement_key: &str) -> String {
    format!(
        "let cert = mock.test.resource {{\n  name            = \"{name}\"\n  replacement_key = \"{replacement_key}\"\n}}\n\
         let dist = mock.test.resource {{\n  name    = \"dist\"\n  comment = cert.identifier\n}}\n"
    )
}

impl Scenario {
    fn new(main: String) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().to_owned();
        fs::write(project.join("providers.crn"), "provider mock {}\n").unwrap();
        fs::write(
            project.join("backend.crn"),
            "backend local { path = \"carina.state.json\" }\n",
        )
        .unwrap();
        fs::write(project.join("main.crn"), main).unwrap();
        let scenario = Self {
            _temp: temp,
            project,
        };
        assert_success("carina init", &scenario.run(&["init", "."]));
        scenario
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_carina"));
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("CARINA_MOCK_") {
                command.env_remove(name);
            }
        }
        command
            .current_dir(&self.project)
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .env(
                "CARINA_MOCK_STATE_FILE",
                self.project.join("mock-provider-state.json"),
            )
            .env("CARINA_MOCK_OP_LOG", self.project.join("operations.log"))
            .args(args)
            .output()
            .expect("run carina")
    }
}

fn assert_success(label: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{label} failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn assert_replacement_rows(label: &str, rendered: &str) {
    assert!(
        rendered.contains("replacement_key: 'k1' → 'k2'"),
        "{label} must show the replacement row:\n{rendered}"
    );
    assert!(
        !rendered.contains("identifier:"),
        "{label} must not show an identifier row:\n{rendered}"
    );
}

#[test]
fn saved_plan_apply_redraws_replace_without_removed_identifier_row() {
    let scenario = Scenario::new(config("k1"));
    assert_success(
        "initial apply",
        &scenario.run(&["apply", "--auto-approve", "."]),
    );
    fs::write(scenario.project.join("main.crn"), config("k2")).unwrap();

    let preview = scenario.run(&["plan", "."]);
    assert_success("plan preview", &preview);
    assert_replacement_rows("plan preview", &stdout(&preview));

    let saved = scenario.run(&["plan", "--out", "change.plan.json", "."]);
    assert_success("plan --out", &saved);

    let applied = scenario.run(&["apply", "change.plan.json", "--auto-approve"]);
    assert_success("saved-plan apply", &applied);
    assert_replacement_rows("saved-plan apply", &stdout(&applied));
}

#[test]
fn saved_plan_apply_redraws_create_before_destroy_replace_without_removed_identifier_row() {
    let scenario = Scenario::new(consumer_config("cert1", "k1"));
    assert_success(
        "initial apply",
        &scenario.run(&["apply", "--auto-approve", "."]),
    );
    fs::write(
        scenario.project.join("main.crn"),
        consumer_config("cert2", "k2"),
    )
    .unwrap();

    let preview = scenario.run(&["plan", "."]);
    assert_success("plan preview", &preview);
    assert_replacement_rows("plan preview", &stdout(&preview));

    let saved = scenario.run(&["plan", "--out", "change.plan.json", "."]);
    assert_success("plan --out", &saved);

    let applied = scenario.run(&["apply", "change.plan.json", "--auto-approve"]);
    assert_success("saved-plan apply", &applied);
    let rendered = stdout(&applied);
    assert_replacement_rows("saved-plan apply", &rendered);
    assert!(
        rendered.contains("create before destroy"),
        "saved-plan apply must keep the create-before-destroy rows:\n{rendered}"
    );
}
