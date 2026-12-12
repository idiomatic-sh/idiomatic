//! The tag names, attributes, limits, and error reasons of the `JUnit` XML adapter.

/// Why empty output is not a `JUnit` report.
pub(super) const NOTHING: &str = asymptote_values::domain::judgement::constants::NOTHING;
/// Maximum XML element nesting depth allowed while parsing a `JUnit` report.
pub(super) const MAX_DEPTH: usize = 64;
/// Maximum bytes retained per failing test case body before trimming from the front (preserving the tail).
pub(super) const MAX_BODY_CAPTURE: usize = 16_384;
/// The outer container tag name.
pub(super) const TAG_TESTSUITES: &str = "testsuites";
/// The suite tag name.
pub(super) const TAG_TESTSUITE: &str = "testsuite";
/// The test case tag name.
pub(super) const TAG_TESTCASE: &str = "testcase";
/// The failure child tag name.
pub(super) const TAG_FAILURE: &str = "failure";
/// The error child tag name.
pub(super) const TAG_ERROR: &str = "error";
/// The `classname` attribute.
pub(super) const ATTR_CLASSNAME: &str = "classname";
/// The `name` attribute.
pub(super) const ATTR_NAME: &str = "name";
/// The `file` attribute.
pub(super) const ATTR_FILE: &str = "file";
/// The `line` attribute.
pub(super) const ATTR_LINE: &str = "line";
/// The `message` attribute.
pub(super) const ATTR_MESSAGE: &str = "message";
/// The `type` attribute.
pub(super) const ATTR_TYPE: &str = "type";
/// The `failures` count attribute on a suite.
pub(super) const ATTR_FAILURES: &str = "failures";
/// The `errors` count attribute on a suite.
pub(super) const ATTR_ERRORS: &str = "errors";
/// Error when the document contains no `<testsuite>` or `<testsuites>` root.
pub(super) const ERR_NO_ROOT: &str = "expected a <testsuite> or <testsuites> root element";
/// Error when an unexpected root tag is encountered.
pub(super) const ERR_WRONG_ROOT: &str = "root element must be <testsuite> or <testsuites>";
/// Error when content appears outside the root element.
pub(super) const ERR_TRAILING: &str = "unexpected content outside the root element";
/// Error when nesting exceeds [`MAX_DEPTH`].
pub(super) const ERR_DEPTH: &str = "element nesting exceeds the maximum depth";
/// Error when a comment is not closed.
pub(super) const ERR_UNCLOSED_COMMENT: &str = "unterminated comment";
/// Error when a processing instruction is not closed.
pub(super) const ERR_UNCLOSED_PI: &str = "unterminated processing instruction";
/// Error when a DOCTYPE declaration is not closed.
pub(super) const ERR_UNCLOSED_DOCTYPE: &str = "unterminated DOCTYPE declaration";
/// Error when a CDATA section is not closed.
pub(super) const ERR_UNCLOSED_CDATA: &str = "unterminated CDATA section";
/// Error when an opening or closing tag is malformed.
pub(super) const ERR_MALFORMED_TAG: &str = "malformed tag";
/// Error when an attribute is malformed.
pub(super) const ERR_MALFORMED_ATTR: &str = "malformed attribute";
/// Error when an entity or character reference is invalid.
pub(super) const ERR_BAD_ENTITY: &str = "malformed character or entity reference";
/// Error when an element is left unclosed at end of input.
pub(super) const ERR_UNCLOSED_TAG: &str = "unclosed element at end of input";
/// Error when a closing tag does not match the open element.
pub(super) const ERR_MISMATCHED_TAG: &str = "mismatched closing tag";
