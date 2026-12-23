//! File-local catalog structures and directive input.
use crate::anchor_match::schema::{FileCoordinates, GuardFailure, SourceLineOffsets};
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Capture, Guard,
};
use instrumentation::MeasurementCount;
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, FloatPrecision, LiteralKey, RawComment, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_stream::schema::{FactValue, FileFacts, FileFlow};
use ryo_language::{ByteSpan, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::MatchExtent;
use ryo_table::table::types::Count;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
/// An output identity scoped to a rule.
type OutputKey = (usize, u32);
/// Byte bounds of a projected match.
type OutputRange = (u32, u32);
/// Per-file projection and policy state.
#[derive(Default)]
pub(super) struct Projections<F> {
    /// Accepted rows.
    pub(super) published: Vec<BoundCandidate>,
    /// Rows awaiting comment suppression.
    pub(super) governed: Vec<Governed>,
    /// Exclusions for the same witness and range.
    pub(super) excluded: BTreeSet<(OutputKey, OutputRange)>,
    /// First projected range per witness.
    pub(super) earliest: BTreeMap<OutputKey, OutputRange>,
    /// Policy metadata initialized on first use.
    pub(super) policy: OnceCell<F>,
}

/// Size of an owned property.
type CatalogSize = usize;
/// Heap storage owned by the value, with exact-sized slices.
pub(super) struct FactStorage(pub(super) CatalogSize);
impl From<&SyntaxValue> for FactStorage {
    fn from(value: &SyntaxValue) -> Self {
        Self(match value {
            SyntaxValue::Text(text) => text.capacity(),
            SyntaxValue::Expression(key) => {
                key.shape.len()
                    + size_of_val(&*key.literals)
                    + key
                        .literals
                        .iter()
                        .map(|literal| match literal {
                            LiteralKey::Integer(suffix) => suffix.len(),
                            LiteralKey::Single(_)
                            | LiteralKey::Double(_)
                            | LiteralKey::Inferred(..) => 0,
                        })
                        .sum::<CatalogSize>()
            }
            SyntaxValue::Items(items) => {
                size_of_val(&**items)
                    + items
                        .iter()
                        .map(|item| match &item.key {
                            SyntaxItemKey::Text(text) => text.len(),
                            SyntaxItemKey::PatternIssue(_)
                            | SyntaxItemKey::PatternReference(_)
                            | SyntaxItemKey::PatternSequence(_)
                            | SyntaxItemKey::PatternClass(_)
                            | SyntaxItemKey::PatternCharacter { .. } => 0,
                        })
                        .sum::<CatalogSize>()
            }
            SyntaxValue::FloatOrder { key, precision } => {
                key.capacity()
                    + match precision {
                        FloatPrecision::Inferred(single) => single.capacity(),
                        FloatPrecision::Single | FloatPrecision::Double => 0,
                    }
            }
            SyntaxValue::Absent
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Number(_) => 0,
        })
    }
}

/// One finding and the emitting arm.
type Governed = (BoundCandidate, usize);
/// Native file position.
type SourceIndex = usize;
/// Borrowed file bytes.
type SourceBytes = [u8];
/// Inputs and publication destination for one file.
#[derive(Debug)]
pub struct DirectiveBatch<'a> {
    /// Compiled grammar and subscribers.
    pub(super) program: &'a AnchorProgram,
    /// Original file.
    pub(super) source: &'a SourceBytes,
    /// Cached line starts.
    pub(super) starts: &'a [SourceIndex],
    /// Parsed comments only.
    pub(super) comments: &'a [RawComment],
    /// Governed candidates.
    pub(super) rows: &'a mut Vec<Governed>,
    /// Already accepted candidates.
    pub(super) published: &'a mut Vec<BoundCandidate>,
}

/// Mathematical value of a scalar.
type SignedValue = i64;
/// A pending correlated expansion.
type PendingRow = (AnchorHit, Vec<(Count, SyntaxProperty, SyntaxValue)>);
/// A direct file-local read.
type FactKey = (ByteSpan, SyntaxProperty);

