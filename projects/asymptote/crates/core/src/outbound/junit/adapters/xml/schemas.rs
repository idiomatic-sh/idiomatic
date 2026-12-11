//! The shape of a `JUnit` XML report and its streaming state machine: every wire shape is a `<Name>Schema`, converted
//! into the core's [`TestFailures`] via `impl From<ReportSchema> for TestFailures`.

use super::constants::{
    ATTR_CLASSNAME, ATTR_ERRORS, ATTR_FAILURES, ATTR_FILE, ATTR_LINE, ATTR_MESSAGE, ATTR_NAME,
    ATTR_TYPE, ERR_DEPTH, ERR_MALFORMED_ATTR, ERR_MISMATCHED_TAG, ERR_NO_ROOT, ERR_TRAILING,
    ERR_UNCLOSED_TAG, ERR_WRONG_ROOT, MAX_BODY_CAPTURE, MAX_DEPTH, TAG_ERROR, TAG_FAILURE,
    TAG_TESTCASE, TAG_TESTSUITE, TAG_TESTSUITES,
};
use super::scanner::schemas::{CursorSchema, EventSchema, unescape};
use crate::outbound::junit::types::TestFailures;
use asymptote_values::domain::judgement::service::test_detail;
use asymptote_values::domain::judgement::types::{
    Tail, TestClass, TestFailure, TestLocation, TestName, TestOutcome,
};
use asymptote_values::domain::violations::types::{LineNumber, MessageText, RepoPath};

/// Active `<testsuite>` or `<testsuites>` frame on the element stack.
struct SuiteFrameSchema {
    /// Stack depth of this suite element.
    depth: usize,
    /// Suite name attribute, if given.
    name: String,
    /// Declared failure and error counts on the suite element.
    declared: (u64, u64),
    /// Whether any failure or error was recorded inside this suite.
    observed: bool,
}

/// Active `<testcase>` metadata.
struct TestCaseSchema {
    /// Stack depth of this testcase element.
    depth: usize,
    /// `classname` and `name` attributes.
    id: (String, String),
    /// Optional `file` and positive one-based `line` attributes.
    place: (Option<String>, Option<u32>),
}

/// One failure or error entry extracted from the XML stream.
struct FailureEntrySchema {
    /// Classname and test case (or suite) name.
    id: (String, String),
    /// Optional source file and one-based line number.
    place: (Option<String>, Option<u32>),
    /// Whether this came from `<failure>` or `<error>`.
    outcome: TestOutcome,
    /// Summary message and rolling suffix of body text.
    text: (String, String),
}

/// The parsed `JUnit` report before conversion into the core's [`TestFailures`].
#[derive(Default)]
pub(super) struct ReportSchema {
    /// Failing and erroring test cases in report order.
    failures: Vec<FailureEntrySchema>,
}

impl From<ReportSchema> for TestFailures {
    fn from(report: ReportSchema) -> Self {
        Self(
            report
                .failures
                .into_iter()
                .map(|entry| {
                    let location = match entry.place {
                        (Some(file), Some(line)) => {
                            TestLocation::Line(RepoPath(file.into()), LineNumber(line))
                        }
                        (Some(file), None) => TestLocation::File(RepoPath(file.into())),
                        (None, _) => TestLocation::Unknown,
                    };
                    TestFailure {
                        classname: TestClass(entry.id.0.into()),
                        name: TestName(entry.id.1.into()),
                        location,
                        outcome: entry.outcome,
                        message: MessageText(entry.text.0.into()),
                        detail: test_detail(&Tail(entry.text.1.into())),
                    }
                })
                .collect(),
        )
    }
}

/// Parser state across the single-pass element stream.
#[derive(Default)]
struct StateSchema {
    /// Open element tag names.
    stack: Vec<String>,
    /// Enclosing `<testsuite>` / `<testsuites>` frames.
    suites: Vec<SuiteFrameSchema>,
    /// Enclosing `<testcase>`, if currently inside one.
    testcase: Option<TestCaseSchema>,
    /// Currently open `<failure>` or `<error>` element with its stack depth.
    active: Option<(usize, FailureEntrySchema)>,
    /// Collected failures.
    report: ReportSchema,
    /// `(root_opened, root_closed)` flags.
    root: (bool, bool),
}

