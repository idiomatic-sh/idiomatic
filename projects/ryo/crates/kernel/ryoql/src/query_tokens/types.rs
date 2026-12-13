//! Source locations and linking identities.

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

/// Private storage borrowed or moved between a lexical value and its conversion.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct OwnedSpelling(pub Box<str>);

use std::sync::Arc;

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
pub struct QueryText(OwnedSpelling);
impl AsRef<OwnedSpelling> for QueryText {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for QueryText {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<QueryText> for OwnedSpelling {
    fn from(value: QueryText) -> Self {
        value.0
    }
}

/// Owned step spelling.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepSpelling(OwnedSpelling);
impl AsRef<OwnedSpelling> for StepSpelling {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for StepSpelling {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<StepSpelling> for OwnedSpelling {
    fn from(value: StepSpelling) -> Self {
        value.0
    }
}

/// Owned written relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenRelation(OwnedSpelling);
impl AsRef<OwnedSpelling> for WrittenRelation {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for WrittenRelation {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<WrittenRelation> for OwnedSpelling {
    fn from(value: WrittenRelation) -> Self {
        value.0
    }
}

/// Owned operation name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationName(OwnedSpelling);
impl AsRef<OwnedSpelling> for OperationName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for OperationName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<OperationName> for OwnedSpelling {
    fn from(value: OperationName) -> Self {
        value.0
    }
}

/// Owned argument name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArgumentName(OwnedSpelling);
impl AsRef<OwnedSpelling> for ArgumentName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for ArgumentName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<ArgumentName> for OwnedSpelling {
    fn from(value: ArgumentName) -> Self {
        value.0
    }
}

/// Owned written literal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenLiteral(OwnedSpelling);
impl AsRef<OwnedSpelling> for WrittenLiteral {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for WrittenLiteral {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<WrittenLiteral> for OwnedSpelling {
    fn from(value: WrittenLiteral) -> Self {
        value.0
    }
}

/// Owned word text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordText(OwnedSpelling);
impl AsRef<OwnedSpelling> for WordText {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for WordText {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<WordText> for OwnedSpelling {
    fn from(value: WordText) -> Self {
        value.0
    }
}

/// Owned written name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenName(OwnedSpelling);
impl AsRef<OwnedSpelling> for WrittenName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for WrittenName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<WrittenName> for OwnedSpelling {
    fn from(value: WrittenName) -> Self {
        value.0
    }
}

/// Owned written parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WrittenParameter(OwnedSpelling);
impl AsRef<OwnedSpelling> for WrittenParameter {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for WrittenParameter {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<WrittenParameter> for OwnedSpelling {
    fn from(value: WrittenParameter) -> Self {
        value.0
    }
}

/// Owned type name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeName(OwnedSpelling);
impl AsRef<OwnedSpelling> for TypeName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for TypeName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<TypeName> for OwnedSpelling {
    fn from(value: TypeName) -> Self {
        value.0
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
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryTrace(TraceSites);
/// Private field storage of `QueryTrace`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct TraceSites(pub Arc<[QueryTraceSite]>);
impl AsRef<TraceSites> for QueryTrace {
    fn as_ref(&self) -> &TraceSites {
        &self.0
    }
}
impl From<TraceSites> for QueryTrace {
    fn from(value: TraceSites) -> Self {
        Self(value)
    }
}

/// Stable identifier of a query document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySourceId(SourceBytes);
/// Private field storage of `QuerySourceId`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct SourceBytes(pub Arc<str>);
impl AsRef<SourceBytes> for QuerySourceId {
    fn as_ref(&self) -> &SourceBytes {
        &self.0
    }
}
impl From<SourceBytes> for QuerySourceId {
    fn from(value: SourceBytes) -> Self {
        Self(value)
    }
}

/// Owned refusal message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefusalMessage(OwnedSpelling);
impl AsRef<OwnedSpelling> for RefusalMessage {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for RefusalMessage {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<RefusalMessage> for OwnedSpelling {
    fn from(value: RefusalMessage) -> Self {
        value.0
    }
}

/// Owned observation name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObservationName(OwnedSpelling);
impl AsRef<OwnedSpelling> for ObservationName {
    fn as_ref(&self) -> &OwnedSpelling {
        &self.0
    }
}
impl From<OwnedSpelling> for ObservationName {
    fn from(value: OwnedSpelling) -> Self {
        Self(value)
    }
}
impl From<ObservationName> for OwnedSpelling {
    fn from(value: ObservationName) -> Self {
        value.0
    }
}

/// Borrowed source word recognised by the lexer.
pub(crate) struct BareWord<'i>(pub &'i str);

/// Half-open source interval from a successful grammar production.
pub(crate) struct SourceExtent(pub(crate) std::ops::Range<usize>);
