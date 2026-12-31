//! Task folder scanning: an ordered view of the `*.md` task files waiting to run.

mod order;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use order::compare_task_names;

/// Ordered view of the markdown task files found in the input folder.
///
/// The daemon calls [`refresh`](TaskQueue::refresh) periodically to pick up new files, then
/// takes the first task with [`next`](TaskQueue::next).
#[derive(Debug)]
pub struct TaskQueue {
    folder: PathBuf,
    tasks: Vec<PathBuf>,
}

// The daemon loop (core::runner) uses the rest of this API; the binary only scans for now.
#[allow(dead_code)]
impl TaskQueue {
    /// Scan `folder` and build the ordered task list.
    pub fn scan(folder: &Path) -> Result<Self, ScanError> {
        if !folder.is_dir() {
            return Err(ScanError::MissingFolder(folder.to_path_buf()));
        }
        let mut tasks: Vec<PathBuf> = fs::read_dir(folder)
            .map_err(ScanError::Io)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md"))
            .collect();
        tasks.sort_by(|a, b| {
            compare_task_names(&file_name(a), &file_name(b))
        });
        Ok(Self {
            folder: folder.to_path_buf(),
            tasks,
        })
    }

    /// Re-scan the folder, picking up files added or moved since the last scan.
    pub fn refresh(&mut self) -> Result<(), ScanError> {
        *self = Self::scan(&self.folder)?;
        Ok(())
    }

    /// The first pending task, if any.
    pub fn next(&self) -> Option<&Path> {
        self.tasks.first().map(PathBuf::as_path)
    }

    /// Take the first pending task out of the queue (once it is being processed).
    pub fn pop_next(&mut self) -> Option<PathBuf> {
        if self.tasks.is_empty() {
            None
        } else {
            Some(self.tasks.remove(0))
        }
    }

    /// Number of pending tasks.
    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    /// Whether no task is pending.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// The input folder this queue watches.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Errors that can happen while scanning the task folder.
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error("input folder '{0}' does not exist or is not a folder")]
    MissingFolder(PathBuf),

    #[error("cannot read task folder: {0}")]
    Io(#[source] io::Error),
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    fn touch(dir: &Path, name: &str) {
        fs::write(dir.join(name), format!("# task {name}\n")).unwrap();
    }

    #[test]
    fn tasks_are_returned_in_numeric_order() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "002-second.md");
        touch(dir.path(), "001-first.md");
        touch(dir.path(), "010-tenth.md");
        touch(dir.path(), "unnumbered.md");

        let queue = TaskQueue::scan(dir.path()).unwrap();
        let names: Vec<String> = queue
            .tasks
            .iter()
            .map(|p| file_name(p))
            .collect();
        assert_eq!(
            names,
            ["001-first.md", "002-second.md", "010-tenth.md", "unnumbered.md"]
        );
    }

    #[test]
    fn only_markdown_files_are_tasks() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");
        fs::write(dir.path().join("notes.txt"), "ignore me").unwrap();
        fs::create_dir(dir.path().join("002-nested.md")).unwrap();

        let queue = TaskQueue::scan(dir.path()).unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.next().unwrap(), dir.path().join("001-first.md"));
    }

    #[test]
    fn refresh_picks_up_new_files() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");
        let mut queue = TaskQueue::scan(dir.path()).unwrap();
        assert_eq!(queue.len(), 1);

        touch(dir.path(), "000-zeroth.md");
        queue.refresh().unwrap();
        assert_eq!(queue.len(), 2);
        assert_eq!(
            queue.next().unwrap(),
            &dir.path().join("000-zeroth.md")
        );
    }

    #[test]
    fn pop_next_removes_the_first_task() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "001-first.md");
        touch(dir.path(), "002-second.md");
        let mut queue = TaskQueue::scan(dir.path()).unwrap();

        assert_eq!(queue.pop_next(), Some(dir.path().join("001-first.md")));
        assert_eq!(queue.len(), 1);
        assert!(!queue.is_empty());

        fs::remove_file(dir.path().join("001-first.md")).unwrap();
        fs::remove_file(dir.path().join("002-second.md")).unwrap();
        queue.refresh().unwrap();
        assert!(queue.is_empty());
        assert_eq!(queue.pop_next(), None);
    }

    #[test]
    fn missing_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = TaskQueue::scan(&dir.path().join("nope")).unwrap_err();
        assert!(matches!(err, ScanError::MissingFolder(_)), "{err}");
    }
}