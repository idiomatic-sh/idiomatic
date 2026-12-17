//! Source locations and linking identities.
use std::ops::Range;
use std::sync::Arc;

/// The name a `let` gives a step, or a step is read under; identity is separate from spelling.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepName(pub StepSpelling, pub StepIdentified);

/// Whether a step name carries the identity linking gave its definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StepIdentified {
    /// Linking assigned this identity.
    Assigned(StepIdentity),
    /// No identity is assigned yet.
    Unassigned,
}

/// Whether a statement or refusal has source attribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attribution {
    /// Where it came from, through any hygienic fragment expansion.
    Located(QueryOrigin),
    /// No attribution was recorded.
    Unlocated,
}

/// Whether a program's identities and imports have been linked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linking {
    /// Source-local identities and imports are linked.
    Linked,
    /// The program is as its syntax gave it.
    Unlinked,
}

/// Where a linked syntax node came from, including the import and call path used to reach it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QueryOrigin {
    /// The source document that wrote the node.
    pub source_id: QuerySourceId,
    /// The original byte span in that document.
    pub span: QuerySpan,
    /// Import and call sites from the root to this source, shared by every origin reached through them.
    pub trace: QueryTrace,
}

/// One source boundary crossed while linking a fragment.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QueryTraceSite {
    /// The source containing this import or call.
    pub source_id: QuerySourceId,
    /// The imported or invoked source.
    pub target_id: QuerySourceId,
    /// The original byte span of the import or invocation.
    pub span: QuerySpan,
}

/// Borrowed UTF-8 query text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryView<'a>(&'a str);
impl<'a> From<&'a str> for QueryView<'a> {
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}
impl<'a> From<QueryView<'a>> for &'a str {
    fn from(value: QueryView<'a>) -> Self {
        value.0
    }
}
/// Owned query text.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryText(pub(crate) Box<str>);
impl AsRef<str> for QueryText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned step spelling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepSpelling(pub(crate) Box<str>);
impl AsRef<str> for StepSpelling {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned written relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenRelation(pub(crate) Box<str>);
impl AsRef<str> for WrittenRelation {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned operation name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationName(pub(crate) Box<str>);
impl AsRef<str> for OperationName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned argument name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArgumentName(pub(crate) Box<str>);
impl AsRef<str> for ArgumentName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned written literal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenLiteral(pub(crate) Box<str>);
impl AsRef<str> for WrittenLiteral {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned word text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordText(pub(crate) Box<str>);
impl AsRef<str> for WordText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned written name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenName(pub(crate) Box<str>);
impl AsRef<str> for WrittenName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned written parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenParameter(pub(crate) Box<str>);
impl AsRef<str> for WrittenParameter {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned type name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeName(pub(crate) Box<str>);
impl AsRef<str> for TypeName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Typed stepidentity in the original document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepIdentity(u64);
impl From<u64> for StepIdentity {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<StepIdentity> for u64 {
    fn from(value: StepIdentity) -> Self {
        value.0
    }
}
/// Typed byteoffset in the original document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(usize);
impl From<usize> for ByteOffset {
    fn from(value: usize) -> Self {
        Self(value)
    }
}
impl From<ByteOffset> for usize {
    fn from(value: ByteOffset) -> Self {
        value.0
    }
}

/// Half-open byte range in a query document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySpan {
    /// Inclusive start offset.
    pub start: ByteOffset,
    /// Exclusive end offset.
    pub end: ByteOffset,
}
/// Shared import/call sites in source order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct QueryTrace {
    /// One shared allocation for all origins carrying this trace.
    pub(crate) sites: Arc<[QueryTraceSite]>,
}

/// Stable identifier of a query document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySourceId(pub(crate) Arc<str>);

/// Exact source bytes retained for a module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourceBytes(pub Arc<str>);
/// Owned refusal message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefusalMessage(pub(crate) Box<str>);
impl AsRef<str> for RefusalMessage {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Owned observation name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationName(pub(crate) Box<str>);
impl AsRef<str> for ObservationName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Borrowed source word recognised by the lexer.
#[derive(Debug)]
pub struct BareWord<'i>(pub &'i str);

/// Half-open source interval from a successful grammar production.
pub(crate) struct SourceExtent(pub(crate) Range<usize>);

/// A word of the grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    /// `param`.
    Param,
    /// `import`.
    Import,
    /// `input`.
    Input,
    /// `output`.
    Output,
    /// `return`.
    Return,
    /// `relation`.
    Relation,
    /// `let`.
    Let,
    /// `emit`.
    Emit,
    /// `observe`.
    Observe,
    /// `subject`.
    Subject,
    /// `key`.
    Key,
    /// `select`.
    Select,
    /// `from`.
    From,
    /// `as`.
    As,
    /// `join`.
    Join,
    /// `on`.
    On,
    /// `where`.
    Where,
    /// `and`.
    And,
    /// `or`.
    Or,
    /// `not`.
    Not,
    /// `in`.
    In,
    /// `glob_any`.
    GlobAny,
    /// `float_text_gte`.
    FloatTextGte,
    /// `numeric_gte`.
    NumericGte,
    /// `integer_successor`.
    IntegerSuccessor,
    /// `starts_with`.
    StartsWith,
    /// `matches`.
    Matches,
    /// `ends_with`.
    EndsWith,
    /// `concat`.
    Concat,
    /// `pascal`.
    Pascal,
    /// `camel`.
    Camel,
    /// `snake`.
    Snake,
    /// `kebab`.
    Kebab,
    /// `lower`.
    Lower,
    /// `natural_lt`.
    NaturalLt,
}

/// A mark of the grammar made of more than one character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `!=`.
    Different,
    /// `<=`.
    AtMost,
    /// `>=`.
    AtLeast,
}

/// A position within the original source. The suffix always ends at the end of the source.
#[derive(Clone, Copy, Debug)]
pub struct QueryCursor<'i> {
    /// Complete source text used to compute offsets.
    pub(crate) original: QueryView<'i>,
    /// Unconsumed suffix of that source.
    pub(crate) remaining: QueryView<'i>,
}

/// Whether another grammar alternative can be attempted on complete source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrammarFault {
    /// This production did not match.
    Backtrack,
    /// This production matched but the rest of it was malformed.
    Cut,
}
