//! Static diagnostic and phase labels for the provider contract harness.

/// Phase label for minimal root-only open check.
pub(super) const PHASE_MINIMAL_ROOT: &str = "minimal root open";
/// Phase label for `SkipRootVisitor` walk check.
pub(super) const PHASE_SKIP_ROOT: &str = "SkipRootVisitor walk";
/// Phase label for `InterestSkipVisitor` walk check.
pub(super) const PHASE_INTEREST_SKIP: &str = "InterestSkipVisitor walk";

/// Comparison label for reused storage observation.
pub(super) const LABEL_REUSED_STORAGE: &str = "reused Storage";
/// Comparison label for fresh storage observation.
pub(super) const LABEL_FRESH_STORAGE: &str = "fresh Storage";
/// Comparison label for repeated large-file storage observation.
pub(super) const LABEL_REPEATED_LARGE: &str = "repeated large Storage";
/// Comparison label for initial large-file storage observation.
pub(super) const LABEL_FIRST_LARGE: &str = "first large Storage";

/// Span check label for capability-consistency visited nodes.
pub(super) const SPAN_CAPABILITY_NODE: &str = "capability-node";
/// Span check label for scoped syntax directives.
pub(super) const SPAN_SCOPED_DIRECTIVE: &str = "scoped_directive";
/// Span check label for deep-nesting visited non-leaf nodes.
pub(super) const SPAN_DEEP_NODE: &str = "deep-nesting-node";
/// Span check label for deep-nesting visited leaf nodes.
pub(super) const SPAN_DEEP_LEAF: &str = "deep-nesting-leaf";
/// Dedicated worker thread name for the 2 MiB deep-nesting stack probe.
pub(super) const THREAD_DEEP_NESTING_PROBE: &str = "deep-nesting-probe";

/// Span check label for full-walk visited AST nodes.
pub(super) const SPAN_NODE: &str = "node";
/// Span check label for full-walk emitted lexical tokens.
pub(super) const SPAN_TOKEN: &str = "token";
/// Span check label for full-walk emitted comments.
pub(super) const SPAN_COMMENT: &str = "comment";
/// Span check label for full-walk comment bodies.
pub(super) const SPAN_COMMENT_BODY: &str = "comment.body";
