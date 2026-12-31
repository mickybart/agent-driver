//! Prompted task file creation (ADR-004): copy the task, extend it with ending instructions,
//! and hand it to the agent through a temporary file referenced with `@<path>`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::config::AgentConfig;

/// Ending instructions appended to each task copy, depending on the config flags.
pub fn ending_steps(agent: &AgentConfig) -> String {
    let mut steps = String::new();
    if agent.include_verify || agent.include_commit {
        steps.push_str("\n# Ending steps\n");
    }
    if agent.include_verify {
        steps.push_str(
            "\n## Verify\n\nAlways verify at least one time at the end that everything is \
             working (compilation, tests, ...) before considering the work is done.\n",
        );
    }
    if agent.include_commit {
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

/// Instruction sent to the agent to make it read the prompted task file.
pub fn instruction_for(task_file: &Path) -> String {
    format!("read instruction in @{}", task_file.display())
}

/// Write the prompted copy of `task` (original content + ending steps) to a new temp file
/// named after the task (e.g. `001-task-XXXX.md`) so the instruction stays readable.
pub fn write_prompted_copy(task: &Path, ending_steps: &str) -> Result<NamedTempFile, PromptError> {
    let content = fs::read_to_string(task).map_err(|source| PromptError::Read {
        path: task.to_path_buf(),
        source,
    })?;
    let full = if ending_steps.trim().is_empty() {
        content
    } else {
        format!("{}\n{}", content.trim_end(), ending_steps)
    };
    let stem = task.file_stem().unwrap_or_default().to_string_lossy();
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{stem}-"))
        .suffix(".md")
        .tempfile_in(std::env::temp_dir())
        .map_err(PromptError::Temp)?;
    file.write_all(full.as_bytes())
        .map_err(PromptError::Write)?;
    Ok(file)
}

/// Errors that can happen while creating the prompted task file.
#[derive(Debug, thiserror::Error)]
pub enum PromptError {
    #[error("cannot read task file '{}': {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cannot create prompted task file: {0}")]
    Temp(#[source] std::io::Error),

    #[error("cannot write prompted task file: {0}")]
    Write(#[source] std::io::Error),
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn agent_config(verify: bool, commit: bool) -> AgentConfig {
        AgentConfig {
            include_verify: verify,
            include_commit: commit,
            ..AgentConfig::default()
        }
    }

    #[test]
    fn ending_steps_include_both_sections_by_default() {
        let steps = ending_steps(&agent_config(true, true));
        assert!(steps.starts_with("\n# Ending steps\n"));
        assert!(steps.contains("## Verify"));
        assert!(steps.contains("## Commit changes"));
    }

    #[test]
    fn ending_steps_follow_the_flags() {
        assert!(!ending_steps(&agent_config(true, false)).contains("## Commit changes"));
        assert!(ending_steps(&agent_config(true, false)).contains("## Verify"));
        assert!(!ending_steps(&agent_config(false, true)).contains("## Verify"));
        assert!(ending_steps(&agent_config(false, false)).is_empty());
    }

    #[test]
    fn instruction_points_to_the_task_file() {
        let instruction = instruction_for(Path::new("/tmp/x.md"));
        assert_eq!(instruction, "read instruction in @/tmp/x.md");
    }

    #[test]
    fn prompted_copy_appends_ending_steps() {
        let dir = tempfile::tempdir().unwrap();
        let task = dir.path().join("001-task.md");
        fs::write(&task, "# My task\n\nDo the thing.\n").unwrap();

        let file = write_prompted_copy(&task, "\n# Ending steps\n").unwrap();
        let content = fs::read_to_string(file.path()).unwrap();
        assert_eq!(content, "# My task\n\nDo the thing.\n\n# Ending steps\n");
        assert!(
            file.path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("001-task-")
        );
    }

    #[test]
    fn prompted_copy_without_ending_steps_is_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let task = dir.path().join("001-task.md");
        fs::write(&task, "# My task\n").unwrap();

        let file = write_prompted_copy(&task, "").unwrap();
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "# My task\n");
    }

    #[test]
    fn missing_task_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = write_prompted_copy(&dir.path().join("nope.md"), "").unwrap_err();
        assert!(matches!(err, PromptError::Read { .. }), "{err}");
    }
}
