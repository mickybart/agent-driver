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

//! End-to-end tests: the real binary runs against a mock agent script (never the real cline),
//! checking the whole daemon behavior: ordered processing, archiving, quit/sleep and failure.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// Mock agent that records its calls in $MOCK_LOG and prints output, then succeeds.
const MOCK_AGENT: &str = r#"#!/bin/sh
echo "call: $*" >> "$MOCK_LOG"
echo "agent output line"
exit 0
"#;

/// Mock agent that always fails, like a broken cline run.
const FAILING_AGENT: &str = "#!/bin/sh\nexit 3\n";

struct Harness {
    dir: tempfile::TempDir,
    mock_log: PathBuf,
    config: PathBuf,
}

impl Harness {
    /// Build a workspace: config file, task folder, mock agent and its call log.
    fn new(agent_script: &str, quit: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tasks")).unwrap();

        let mock = dir.path().join("mock-cline.sh");
        fs::write(&mock, agent_script).unwrap();
        fs::set_permissions(&mock, fs::Permissions::from_mode(0o755)).unwrap();

        let mock_log = dir.path().join("mock.log");
        let config = dir.path().join("config.toml");
        fs::write(
            &config,
            format!(
                "quit = {quit}\n\
                 \n\
                 [input]\n\
                 kind = \"folder\"\n\
                 [input.config]\n\
                 folder = \"{tasks}\"\n\
                 \n\
                 [output]\n\
                 kind = \"folder\"\n\
                 [output.config]\n\
                 tasks = \"{tasks}\"\n\
                 completed = \"{completed}\"\n\
                 \n\
                 [agent]\n\
                 kind = \"cline\"\n\
                 [agent.config]\n\
                 command = \"{mock}\"\n\
                 args = [\"--thinking\", \"high\", \"{{prompt}}\"]\n\
                 pre_setup_commands = [{{ command = \"sh\", args = [\"-c\", \"echo pre-setup >> {log}\"] }}]\n",
                tasks = dir.path().join("tasks").display(),
                completed = dir.path().join("completed").display(),
                mock = mock.display(),
                log = mock_log.display(),
            ),
        )
        .unwrap();

        Self {
            dir,
            mock_log,
            config,
        }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn write_task(&self, name: &str, content: &str) {
        fs::write(self.path(&format!("tasks/{name}")), content).unwrap();
    }

    fn run(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_agent-driver"))
            .arg("--config")
            .arg(&self.config)
            .env("MOCK_LOG", &self.mock_log)
            .stderr(Stdio::piped())
            .output()
            .unwrap()
    }

    fn agent_calls(&self) -> String {
        fs::read_to_string(&self.mock_log).unwrap_or_default()
    }
}

#[test]
fn tasks_are_processed_in_order_and_archived() {
    let h = Harness::new(MOCK_AGENT, true);
    h.write_task("002-second.md", "# second task\n");
    h.write_task("001-first.md", "# first task\n");

    let out = h.run();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Pre-setup ran once, then both tasks in numeric order.
    let calls = h.agent_calls();
    assert!(
        calls.contains("pre-setup"),
        "pre-setup did not run: {calls}"
    );
    let first = calls.find("001-first").expect("first task call missing");
    let second = calls.find("002-second").expect("second task call missing");
    assert!(first < second, "tasks ran out of order: {calls}");
    assert!(calls.contains("read instruction in @"));

    // Both the original and the prompted copies are archived.
    for name in [
        "completed/001-first.md",
        "completed/001-first-prompted.md",
        "completed/002-second.md",
        "completed/002-second-prompted.md",
    ] {
        assert!(h.path(name).is_file(), "missing {name}");
    }

    // The prompted copy extends the task with the ending steps.
    let prompted = fs::read_to_string(h.path("completed/001-first-prompted.md")).unwrap();
    assert!(prompted.starts_with("# first task\n"));
    assert!(prompted.contains("## Verify"));
    assert!(prompted.contains("## Commit changes"));

    // The input folder is empty now.
    assert!(fs::read_dir(h.path("tasks")).unwrap().next().is_none());
}

#[test]
fn quits_when_folder_is_empty_and_quit_is_true() {
    let h = Harness::new(MOCK_AGENT, true);
    let out = h.run();
    assert!(out.status.success());
    // Only the pre-setup ran; no task was submitted to the agent.
    assert!(!h.agent_calls().contains("call:"), "{}", h.agent_calls());
}

#[test]
fn agent_failure_stops_the_daemon_and_keeps_the_task() {
    let h = Harness::new(FAILING_AGENT, true);
    h.write_task("001-broken.md", "# broken\n");

    let out = h.run();
    assert!(!out.status.success());
    let logs = String::from_utf8_lossy(&out.stderr);
    assert!(logs.contains("task failed"), "{logs}");
    // The failed task stays in the input folder, nothing was archived.
    assert!(h.path("tasks/001-broken.md").is_file());
    assert!(!h.path("completed").exists());
}

#[test]
fn daemon_keeps_waiting_when_no_tasks_and_quit_is_false() {
    let h = Harness::new(MOCK_AGENT, false);

    let mut child = Command::new(env!("CARGO_BIN_EXE_agent-driver"))
        .arg("--config")
        .arg(&h.config)
        .env("MOCK_LOG", &h.mock_log)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    // The poll interval is 2s, so after a short delay the daemon must still be alive.
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        child.try_wait().unwrap().is_none(),
        "daemon quit unexpectedly"
    );
    child.kill().unwrap();
    child.wait().unwrap();
}

