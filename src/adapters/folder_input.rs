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

//! The `folder` input adapter: scans a folder of `*.md` task files and provides them one by
//! one, in numeric-prefix order (`001-first.md` before `002-second.md`; unnumbered files
//! run last, by name).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::contracts::input::{Input, InputError, Task};

/// Specialized configuration of the `folder` input adapter, mapped from the opaque
/// `[input.config]` section of the main config at startup.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderInputConfig {
    /// Folder scanned for `*.md` task files, executed in numeric order.
    pub folder: String,
}

/// Input adapter reading tasks from a folder of markdown files.
#[derive(Debug)]
pub struct FolderInput {
    config: FolderInputConfig,

    /// Ids of tasks already dispatched and not finalized yet: their file is still in the
    /// folder, but they must not be provided again.
    dispatched: HashSet<String>,
}

impl FolderInput {
    /// Build the folder input, failing early when the folder is not available.
    pub fn new(config: FolderInputConfig) -> Result<Self, InputError> {
        if !Path::new(&config.folder).is_dir() {
            return Err(missing_folder(&config.folder));
        }
        Ok(Self {
            config,
            dispatched: HashSet::new(),
        })
    }
}

impl Input for FolderInput {
    fn poll(&mut self) -> Result<Option<Task>, InputError> {
        let folder = Path::new(&self.config.folder);
        if !folder.is_dir() {
            return Err(missing_folder(&self.config.folder));
        }

        // Dispatched tasks whose file is gone were finalized (moved away) by the output.
        self.dispatched.retain(|id| folder.join(id).is_file());

        let mut tasks: Vec<PathBuf> = fs::read_dir(folder)
            .map_err(InputError::Io)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md"))
            .collect();
        tasks.sort_by(|a, b| compare_task_names(&file_name(a), &file_name(b)));

        match tasks
            .into_iter()
            .find(|path| !self.dispatched.contains(&file_name(path)))
        {
            Some(path) => {
                self.dispatched.insert(file_name(&path));
                let content = fs::read_to_string(&path).map_err(InputError::Io)?;
                Ok(Some(Task {
                    id: file_name(&path),
                    content,
                }))
            }
            None => Ok(None),
        }
    }
}

fn missing_folder(folder: &str) -> InputError {
    InputError::Unavailable(format!(
        "input folder '{folder}' does not exist or is not a folder"
    ))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Return the leading number of a file name, if it starts with digits.
fn leading_number(file_name: &str) -> Option<u64> {
    let digits: String = file_name
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Compare two task file names in execution order.
fn compare_task_names(a: &str, b: &str) -> Ordering {
    match (leading_number(a), leading_number(b)) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.cmp(b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn touch(dir: &Path, name: &str) {
        fs::write(dir.join(name), format!("# task {name}\n")).unwrap();
    }

    fn input_in(dir: &Path) -> FolderInput {
        FolderInput::new(FolderInputConfig {
            folder: dir.display().to_string(),
        })
        .unwrap()
    }

    #[test]
    fn tasks_are_provided_in_numeric_order() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "002-second.md");
        touch(dir.path(), "001-first.md");
        touch(dir.path(), "010-tenth.md");
        touch(dir.path(), "unnumbered.md");

        let mut input = input_in(dir.path());
        let ids: Vec<String> = std::iter::from_fn(|| input.poll().ok().flatten())
            .map(|task| task.id)
            .collect();
        assert_eq!(
            ids,
            [
                "001-first.md",
                "002-second.md",
                "010-tenth.md",
                "unnumbered.md"
            ]
        );
    }

    #[test]
    fn poll_provides_the_task_content() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");

        let task = input_in(dir.path()).poll().unwrap().unwrap();
        assert_eq!(task.id, "001-first.md");
        assert_eq!(task.content, "# task 001-first.md\n");
    }

    #[test]
    fn only_markdown_files_are_tasks() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");
        fs::write(dir.path().join("notes.txt"), "ignore me").unwrap();
        fs::create_dir(dir.path().join("002-nested.md")).unwrap();

        let mut input = input_in(dir.path());
        assert_eq!(input.poll().unwrap().unwrap().id, "001-first.md");
        assert!(input.poll().unwrap().is_none());
    }

    #[test]
    fn poll_picks_up_files_added_later() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");
        let mut input = input_in(dir.path());
        assert!(input.poll().unwrap().is_some());

        touch(dir.path(), "000-zeroth.md");
        // The first task is still pending (not finalized yet), so it stays first.
        fs::remove_file(dir.path().join("001-first.md")).unwrap();
        assert_eq!(input.poll().unwrap().unwrap().id, "000-zeroth.md");
    }

    #[test]
    fn missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let config = FolderInputConfig {
            folder: dir.path().join("nope").display().to_string(),
        };
        let err = FolderInput::new(config).unwrap_err();
        assert!(matches!(err, InputError::Unavailable(_)), "{err}");
    }

    #[test]
    fn folder_disappearing_at_poll_time_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut input = input_in(dir.path());
        fs::remove_dir(dir.path()).unwrap();
        let err = input.poll().unwrap_err();
        assert!(matches!(err, InputError::Unavailable(_)), "{err}");
    }

    #[test]
    fn numeric_prefixes_order_by_number_not_lexicographically() {
        assert!(compare_task_names("002-b.md", "010-j.md") == Ordering::Less);
        assert!(compare_task_names("9-a.md", "10-b.md") == Ordering::Less);
    }

    #[test]
    fn same_number_falls_back_to_name() {
        assert!(compare_task_names("001-a.md", "001-b.md") == Ordering::Less);
        assert!(compare_task_names("001-b.md", "001-a.md") == Ordering::Greater);
    }

    #[test]
    fn unnumbered_files_run_last_by_name() {
        assert!(compare_task_names("001-a.md", "zzz.md") == Ordering::Less);
        assert!(compare_task_names("aaa.md", "bbb.md") == Ordering::Less);
    }

    #[test]
    fn leading_number_extracts_digits_only() {
        assert_eq!(leading_number("042-task.md"), Some(42));
        assert_eq!(leading_number("task.md"), None);
    }
}
