//! Ordering of task file names: files are expected to carry a numeric prefix
//! (`001-action1.md`, `002-action2.md`, ...); unnumbered files run last, by name.

use std::cmp::Ordering;

/// Return the leading number of a file name, if it starts with digits.
fn leading_number(file_name: &str) -> Option<u64> {
    let digits: String = file_name
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Compare two task file names in execution order.
pub fn compare_task_names(a: &str, b: &str) -> Ordering {
    match (leading_number(a), leading_number(b)) {
        (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.cmp(b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
