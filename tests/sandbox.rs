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

//! Sandbox tests: the real binary runs with the `docker` sandbox adapter enabled and a mock
//! agent command (never the real cline) executed **inside a running container**. The unsandbox
//! startup warning is covered without any daemon.
//!
//! The sandbox test is **ignored by default**: it needs a reachable docker compatible daemon
//! and an already running container (the sandbox never starts or stops it). To run it:
//!
//! ```sh
//! export AGENT_DRIVER_SANDBOX_CONTAINER=<id or name of a running container>
//! export AGENT_DRIVER_SANDBOX_SOCKET=unix:///run/user/1000/podman/podman.sock # optional
//! cargo test --test sandbox -- --ignored
//! ```

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Harness {
    dir: tempfile::TempDir,
    config: PathBuf,
}

impl Harness {
    /// Build a workspace: config file (with the given extra sections), task folder and one
    /// task to process.
    fn new(extra: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("tasks")).unwrap();
        fs::write(dir.path().join("tasks/001-first.md"), "# my task\n").unwrap();

        let config = dir.path().join("config.toml");
        fs::write(
            &config,
            format!(
                "quit = true\n\
                 \n\
                 {extra}\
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
                 command = \"/bin/sh\"\n\
                 args = [\"-c\", \"echo sandboxed mock agent\"]\n\
                 pre_setup_commands = [\n\
                 {{ command = \"/bin/sh\", args = [\"-c\", \"echo sandboxed pre-setup\"] }},\n\
                 ]\n",
                tasks = dir.path().join("tasks").display(),
                completed = dir.path().join("completed").display(),
            ),
        )
        .unwrap();

        Self { dir, config }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn run(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_agent-driver"))
            .arg("--config")
            .arg(&self.config)
            .stderr(Stdio::piped())
            .output()
            .unwrap()
    }
}

#[test]
fn the_unsandboxed_agent_warns_at_startup() {
    let h = Harness::new("");
    let out = h.run();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no sandbox configured"),
        "the startup warning is missing: {stderr}"
    );
}

#[test]
fn the_unsandboxed_warning_can_be_disabled() {
    let h = Harness::new("warn_unsandboxed = false\n");
    let out = h.run();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("no sandbox configured"),
        "the warning should be silenced: {stderr}"
    );
}

/// The task runs through the sandbox: the mocked agent command executes inside the container
/// (its output is logged under the "agent" target) and the task is archived as usual.
#[test]
#[ignore = "needs a reachable docker compatible daemon and a running container"]
fn tasks_run_inside_the_sandbox_container() {
    let container = std::env::var("AGENT_DRIVER_SANDBOX_CONTAINER")
        .expect("set AGENT_DRIVER_SANDBOX_CONTAINER to a running container id/name");
    let socket = std::env::var("AGENT_DRIVER_SANDBOX_SOCKET")
        .unwrap_or_else(|_| "unix:///var/run/docker.sock".to_string());
    let extra = format!(
        "[sandbox]\n\
         kind = \"docker\"\n\
         [sandbox.config]\n\
         container = \"{container}\"\n\
         socket = \"{socket}\"\n"
    );
    let h = Harness::new(&extra);

    let out = h.run();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("sandboxed pre-setup"),
        "the pre-setup command did not run in the container: {stderr}"
    );
    assert!(
        stderr.contains("sandboxed mock agent"),
        "the agent output was not captured from the container: {stderr}"
    );
    assert!(
        h.path("completed/001-first.md").is_file(),
        "task not archived"
    );
    assert!(
        h.path("completed/001-first-prompted.md").is_file(),
        "prompted copy not archived"
    );
}