/// A task header can request a specific named agent; the daemon swaps to it (ADR-010).
#[test]
fn task_header_selects_a_named_agent() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("tasks")).unwrap();

    // Each agent is a distinct mock script tagging its own log, so we can tell which one ran.
    let write_mock = |name: &str, tag: &str| {
        let script = dir.path().join(format!("mock-{name}.sh"));
        fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"{tag}\" >> \"{}\"\nexit 0\n",
                dir.path().join("calls.log").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    };
    let default_mock = write_mock("default", "default-agent");
    let fast_mock = write_mock("fast", "fast-agent");

    let calls_log = dir.path().join("calls.log");
    let config = dir.path().join("config.toml");
    fs::write(
        &config,
        format!(
            "quit = true\n\
             \n\
             [input]\n\
             kind = \"folder\"\n\
             [input.config]\n\
             folder = \"{}\"\n\
             \n\
             [output]\n\
             kind = \"folder\"\n\
             [output.config]\n\
             tasks = \"{}\"\n\
             completed = \"{}\"\n\
             \n\
             [agent]\n\
             kind = \"cline\"\n\
             [agent.config]\n\
             command = \"{}\"\n\
             \n\
             [agents.fast]\n\
             kind = \"cline\"\n\
             [agents.fast.config]\n\
             command = \"{}\"\n",
            dir.path().join("tasks").display(),
            dir.path().join("tasks").display(),
            dir.path().join("completed").display(),
            default_mock.display(),
            fast_mock.display(),
        ),
    )
    .unwrap();

    // The first task requests the "fast" agent via its header; the second uses the default.
    fs::write(
        dir.path().join("tasks/001-special.md"),
        "---\nagent-driver.agent: fast\n---\n\n# special task\n",
    )
    .unwrap();
    fs::write(dir.path().join("tasks/002-plain.md"), "# plain task\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_agent-driver"))
        .arg("--config")
        .arg(&config)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Both agents ran: the fast one for the special task, the default for the plain one.
    let calls = fs::read_to_string(&calls_log).unwrap();
    assert!(
        calls.contains("fast-agent"),
        "fast agent did not run: {calls}"
    );
    assert!(
        calls.contains("default-agent"),
        "default agent did not run: {calls}"
    );

    // The requested agent header was dropped from the prompted copy handed to the agent.
    let prompted =
        fs::read_to_string(dir.path().join("completed/001-special-prompted.md")).unwrap();
    assert!(!prompted.contains("agent-driver.agent"), "{prompted}");
    assert!(prompted.contains("# special task"), "{prompted}");
}
