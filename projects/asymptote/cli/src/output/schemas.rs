//! The shape of the data this output does not control: the one row every command prints a violation or a record as,
//! `check`'s findings, `up`'s records and what it leaves, and `down`'s records drained and recorded. Each command's
//! schemas fill it, and add beside it (flattened) only what that command alone says. At a workspace root, `check`,
//! `up` and `down` print each product's answer the one way: in a `members` list, each line prefixed with its path.

use asymptote_values::domain::operations::types::Record;
use asymptote_values::domain::violations::types::{Fingerprinted, Level, Place, Violation};

/// One violation, or one record of the lock, as every command prints it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub(crate) struct ViolationSchema {
    /// The file, relative to the product's root.
    pub path: String,
    /// Its line, when it has one.
    pub line: Option<u32>,
    /// Its column, when it has one.
    pub column: Option<u32>,
    /// The tool.
    pub tool: String,
    /// The rule.
    pub rule: String,
    /// What the tool said.
    pub message: String,
    /// `new`, `resolved` or `accepted`.
    pub status: String,
    /// `note`, `warning` or `error`.
    pub level: String,
    /// What identifies it within its file, in hexadecimal; absent when its line could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// For a record: how many violations it accepts; for a resolved one, how many of them no longer occur.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// For a resolved record: how many still do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining: Option<u32>,
}

/// The word a level is printed as.
pub(crate) fn level(level: Level) -> String {
    asymptote_values::domain::violations::service::word(level)
        .0
        .to_owned()
}

/// A fingerprint as it is printed: sixteen hexadecimal digits.
pub(crate) fn fingerprint(
    print: asymptote_values::domain::violations::types::Fingerprint,
) -> String {
    format!("{:016x}", print.0)
}

/// One violation of a run, with its `status`.
pub(crate) fn violation(violation: &Violation, status: &str) -> ViolationSchema {
    let (line, column) = match violation.place {
        Place::File => (None, None),
        Place::Line(line) => (Some(line.0), None),
        Place::At(line, column) => (Some(line.0), Some(column.0)),
    };
    ViolationSchema {
        path: violation.path.0.to_string(),
        line,
        column,
        tool: violation.tool.0.to_string(),
        rule: violation.rule.0.to_string(),
        message: violation.message.0.to_string(),
        status: status.to_owned(),
        level: level(violation.level),
        fingerprint: match violation.fingerprint {
            Fingerprinted::Known(print) => Some(fingerprint(print)),
            Fingerprinted::Unknown => None,
        },
        count: None,
        remaining: None,
    }
}

/// One record of the lock, with its `status` and the violations it accepts: a record has a file and no place in it.
pub(crate) fn record(record: &Record, status: &str) -> ViolationSchema {
    let key = &record.key;
    ViolationSchema {
        path: key.path.0.to_string(),
        line: None,
        column: None,
        tool: key.tool.0.to_string(),
        rule: key.rule.0.to_string(),
        message: record.message.0.to_string(),
        status: status.to_owned(),
        level: level(key.level),
        fingerprint: Some(fingerprint(key.fingerprint)),
        count: Some(record.count.0),
        remaining: None,
    }
}

/// Where a row is: `path:line:column`, `path:line` or the path, as a compiler prints it.
pub(crate) fn place(row: &ViolationSchema) -> String {
    match (row.line, row.column) {
        (Some(line), Some(column)) => format!("{}:{line}:{column}", row.path),
        (Some(line), None) => format!("{}:{line}", row.path),
        (None, _) => row.path.clone(),
    }
}

/// A line of one product's answer at a workspace root, prefixed with the product's path.
pub(crate) fn prefixed(path: &str, line: &str) -> String {
    format!("{path}: {line}")
}

/// Formats a path for shell copy-paste: unquoted when every character is shell-safe, single-quoted otherwise.
fn shell_quote(value: &str) -> String {
    let safe = !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '.' | '/' | '_' | '-' | '+' | '@' | ':')
        });
    if safe {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// The `--root <path>` suffix for copy-pasteable hints when the command targeted a non-default root, or empty when
/// running at the default root (current directory).
pub(crate) fn root_flag(edge: &crate::edge::Edge) -> String {
    if edge.start == edge.here {
        return String::new();
    }
    let start = std::path::Path::new(edge.start.0.as_ref());
    let here = std::path::Path::new(edge.here.0.as_ref());
    let display = if let Ok(relative) = start.strip_prefix(here) {
        let raw = relative
            .components()
            .skip_while(|part| matches!(part, std::path::Component::CurDir))
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if raw.is_empty() {
            return String::new();
        }
        if raw.starts_with('-') {
            format!("./{raw}")
        } else {
            raw
        }
    } else {
        let raw = edge.start.0.as_ref();
        let trimmed = raw.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            raw.to_owned()
        } else {
            trimmed.to_owned()
        }
    };
    format!(" --root {}", shell_quote(&display))
}