/// Appends `chunk` to `buf` while keeping both length and heap capacity bounded to [`MAX_BODY_CAPTURE`] bytes.
fn append_bounded(buf: &mut String, chunk: &str) {
    if chunk.len() >= MAX_BODY_CAPTURE {
        let start = chunk.ceil_char_boundary(chunk.len().saturating_sub(MAX_BODY_CAPTURE));
        buf.clear();
        buf.push_str(chunk.get(start..).unwrap_or_default());
        return;
    }
    buf.push_str(chunk);
    if buf.len() > MAX_BODY_CAPTURE {
        let drop_to = buf.ceil_char_boundary(buf.len().saturating_sub(MAX_BODY_CAPTURE));
        drop(buf.drain(..drop_to));
    }
}

/// Finds the value of attribute `key` in `attrs`, if present.
fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, val)| val.as_str())
}

/// Parses a non-negative integer suite counter attribute; absent or empty is 0, non-numeric or overflowing fails closed.
fn parse_count(attrs: &[(String, String)], key: &str) -> Result<u64, String> {
    let Some(raw) = attr(attrs, key)
        .map(str::trim)
        .filter(|val| !val.is_empty())
    else {
        return Ok(0_u64);
    };
    match raw.parse::<u64>() {
        Ok(count) => Ok(count),
        Err(_) => Err(ERR_MALFORMED_ATTR.to_owned()),
    }
}

/// Parses a positive one-based line number attribute, returning `None` when absent, zero, or non-numeric.
fn parse_line(attrs: &[(String, String)]) -> Option<u32> {
    match attr(attrs, ATTR_LINE).map(|raw| raw.trim().parse::<u32>()) {
        Some(Ok(line)) if line > 0_u32 => Some(line),
        Some(Ok(_) | Err(_)) | None => None,
    }
}

impl StateSchema {
    /// Handles an opening element `<tag ...>` (or self-closing `<tag .../>`).
    fn on_open(
        &mut self,
        tag: &str,
        attrs: &[(String, String)],
        self_closing: bool,
    ) -> Result<(), String> {
        if self.root.1 {
            return Err(ERR_TRAILING.to_owned());
        }
        if !self.root.0 {
            if tag != TAG_TESTSUITE && tag != TAG_TESTSUITES {
                return Err(ERR_WRONG_ROOT.to_owned());
            }
            self.root.0 = true;
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err(ERR_DEPTH.to_owned());
        }
        let depth = self.stack.len() + 1_usize;
        self.enter_element(tag, attrs, depth)?;
        if self_closing {
            self.leave_element(tag, depth);
            self.root.1 |= self.stack.is_empty();
        } else {
            self.stack.push(tag.to_owned());
        }
        Ok(())
    }

    /// Records semantic state when entering `tag` at `depth`.
    fn enter_element(
        &mut self,
        tag: &str,
        attrs: &[(String, String)],
        depth: usize,
    ) -> Result<(), String> {
        if tag == TAG_TESTSUITE || tag == TAG_TESTSUITES {
            self.suites.push(SuiteFrameSchema {
                depth,
                name: attr(attrs, ATTR_NAME).unwrap_or_default().to_owned(),
                declared: (
                    parse_count(attrs, ATTR_FAILURES)?,
                    parse_count(attrs, ATTR_ERRORS)?,
                ),
                observed: false,
            });
        } else if tag == TAG_TESTCASE && self.testcase.is_none() {
            let file = attr(attrs, ATTR_FILE)
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(ToOwned::to_owned);
            self.testcase = Some(TestCaseSchema {
                depth,
                id: (
                    attr(attrs, ATTR_CLASSNAME).unwrap_or_default().to_owned(),
                    attr(attrs, ATTR_NAME).unwrap_or_default().to_owned(),
                ),
                place: (file, parse_line(attrs)),
            });
        } else if (tag == TAG_FAILURE || tag == TAG_ERROR) && self.active.is_none() {
            self.begin_failure(tag, attrs, depth);
        } else {
            // Non-failure elements (`skipped`, `properties`, `system-out`, `system-err`) are ignored.
        }
        Ok(())
    }

