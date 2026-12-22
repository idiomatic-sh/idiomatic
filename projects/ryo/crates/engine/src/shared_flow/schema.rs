//! File-local catalog structures and directive input.
use crate::anchor_match::schema::FileCoordinates;
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Guard};
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, FloatPrecision, LiteralKey, RawComment, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_stream::schema::{FactValue, FileFacts, FileFlow};
use ryo_language::{ByteSpan, NameText, SyntaxProperty};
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
    pub(super) value: Option<SignedValue>,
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
