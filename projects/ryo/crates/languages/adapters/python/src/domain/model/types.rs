//! The types of the `model` concept: plain data, public fields and derives, with no constructor and no inherent impl. What the
//! language works out of a file once, before its readers run.

use ryo_language::Position;

/// One language operation or structured-control delimiter in a static evaluation schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingAction {
    /// Read an existing name.
    Read,
    /// Introduce a real declaration identity.
    Bind,
    /// Declare a type without initializing a value.
    Annotation,
    /// Explicitly delete a name.
    Delete,
    /// Remove an exception target at handler exit.
    Cleanup,
    /// Declare module namespace routing.
    Global,
    /// Declare enclosing function namespace routing.
    Nonlocal,
    /// Begin an immediate or deferred evaluation boundary.
    BeginPhase,
    /// Finish a phase before dependent phases inherit it.
    EndPhase,
    /// Fork alternatives from the current environment.
    BeginAlternatives,
    /// Finish one arm and restart from the same entry environment.
    NextAlternative,
    /// Join all completed arms with explicit possible absence.
    EndAlternatives,
}
/// A real syntax occurrence scheduled inside one execution boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingStep {
    /// The actual occurrence, also used for implicit handler cleanup.
    pub occurrence: Position,
    /// Real module, callable, generator or deferred annotation identity.
    pub phase: Position,
    /// Language action, not a diagnostic or runtime initialization claim.
    pub action: BindingAction,
}
/// Deferred regions have grammar-specific entry points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BindingPhaseKind {
    /// Callable body evaluated after its enclosing definition phase.
    Callable,
    /// Generator target/filter/result evaluated separately from its first iterable.
    Generator,
    /// A type expression not evaluated where it stands: a deferred native or embedded one, or one Python never evaluates (the
    /// annotation of a function's variable). Its names are read over the finished environment of the phase around it.
    Type,
}
/// A deferred region waits for its enclosing execution phase to complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BindingPhase {
    /// Real syntax root and public phase identity.
    pub root: Position,
    /// The execution boundary whose completed environment it inherits.
    pub parent: Position,
    /// Which grammar fields execute on entry.
    pub kind: BindingPhaseKind,
}
/// Whether native annotations use deferred source-name evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BindingAnnotationTiming {
    /// Native annotation expressions execute in the enclosing phase.
    #[default]
    Immediate,
    /// Future annotations defer native annotation name lookup.
    Deferred,
}
/// What a declaration `x: T` without a value does to the name `x`, by the kind of the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AnnotatedDeclarations {
    /// A module that runs: the declaration gives the name no value, so a read of the name that reaches only it reads nothing.
    #[default]
    Unbound,
    /// A stub, which is never run: the typing specification reads its `x: T` as the declaration of `x` with the type `T`, so a
    /// read of `x` that reaches it uses it.
    Declared,
}
/// Reusable event and deferred-region buffers; constructed only on demand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BindingSchedule {
    /// Native annotation timing; quoted expressions are always separate deferred regions.
    pub annotations: BindingAnnotationTiming,
    /// Static event order, including structured alternatives rather than last-arm wins.
    pub steps: Vec<BindingStep>,
    /// Deferred regions in dependency order.
    pub phases: Vec<BindingPhase>,
    /// Per walked position, the phase it is evaluated in (`Position::from(u32::MAX)` where the walk
    /// did not reach it); written by the same walk that writes the steps.
    pub region: Vec<Position>,
}

use ryo_language::RetainedKeyIndex;

/// Whether the entire current table is safe to publish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeyTableState {
    /// No storage refusal occurred.
    #[default]
    Whole,
    /// At least one required buffer could not grow.
    Partial,
}

/// Per-file key index pairing `RetainedKeyIndex` with element classes and a scratch word buffer.
#[derive(Clone, Debug)]
pub(crate) struct KeyTable<Class, Word> {
    /// Instance-local reservation script for deterministic failure tests.
    #[cfg(test)]
    pub(crate) reservations: crate::fixtures::key_storage::KeyReservations,
    /// Remains partial until this table is cleared for a new file.
    pub(crate) state: KeyTableState,
    /// Interned structural keys retained across files.
    pub(crate) index: RetainedKeyIndex<Class, Word>,
    /// Assigned equivalence class per node position.
    pub(crate) classes: Vec<Option<Class>>,
    /// Scratch buffer staged before committing a complete key into `index`.
    pub(crate) pending: Vec<Word>,
}

impl<Class, Word> Default for KeyTable<Class, Word> {
    fn default() -> Self {
        Self {
            #[cfg(test)]
            reservations: crate::fixtures::key_storage::KeyReservations::default(),
            state: KeyTableState::Whole,
            index: RetainedKeyIndex::default(),
            classes: Vec::new(),
            pending: Vec::new(),
        }
    }
}

use crate::domain::constant_numbers::types::{NumberKey, NumericState};
use ryo_language::Symbol;

/// A literal category whose equality remains structural in this relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LiteralKind {
    /// An integer outside the supported exact numeric range.
    Integer,
    /// A decoded string.
    String,
    /// Parser-decoded bytes.
    Bytes,
    /// The unique `None` literal.
    Null,
    /// The unique ellipsis literal.
    Ellipsis,
}

/// One full key part. Tags distinguish numbers, structural literals and tuple boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum KeyWord {
    /// A normalized Python numeric value.
    Number(NumberKey),
    /// A structural literal category and its canonical parser-owned value, when it has one.
    Literal(LiteralKind, Option<Symbol>),
    /// Start of a tuple key.
    Tuple,
    /// A child key's original representative, already canonicalized in this file.
    Child(Position),
    /// End of a tuple key.
    EndTuple,
}

/// One constant expression's canonical representative and optional numeric payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyClass {
    /// The first original occurrence with this full key.
    pub representative: Position,
    /// Numeric data used by bounded unary and complex addition/subtraction normalization.
    pub number: Option<NumericState>,
}

/// A text a filler builds for one row and reuses for the next.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextBuffer(pub String);

/// Reserve the worker's class table before a reverse pass.
#[derive(Debug)]
pub(crate) struct KeyTablePreparer<I, M> {
    /// Provider's recording kit.
    pub(crate) instruments: I,
    /// Reservation failure policy.
    pub(crate) model: M,
}