    /// Starts capturing a `<failure>` or `<error>` direct child of `<testcase>` or `<testsuite>`.
    fn begin_failure(&mut self, tag: &str, attrs: &[(String, String)], depth: usize) {
        let direct_case = self
            .testcase
            .as_ref()
            .is_some_and(|case| case.depth + 1_usize == depth);
        let direct_suite = self.testcase.is_none()
            && self
                .suites
                .last()
                .is_some_and(|suite| suite.depth + 1_usize == depth);
        if !direct_case && !direct_suite {
            return;
        }
        let outcome = if tag == TAG_ERROR {
            TestOutcome::Error
        } else {
            TestOutcome::Failure
        };
        let message = attr(attrs, ATTR_MESSAGE)
            .filter(|text| !text.trim().is_empty())
            .or_else(|| attr(attrs, ATTR_TYPE).filter(|text| !text.trim().is_empty()))
            .unwrap_or_default()
            .trim()
            .to_owned();
        let (id, place) = match &self.testcase {
            Some(case) => (case.id.clone(), case.place.clone()),
            None => (
                (
                    String::new(),
                    self.suites
                        .last()
                        .map(|suite| suite.name.clone())
                        .unwrap_or_default(),
                ),
                (None, None),
            ),
        };
        self.active = Some((
            depth,
            FailureEntrySchema {
                id,
                place,
                outcome,
                text: (message, String::new()),
            },
        ));
    }

    /// Handles a closing tag `</tag>`.
    fn on_close(&mut self, tag: &str) -> Result<(), String> {
        let depth = self.stack.len();
        if self.stack.pop().as_deref() != Some(tag) {
            return Err(ERR_MISMATCHED_TAG.to_owned());
        }
        self.leave_element(tag, depth);
        self.root.1 |= self.stack.is_empty();
        Ok(())
    }

    /// Finalizes semantic state when leaving `tag` at `depth`.
    fn leave_element(&mut self, tag: &str, depth: usize) {
        if let Some((active_depth, entry)) = self.active.take() {
            if active_depth == depth {
                self.report.failures.push(entry);
                for suite in &mut self.suites {
                    suite.observed = true;
                }
            } else {
                self.active = Some((active_depth, entry));
            }
        }
        if self
            .testcase
            .as_ref()
            .is_some_and(|case| case.depth == depth)
        {
            self.testcase = None;
        }
        if (tag == TAG_TESTSUITE || tag == TAG_TESTSUITES)
            && self.suites.last().is_some_and(|suite| suite.depth == depth)
            && let Some(suite) = self.suites.pop()
            && !suite.observed
            && (suite.declared.0 > 0_u64 || suite.declared.1 > 0_u64)
        {
            let outcome = if suite.declared.1 > 0_u64 && suite.declared.0 == 0_u64 {
                TestOutcome::Error
            } else {
                TestOutcome::Failure
            };
            self.report.failures.push(FailureEntrySchema {
                id: (String::new(), suite.name),
                place: (None, None),
                outcome,
                text: (
                    format!(
                        "suite reported {} failure(s) and {} error(s) without testcase details",
                        suite.declared.0, suite.declared.1
                    ),
                    String::new(),
                ),
            });
            for parent in &mut self.suites {
                parent.observed = true;
            }
        }
    }

    /// Appends text content when inside an active failure or validates whitespace outside the root.
    fn on_text(&mut self, raw: &str, verbatim: bool) -> Result<(), String> {
        if !self.root.0 || self.root.1 {
            if verbatim || !raw.trim().is_empty() {
                return Err(ERR_TRAILING.to_owned());
            }
            return Ok(());
        }
        if let Some((_, entry)) = &mut self.active {
            if verbatim {
                append_bounded(&mut entry.text.1, raw);
            } else {
                append_bounded(&mut entry.text.1, &unescape(raw)?);
            }
        }
        Ok(())
    }
}

/// Parses one `JUnit` XML report into [`TestFailures`].
///
/// # Errors
///
/// The reason, when `text` is malformed XML or has no `<testsuite>` or `<testsuites>` root element.
pub(super) fn read(text: &str) -> Result<TestFailures, String> {
    let mut cursor = CursorSchema::of(text);
    let mut state = StateSchema::default();
    while let Some(event) = cursor.next_event()? {
        match event {
            EventSchema::Open {
                name,
                attrs,
                self_closing,
            } => state.on_open(name, &attrs, self_closing)?,
            EventSchema::Close(name) => state.on_close(name)?,
            EventSchema::Text(chunk) => state.on_text(chunk, false)?,
            EventSchema::Cdata(body) => state.on_text(body, true)?,
            EventSchema::Doctype => {
                if state.root.0 {
                    return Err(ERR_TRAILING.to_owned());
                }
            }
        }
    }
    if !state.root.0 {
        return Err(ERR_NO_ROOT.to_owned());
    }
    if !state.stack.is_empty() {
        return Err(ERR_UNCLOSED_TAG.to_owned());
    }
    Ok(TestFailures::from(state.report))
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