/// Maximum of one correlated column and the predicate that consumes it.
pub(super) struct WindowMaximum<'a> {
    /// Aggregate comparison.
    pub(super) guard: &'a Guard,
    /// Empty for an undefined arithmetic result.
    pub(super) value: Result<SignedValue, GuardFailure>,
}

/// Identical spellings share answers within one file. The next file may use a
/// different grammar even when its captured bytes are identical.
#[derive(Default)]
pub(super) struct SpellingCatalog<S> {
    /// Provider scratch reused between files and spelling reads.
    pub(super) storage: S,
    /// Owned keys never retain the input file.
    pub(super) entries: FxHashMap<SyntaxProperty, FxHashMap<Box<SourceBytes>, SyntaxValue>>,
    /// Bytes accounted for by the keys and values of this generation.
    pub(super) size: CatalogSize,
}

/// Line starts are indexed at most once on the first coordinate read.
pub(super) struct FileLocations<'a> {
    /// Shared control flow positions.
    pub(super) graph: FileFlow,
    /// Scopes recorded during the grammar visit.
    pub(super) annotations: Vec<ScopedAnnotation>,
    /// Comment offsets borrowed from this parse.
    pub(super) comments: Vec<RawComment>,
    /// File-relative answers never enter the spelling cache.
    pub(super) answers: FxHashMap<FactKey, SyntaxValue>,
    /// Repository-relative path.
    pub(super) file: FileCoordinates<'a>,
}

/// Scratch and source for one candidate guard.
pub(super) struct GuardEvaluation<'a, 's, S> {
    /// Subscriber.
    pub(super) flow: &'a CandidateFlow,
    /// Source bytes.
    pub(super) source: ByteSlice<'s>,
    /// File indices.
    pub(super) locations: &'a FileLocations<'s>,
    /// Worker-local spelling store.
    pub(super) catalog: &'a mut SpellingCatalog<S>,
    /// Expansion queue.
    pub(super) pending: &'a mut Vec<PendingRow>,
    /// The original row's known values.
    pub(super) values: &'a mut Vec<(Count, SyntaxProperty, SyntaxValue)>,
}

impl<'a> TryFrom<(FileCoordinates<'a>, FileFacts)> for FileLocations<'a> {
    type Error = WalkError;
    fn try_from((file, facts): (FileCoordinates<'a>, FileFacts)) -> Result<Self, Self::Error> {
        let mut answers = FxHashMap::default();
        for request in facts.requests {
            let FactValue::Ready(value) = request.value else {
                return Err(WalkError::Library);
            };
            let _previous = answers.insert((request.span, request.property), value);
        }
        Ok(Self {
            graph: facts.flow,
            annotations: facts.annotations,
            comments: facts.comments,
            answers,
            file,
        })
    }
}

/// Refuse a provider that answers a closed property with an unrelated value,
/// including a source spelling that happens to match a category name.
pub(super) struct FactDomain;
impl TryFrom<(SyntaxProperty, &SyntaxValue)> for FactDomain {
    type Error = WalkError;
    fn try_from((property, fact): (SyntaxProperty, &SyntaxValue)) -> Result<Self, WalkError> {
        if matches!(fact, SyntaxValue::Absent) {
            return Ok(Self);
        }
        let valid = match property {
            SyntaxProperty::PatternStatus => matches!(fact, SyntaxValue::PatternStatus(_)),
            SyntaxProperty::BindingAccess => matches!(fact, SyntaxValue::BindingAccess(_)),
            SyntaxProperty::BindingState => matches!(fact, SyntaxValue::BindingState(_)),
            SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingDeclaration => matches!(fact, SyntaxValue::Items(_)),
            SyntaxProperty::BindingTarget => {
                matches!(fact, SyntaxValue::Items(_) | SyntaxValue::Text(_))
            }
            SyntaxProperty::ExpressionKey => matches!(fact, SyntaxValue::Expression(_)),
            SyntaxProperty::NumericOrder => {
                matches!(fact, SyntaxValue::FloatOrder { .. } | SyntaxValue::Text(_))
            }
            SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::BindingKind => matches!(fact, SyntaxValue::Text(_)),
            SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericWidth
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericFractionLength
            | SyntaxProperty::NumericIntegerLength
            | SyntaxProperty::NumericFractionGroup
            | SyntaxProperty::NumericIntegerGroup
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::FlowPath => matches!(fact, SyntaxValue::Number(_)),
        };
        valid.then_some(Self).ok_or(WalkError::Library)
    }
}

