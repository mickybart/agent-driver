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

//! Prompted task file creation (ADR-004): extend the task content with ending instructions
//! and hand it to the agent through a temporary file referenced with `@<path>`.

use std::io::Write;
use std::path::Path;

use tempfile::NamedTempFile;

/// Ending instructions appended to each task copy, depending on the prompt config flags.
pub fn ending_steps(include_verify: bool, include_commit: bool) -> String {
    let mut steps = String::new();
    if include_verify || include_commit {
        steps.push_str("\n# Ending steps\n");
    }
    if include_verify {
        steps.push_str(
            "\n## Verify\n\nAlways verify at least one time at the end that everything is \
             working (compilation, tests, ...) before considering the work is done.\n",
        );
    }
    if include_commit {
        steps.push_str(
            "\n## Commit changes\n\nCommit locally the changes at the end (except if there is \
             some other instructions about that before) with git with a summary about the \
             initial request and what has been done (summary of a plan/sum-up for git so not \
             something too short or too long. Of course include a short one liner title too. So \
             just quick explaination about request, decisions and implementation. do not include \
             Verified section like tests, clippy, etc...)\n",
        );
    }
    steps
}

/// Full prompt content: the original task content plus the ending steps (if any).
pub fn prompted_content(content: &str, ending_steps: &str) -> String {
    if ending_steps.trim().is_empty() {
        content.to_string()
    } else {
        format!("{}\n{}", content.trim_end(), ending_steps)
    }
}

/// Instruction sent to the agent to make it read the prompted task file.
pub fn instruction_for(task_file: &Path) -> String {
    format!("read instruction in @{}", task_file.display())
}

/// Write the prompted copy of a task to a new temp file named after the task id
/// (e.g. `001-task-XXXX.md`) so the instruction stays readable.
pub fn write_prompted_file(task_id: &str, content: &str) -> Result<NamedTempFile, PromptError> {
    let stem = Path::new(task_id)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{stem}-"))
        .suffix(".md")
        .tempfile_in(std::env::temp_dir())
        .map_err(PromptError::Temp)?;
    file.write_all(content.as_bytes())
        .map_err(PromptError::Write)?;
    Ok(file)
}

/// Errors that can happen while creating the prompted task file.
#[derive(Debug, thiserror::Error)]
pub enum PromptError {
    #[error("cannot create prompted task file: {0}")]
    Temp(#[source] std::io::Error),

    #[error("cannot write prompted task file: {0}")]
    Write(#[source] std::io::Error),
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn ending_steps_include_both_sections_by_default() {
        let steps = ending_steps(true, true);
        assert!(steps.starts_with("\n# Ending steps\n"));
        assert!(steps.contains("## Verify"));
        assert!(steps.contains("## Commit changes"));
    }

    #[test]
    fn ending_steps_follow_the_flags() {
        assert!(!ending_steps(true, false).contains("## Commit changes"));
        assert!(ending_steps(true, false).contains("## Verify"));
        assert!(!ending_steps(false, true).contains("## Verify"));
        assert!(ending_steps(false, false).is_empty());
    }

    #[test]
    fn instruction_points_to_the_task_file() {
        let instruction = instruction_for(Path::new("/tmp/x.md"));
        assert_eq!(instruction, "read instruction in @/tmp/x.md");
    }

    #[test]
    fn prompted_content_appends_ending_steps() {
        let content = prompted_content("# My task\n\nDo the thing.\n", "\n# Ending steps\n");
        assert_eq!(content, "# My task\n\nDo the thing.\n\n# Ending steps\n");
    }

    #[test]
    fn prompted_content_without_ending_steps_is_the_original() {
        assert_eq!(prompted_content("# My task\n", ""), "# My task\n");
    }

    #[test]
    fn prompted_file_is_named_after_the_task_id() {
        let file = write_prompted_file("001-task.md", "# My task\n").unwrap();
        let name = file
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("001-task-"), "{name}");
        assert!(name.ends_with(".md"), "{name}");
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "# My task\n");
    }
}
