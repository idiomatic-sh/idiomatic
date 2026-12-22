//! File-local catalog structures and directive input.
use crate::anchor_match::schema::FileCoordinates;
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Guard};
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{FactValue, FileFacts};
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatPrecision, LiteralKey, RawComment, SyntaxValue,
};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_table::table::types::Count;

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
                size_of_val(&**items) + items.iter().map(|item| item.key.len()).sum::<CatalogSize>()
            }
            SyntaxValue::FloatOrder { key, precision } => {
                key.capacity()
                    + match precision {
                        FloatPrecision::Inferred(single) => single.capacity(),
                        FloatPrecision::Single | FloatPrecision::Double => 0,
                    }
            }
            SyntaxValue::Absent | SyntaxValue::Number(_) => 0,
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

/// Facts depend exclusively on a property and its captured bytes. All returned
/// spans are relative, so identical spellings can share the provider result.
#[derive(Default)]
pub(super) struct SpellingCatalog {
    /// Owned keys never retain the input file.
    pub(super) entries: FxHashMap<SyntaxProperty, FxHashMap<Box<SourceBytes>, SyntaxValue>>,
    /// Bytes accounted for by the keys and values of this generation.
    pub(super) size: CatalogSize,
}

/// Line starts are indexed at most once on the first coordinate read.
pub(super) struct FileLocations<'a> {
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
pub(super) struct GuardEvaluation<'a, 's> {
    /// Subscriber.
    pub(super) flow: &'a CandidateFlow,
    /// Source bytes.
    pub(super) source: ByteSlice<'s>,
    /// File indices.
    pub(super) locations: &'a FileLocations<'s>,
    /// Worker-local spelling store.
    pub(super) catalog: &'a mut SpellingCatalog,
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
            annotations: facts.annotations,
            comments: facts.comments,
            answers,
            file,
        })
    }
}