/// Appends `root_flag` right after the subcommand of an `asymptote <verb>...` invocation.
pub(crate) fn rooted_command(command: &str, root_flag: &str) -> String {
    if root_flag.is_empty() || command.contains(" --root ") {
        return command.to_owned();
    }
    let Some(rest) = command.strip_prefix("asymptote ") else {
        return command.to_owned();
    };
    if let Some((verb, tail)) = rest.split_once(' ') {
        format!("asymptote {verb}{root_flag} {tail}")
    } else {
        format!("asymptote {rest}{root_flag}")
    }
}

/// Rewrites every backticked `asymptote <verb>...` command in `text` to include `root_flag`, unless `root_flag` is
/// empty.
pub(crate) fn rooted_backticks(text: &str, root_flag: &str) -> String {
    if root_flag.is_empty() || !text.contains("`asymptote ") {
        return text.to_owned();
    }
    let mut output = String::with_capacity(text.len() + root_flag.len());
    let mut remaining = text;
    while let Some(open) = remaining.find('`') {
        let Some((before, after_open)) = remaining.split_at_checked(open + 1) else {
            break;
        };
        output.push_str(before);
        let Some(close) = after_open.find('`') else {
            output.push_str(after_open);
            return output;
        };
        let Some((snippet, after_close)) = after_open.split_at_checked(close) else {
            output.push_str(after_open);
            return output;
        };
        output.push_str(&rooted_command(snippet, root_flag));
        let Some(rest) = after_close.strip_prefix('`') else {
            output.push_str(after_close);
            return output;
        };
        output.push('`');
        remaining = rest;
    }
    output.push_str(remaining);
    output
}

/// Wraps an error so any `asymptote ...` remediation command carries the caller's non-default `--root`.
#[derive(Debug, thiserror::Error)]
enum RootedSchemaError {
    /// A pre-rendered error chain paired with its rewritten remedy.
    #[error("{message}")]
    Rooted {
        /// The full error chain, formatted identically to `crate::output::fail`.
        message: String,
        /// The remedy with `--root` inserted into suggested `asymptote` commands.
        next: crate::outcome::remedy::Next,
    },
}

impl crate::outcome::remedy::Remedy for RootedSchemaError {
    fn next(&self) -> crate::outcome::remedy::Next {
        match self {
            Self::Rooted { next, .. } => next.clone(),
        }
    }
}

/// Prints `error` and its remedy on stderr, adding `root_flag` to any suggested `asymptote` command.
pub(crate) fn fail_at(
    error: &(impl std::error::Error + crate::outcome::remedy::Remedy),
    root_flag: &str,
    outcome: crate::outcome::Outcome,
) -> crate::outcome::Outcome {
    if root_flag.is_empty() {
        return crate::output::fail(error, outcome);
    }
    let mut message = error.to_string();
    let mut cause = error.source();
    while let Some(source) = cause {
        message.push_str(": ");
        message.push_str(&source.to_string());
        cause = source.source();
    }
    let next = match error.next() {
        crate::outcome::remedy::Next::Run(command) => {
            crate::outcome::remedy::Next::Run(rooted_command(&command, root_flag))
        }
        crate::outcome::remedy::Next::Fix(text) => {
            crate::outcome::remedy::Next::Fix(rooted_backticks(&text, root_flag))
        }
        crate::outcome::remedy::Next::Report => crate::outcome::remedy::Next::Report,
    };
    crate::output::fail(&RootedSchemaError::Rooted { message, next }, outcome)
}

/// One product's answer at a workspace root: its path, and beside it (flattened) what the command printed of it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(crate) struct MemberSchema<R> {
    /// The product's path from the workspace root: `.` for the root itself.
    pub path: String,
    /// What the command printed of it.
    #[serde(flatten)]
    pub report: R,
}

/// What a command prints at a workspace root: each product's answer, in the order they ran.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(crate) struct WorkspaceSchema<R> {
    /// Each product's answer.
    pub members: Vec<MemberSchema<R>>,
}

impl<R: std::fmt::Display> std::fmt::Display for WorkspaceSchema<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for member in &self.members {
            for line in member.report.to_string().lines() {
                writeln!(f, "{}", prefixed(&member.path, line))?;
            }
        }
        Ok(())
    }
}

/// What a ratchet command prints: one product's answer as it always was, or a workspace's.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum AnswerSchema<R> {
    /// One product.
    Product(Box<R>),
    /// A workspace.
    Workspace(WorkspaceSchema<R>),
}

impl<R: std::fmt::Display> std::fmt::Display for AnswerSchema<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Product(report) => report.fmt(f),
            Self::Workspace(workspace) => workspace.fmt(f),
        }
    }
}

impl<R: std::fmt::Display + serde::Serialize> crate::output::Encoded for AnswerSchema<R> {
    fn json(
        &self,
        to: &mut dyn std::io::Write,
        spacing: crate::output::Spacing,
    ) -> std::io::Result<()> {
        match spacing {
            crate::output::Spacing::Compact => serde_json::to_writer(to, self),
            crate::output::Spacing::Indented => serde_json::to_writer_pretty(to, self),
        }
        .map_err(std::io::Error::from)
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
