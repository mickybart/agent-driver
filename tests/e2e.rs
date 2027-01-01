// agent-driver
// Copyright (C) 2027 pygoscelis.org
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! End-to-end test (the *real* one): the daemon is run through the real `cline` CLI on a
//! hello world scenario, one task per file following the ordered task list of the fixtures.
//!
//! The test needs cline to be already configured (authentication, model, ...) beforehand,
//! so the real run is `#[ignore]`d by default; run it with `make e2e` (see README). The
//! setup itself (fixture copy + config update) is covered by a regular test below.

use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

/// The fixture task files, in execution order (one md file per ordered task).
const TASKS: [&str; 3] = [
    "001-create-hello-e2e.md",
    "002-project-docs.md",
    "003-custom-name.md",
];

/// The key files the generated `hello-e2e` project must contain. The produced code is not
/// deterministic (each model implements it differently), so only these artifacts are checked.
const PROJECT_FILES: [&str; 4] = ["Cargo.toml", "src/main.rs", "README.md", "AGENTS.md"];

/// Fixture folder shipped with the tests.
fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/e2e")
}

/// Temporary workspace of an e2e run: input task folder, output (completed) folder, project
/// location and the updated e2e config, all under a temporary directory.
struct Workspace {
    // Kept alive for the lifetime of the workspace (never read).
    _dir: tempfile::TempDir,
    input: PathBuf,
    output: PathBuf,
    work: PathBuf,
    config: PathBuf,
}

impl Workspace {
    /// Build the workspace: copy the fixture tasks and the fixture config, updating the
    /// `{input}`, `{output}` and `{work}` placeholders with the temporary locations.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input");
        let output = dir.path().join("output");
        let work = dir.path().join("work");
        for folder in [&input, &output, &work] {
            fs::create_dir_all(folder).unwrap();
        }

        let substitutions = [
            ("{input}".to_string(), input.display().to_string()),
            ("{output}".to_string(), output.display().to_string()),
            ("{work}".to_string(), work.display().to_string()),
        ];
        copy_and_update(&fixtures_dir().join("tasks"), &input, &substitutions);

        let template = fs::read_to_string(fixtures_dir().join("config.toml")).unwrap();
        let config = dir.path().join("agent-driver-e2e.toml");
        fs::write(&config, update(&template, &substitutions)).unwrap();

        Self {
            _dir: dir,
            input,
            output,
            work,
            config,
        }
    }
}

/// Copy `src` (a folder of fixtures) into `dest`, replacing every placeholder of `substitutions`
/// in the copied text files.
fn copy_and_update(src: &Path, dest: &Path, substitutions: &[(String, String)]) {
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            fs::create_dir_all(&target).unwrap();
            copy_and_update(&path, &target, substitutions);
        } else {
            let content = fs::read_to_string(&path).unwrap();
            fs::write(&target, update(&content, substitutions)).unwrap();
        }
    }
}

/// Apply the `{placeholder}` -> `value` substitutions of a fixture content.
fn update(content: &str, substitutions: &[(String, String)]) -> String {
    let mut updated = content.to_string();
    for (placeholder, value) in substitutions {
        updated = updated.replace(placeholder, value);
    }
    updated
}

/// The setup itself is deterministic, so it is covered by a regular (non-ignored) test: the
/// fixtures are copied and the config updated with the temporary locations of the run.
#[test]
fn e2e_setup_copies_the_fixtures_and_updates_the_config() {
    let ws = Workspace::new();

    // The fixture tasks are copied to the temporary input folder, under the same names.
    for name in TASKS {
        assert!(ws.input.join(name).is_file(), "missing fixture task {name}");
    }

    // No placeholder survives the substitution in the task copies nor in the config.
    let config = fs::read_to_string(&ws.config).unwrap();
    for name in TASKS {
        let task = fs::read_to_string(ws.input.join(name)).unwrap();
        for placeholder in ["{input}", "{output}", "{work}"] {
            assert!(
                !task.contains(placeholder),
                "{name} still has {placeholder}"
            );
        }
    }
    for placeholder in ["{input}", "{output}", "{work}"] {
        assert!(
            !config.contains(placeholder),
            "config still has {placeholder}"
        );
    }

    // The config points at the temporary folders, uses the real cline with low thinking and
    // has no pre-setup command (cline is expected to be already configured).
    assert!(config.contains(&ws.input.display().to_string()));
    assert!(config.contains(&ws.output.display().to_string()));
    assert!(config.contains("quit = true"));
    assert!(config.contains("kind = \"cline\""));
    assert!(config.contains("--thinking") && config.contains("\"low\""));
    assert!(!config.contains("pre_setup_commands ="), "{config}");
}

/// The real e2e run: the daemon drives the real cline CLI through the three ordered tasks and
/// builds the `hello-e2e` hello world project in the temporary work folder.
///
/// Requires cline to be configured beforehand; run with `make e2e` (see README).
#[test]
#[ignore = "runs the real cline CLI, which must be configured beforehand (see README)"]
fn hello_world_project_is_built_by_the_agent() {
    let ws = Workspace::new();

    let out = Command::new(env!("CARGO_BIN_EXE_agent-driver"))
        .arg("--config")
        .arg(&ws.config)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "agent-driver failed: {:?}",
        String::from_utf8_lossy(&out.stderr)
    );

    // The input folder is drained: every task was processed.
    assert!(
        fs::read_dir(&ws.input).unwrap().next().is_none(),
        "the input folder is not empty after the run"
    );

    // The output folder holds the result of every prompt: the original tasks and their
    // prompted copies, archived by the folder output adapter.
    for name in TASKS {
        let prompted = format!("{}-prompted.md", name.trim_end_matches(".md"));
        for archived in [name, &prompted] {
            assert!(
                ws.output.join(archived).is_file(),
                "missing archived prompt result {archived}"
            );
        }
    }

    // The hello-e2e project exists with its key files. The code itself is not tested: each
    // model implements it differently, only the key artifacts are expected.
    let project = ws.work.join("hello-e2e");
    for name in PROJECT_FILES {
        assert!(project.join(name).is_file(), "missing hello-e2e/{name}");
    }

    // Key expectations on the produced code: the clap dependency and the hello greeting.
    let cargo_toml = fs::read_to_string(project.join("Cargo.toml")).unwrap();
    assert!(
        cargo_toml.contains("clap"),
        "hello-e2e does not use clap:\n{cargo_toml}"
    );
    let main = fs::read_to_string(project.join("src/main.rs")).unwrap();
    assert!(main.contains("Hello"), "hello-e2e does not greet:\n{main}");
}
