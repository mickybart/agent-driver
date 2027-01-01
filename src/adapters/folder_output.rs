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

//! The `folder` output adapter: on success it moves the task file from the input folder to
//! a *completed* folder (what the runner used to call `archive`, ADR-007), together with
//! any artifact produced while processing the task (e.g. the prompted copy).

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::contracts::input::Task;
use crate::contracts::output::{Artifact, Output, OutputError};

/// Specialized configuration of the `folder` output adapter, mapped from the opaque
/// `[output.config]` section of the main config at startup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderOutputConfig {
    /// Folder the task files come from (should match the input adapter's folder).
    pub tasks: String,

    /// Folder where completed tasks and their artifacts are moved.
    pub completed: String,
}

/// Output adapter archiving task files into a completed folder.
#[derive(Debug, Clone)]
pub struct FolderOutput {
    config: FolderOutputConfig,
}

impl FolderOutput {
    pub fn new(config: FolderOutputConfig) -> Self {
        Self { config }
    }
}

impl Output for FolderOutput {
    fn finalize(&mut self, task: &Task, artifacts: &[Artifact]) -> Result<(), OutputError> {
        let completed = Path::new(&self.config.completed);
        fs::create_dir_all(completed).map_err(OutputError::Io)?;

        for artifact in artifacts {
            fs::write(completed.join(&artifact.name), artifact.content.as_bytes())
                .map_err(OutputError::Io)?;
        }

        fs::rename(
            Path::new(&self.config.tasks).join(&task.id),
            completed.join(&task.id),
        )
        .map_err(OutputError::Io)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn output(dir: &std::path::Path) -> FolderOutput {
        FolderOutput::new(FolderOutputConfig {
            tasks: dir.join("tasks").display().to_string(),
            completed: dir.join("completed").display().to_string(),
        })
    }

    fn task(id: &str) -> Task {
        Task {
            id: id.to_string(),
            content: "# task\n".to_string(),
        }
    }

    #[test]
    fn finalize_moves_the_task_file_to_the_completed_folder() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("tasks")).unwrap();
        fs::write(dir.path().join("tasks/001-first.md"), "# first\n").unwrap();

        output(dir.path())
            .finalize(&task("001-first.md"), &[])
            .unwrap();

        assert!(dir.path().join("completed/001-first.md").is_file());
        assert!(!dir.path().join("tasks/001-first.md").exists());
    }

    #[test]
    fn finalize_stores_the_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("tasks")).unwrap();
        fs::write(dir.path().join("tasks/001-first.md"), "# first\n").unwrap();

        let artifacts = [Artifact {
            name: "001-first-prompted.md".to_string(),
            content: "# first\n\n# Ending steps\n".to_string(),
        }];
        output(dir.path())
            .finalize(&task("001-first.md"), &artifacts)
            .unwrap();

        assert_eq!(
            fs::read_to_string(dir.path().join("completed/001-first-prompted.md")).unwrap(),
            "# first\n\n# Ending steps\n"
        );
    }

    #[test]
    fn finalize_without_task_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("tasks")).unwrap();

        let err = output(dir.path())
            .finalize(&task("nope.md"), &[])
            .unwrap_err();
        assert!(matches!(err, OutputError::Io(_)), "{err}");
    }
}