/// Render only keys belonging to the requested collection.
pub(super) struct ItemText(pub(super) String);
impl TryFrom<(SyntaxProperty, &SyntaxItem)> for ItemText {
    type Error = WalkError;
    fn try_from((property, item): (SyntaxProperty, &SyntaxItem)) -> Result<Self, WalkError> {
        let name: NameText<'static> = match (property, &item.key) {
            (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(value)) => {
                (*value).into()
            }
            (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(value)) => (*value).into(),
            (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(value)) => {
                (*value).into()
            }
            (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(value)) => (*value).into(),
            (
                SyntaxProperty::PatternCharacter,
                SyntaxItemKey::PatternCharacter { escape, code_point },
            ) => {
                let notation = NameText::from(*escape);
                if let CharacterEscape::Octal(digits) = escape {
                    return Ok(Self(format!("{} {digits} U+{code_point:04X}", notation.0)));
                }
                return Ok(Self(format!("{} U+{code_point:04X}", notation.0)));
            }
            (
                SyntaxProperty::DecorationItem
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::BindingDeclaration,
                SyntaxItemKey::Text(text),
            ) => return Ok(Self(text.to_string())),
            (_, _) => return Err(WalkError::Library),
        };
        Ok(Self(name.0.to_owned()))
    }
}

/// Per-file observations for candidate publication.
#[derive(Debug, Default)]
pub(super) struct SharedFlowTotals {
    /// Distinct contextual requests.
    pub(super) fact_requests: u64,
    /// Files analyzed with control flow.
    pub(super) cfg_files: u64,
    /// Files analyzed for semantics.
    pub(super) semantic_files: u64,
    /// Candidates surviving publication.
    pub(super) candidates_published: u64,
}

/// Individual events recorded at the end of each file.
#[derive(Debug)]
pub(super) enum SharedFlowCount {
    /// Total fact requests.
    FactRequests(u64),
    /// Total cfg files.
    CfgFiles(u64),
    /// Total semantic files.
    SemanticFiles(u64),
    /// Total candidates published.
    CandidatesPublished(u64),
}

impl From<SharedFlowCount> for MeasurementCount {
    fn from(event: SharedFlowCount) -> Self {
        let (name, amount) = match event {
            SharedFlowCount::FactRequests(value) => (stringify!(fact_requests), value),
            SharedFlowCount::CfgFiles(value) => (stringify!(cfg_files), value),
            SharedFlowCount::SemanticFiles(value) => (stringify!(semantic_files), value),
            SharedFlowCount::CandidatesPublished(value) => {
                (stringify!(candidates_published), value)
            }
        };
        Self {
            name: name.into(),
            value: amount.into(),
        }
    }
}

/// Destination for diagnostic evidence.
pub(super) enum DiagnosticOutput<'a> {
    /// No contextual errors requested.
    Skip,
    /// Append to the caller's buffer.
    Collect(&'a mut Vec<ByteSpan>),
}

