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

//! Per-task override header (ADR-010): a task markdown may start with a `---` delimited
//! frontmatter block declaring overrides such as which agent adapter should run it. The block
//! is consumed by the daemon and *dropped* from the prompt, so only the task prompt itself is
//! handed to the agent.

/// The frontmatter delimiter that opens and closes the override header.
const FENCE: &str = "---";

/// The `agent-driver.agent` key used to request a specific agent adapter by name.
pub const AGENT_KEY: &str = "agent-driver.agent";

/// A task with its optional override header split off: the requested agent name (if any) and
/// the remaining task content, with the header removed.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedTask {
    /// Name of the agent adapter requested for this task, when the header declares one.
    pub agent: Option<String>,

    /// The task content without the header block.
    pub content: String,
}

/// Split the override header off the front of a task's raw content.
///
/// A header is a `---` delimited block at the very top of the file; if there is none (or it is
/// not the first thing in the file) the content is returned unchanged with no agent requested.
/// The `agent-driver.agent` key selects the agent adapter to use for the task.
pub fn split_header(raw: &str) -> ParsedTask {
    let (header, rest) = match leading_block(raw) {
        Some(block) => block,
        None => {
            return ParsedTask {
                agent: None,
                content: raw.to_string(),
            };
        }
    };

    let mut agent = None;
    for line in header.lines() {
        if let Some((key, value)) = split_key_value(line)
            && key == AGENT_KEY
        {
            agent = Some(value);
        }
    }

    ParsedTask {
        agent,
        content: rest.to_string(),
    }
}

/// If `raw` starts with a `---` fenced block, return its inner lines and the remaining text
/// after the closing fence, otherwise `None`.
fn leading_block(raw: &str) -> Option<(String, &str)> {
    let mut lines = raw.lines();
    // The opening fence must be the very first line.
    let opening = lines.next()?;
    if opening.trim() != FENCE {
        return None;
    }
    // Byte offset just past the opening fence line (including its newline).
    let mut consumed = opening.len() + 1;

    let mut header = String::new();
    for line in lines {
        let next = consumed + line.len() + 1;
        if line.trim() == FENCE {
            // Everything after the closing fence is the task prompt.
            let rest = &raw[next.min(raw.len())..];
            return Some((header, rest));
        }
        header.push_str(line);
        header.push('\n');
        consumed = next;
    }
    // No closing fence: not a header block.
    None
}

/// Split a `key: value` line, trimming whitespace around both sides.
fn split_key_value(line: &str) -> Option<(String, String)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim().to_string();
    let value = value.trim().to_string();
    if key.is_empty() || value.is_empty() {
        return None;
    }
    Some((key, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_without_header_is_unchanged() {
        let parsed = split_header("# My task\n\nDo the thing.\n");
        assert_eq!(parsed.agent, None);
        assert_eq!(parsed.content, "# My task\n\nDo the thing.\n");
    }

    #[test]
    fn header_declaring_an_agent_is_extracted_and_dropped() {
        let raw = "---\nagent-driver.agent: fast\n---\n\n# My task\n\nDo the thing.\n";
        let parsed = split_header(raw);
        assert_eq!(parsed.agent.as_deref(), Some("fast"));
        assert_eq!(parsed.content, "\n# My task\n\nDo the thing.\n");
    }

    #[test]
    fn header_without_agent_key_leaves_no_request() {
        let raw = "---\nsome-other.key: value\n---\n\n# My task\n";
        let parsed = split_header(raw);
        assert_eq!(parsed.agent, None);
        assert!(parsed.content.contains("# My task"));
        assert!(!parsed.content.contains("some-other.key"));
    }

    #[test]
    fn agent_value_tolerates_surrounding_whitespace() {
        let raw = "---\nagent-driver.agent:   spaced  \n---\ntask\n";
        assert_eq!(split_header(raw).agent.as_deref(), Some("spaced"));
    }

    #[test]
    fn opening_fence_must_be_the_first_line() {
        let raw = "# Title\n\n---\nagent-driver.agent: x\n---\n";
        let parsed = split_header(raw);
        assert_eq!(parsed.agent, None);
        assert_eq!(parsed.content, raw);
    }

    #[test]
    fn missing_closing_fence_is_not_a_header() {
        let raw = "---\nagent-driver.agent: x\ntask\n";
        let parsed = split_header(raw);
        assert_eq!(parsed.agent, None);
        assert_eq!(parsed.content, raw);
    }

    #[test]
    fn key_value_split_handles_malformed_lines() {
        assert_eq!(split_key_value("a: b"), Some(("a".into(), "b".into())));
        assert_eq!(split_key_value("no-colon"), None);
        assert_eq!(split_key_value(": value"), None);
        assert_eq!(split_key_value("key:"), None);
    }
}