/// Cached byte positions for line-based extents.
pub(super) struct FileLineIndex<'a>(pub(super) &'a [SourceIndex]);
impl<'a> From<(&'a FileLocations<'_>, &SourceBytes)> for FileLineIndex<'a> {
    fn from((file, source): (&'a FileLocations<'_>, &SourceBytes)) -> Self {
        Self(
            &file
                .file
                .starts
                .get_or_init(|| SourceLineOffsets::from(source))
                .0,
        )
    }
}
/// Group and publish by the same identity, independent of the reported range.
pub(super) struct OutputIdentity<'a>(pub(super) &'a Capture);
impl<'a> TryFrom<(MatchExtent, &'a AnchorHit)> for OutputIdentity<'a> {
    type Error = GuardFailure;
    fn try_from((extent, hit): (MatchExtent, &'a AnchorHit)) -> Result<Self, Self::Error> {
        match extent {
            MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => {
                hit.bindings.get(usize::from(slot))
            }
            MatchExtent::First
            | MatchExtent::Single
            | MatchExtent::Span(_)
            | MatchExtent::FromLine(_)
            | MatchExtent::ThroughLine(_)
            | MatchExtent::Gap(_)
            | MatchExtent::LineUntil(_)
            | MatchExtent::Since(_)
            | MatchExtent::Until(_) => hit.bindings.first(),
        }
        .map(Self)
        .ok_or(GuardFailure::Undefined)
    }
}

/// Resolve the output interval only for surviving, ordered bindings.
pub(super) struct CandidateProjection(pub(super) BoundCandidate);
impl TryFrom<(&CandidateFlow, &AnchorHit, &FileLocations<'_>, &SourceBytes)>
    for CandidateProjection
{
    type Error = GuardFailure;
    fn try_from(
        (flow, hit, file, source): (&CandidateFlow, &AnchorHit, &FileLocations<'_>, &SourceBytes),
    ) -> Result<Self, Self::Error> {
        let binding = |index: Count| {
            hit.bindings
                .get(usize::from(index))
                .ok_or(GuardFailure::Undefined)
        };
        let first = hit.bindings.first().ok_or(GuardFailure::Undefined)?;
        let (start, end) = match flow.extent {
            MatchExtent::Exclude(_)
            | MatchExtent::First
            | MatchExtent::Single
            | MatchExtent::Keyed(_) => (first.start, first.end),
            MatchExtent::Span(index) => {
                let last = binding(index)?;
                (first.start.min(last.start), first.end.max(last.end))
            }
            MatchExtent::FromLine(index) | MatchExtent::LineUntil(index) => {
                let starts = FileLineIndex::from((file, source)).0;
                let last = binding(index)?;
                let Ok(pos) = usize::try_from(first.start.min(last.start)) else {
                    return Err(GuardFailure::Range);
                };
                let line = starts.partition_point(|start| *start <= pos);
                let Ok(begin) = u32::try_from(
                    *starts
                        .get(line.checked_sub(1).ok_or(GuardFailure::Range)?)
                        .ok_or(GuardFailure::Range)?,
                ) else {
                    return Err(GuardFailure::Range);
                };
                (
                    begin,
                    if matches!(flow.extent, MatchExtent::LineUntil(_)) {
                        last.start
                    } else {
                        first.end.max(last.end)
                    },
                )
            }
            MatchExtent::ThroughLine(index) => {
                let last = binding(index)?;
                let Ok(pos) = usize::try_from(last.end.saturating_sub(1).max(last.start)) else {
                    return Err(GuardFailure::Range);
                };
                let starts = FileLineIndex::from((file, source)).0;
                let line = starts.partition_point(|start| *start <= pos);
                let Ok(end) = u32::try_from(starts.get(line).copied().unwrap_or(source.len()))
                else {
                    return Err(GuardFailure::Range);
                };
                (first.start, end)
            }
            MatchExtent::Since(index) => (first.end, binding(index)?.end),
            MatchExtent::Until(index) => (first.start, binding(index)?.start),
            MatchExtent::Gap(index) => (first.end, binding(index)?.start),
        };
        (start <= end)
            .then_some(Self(BoundCandidate {
                rule: flow.rule,
                id: OutputIdentity::try_from((flow.extent, hit))?.0.id,
                start,
                end,
            }))
            .ok_or(GuardFailure::Range)
    }
}
