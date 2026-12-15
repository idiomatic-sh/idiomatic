//! Typed selection of a registration policy.
use instrumentation::Instruments;

/// Registration policy supplied to the language factory at the edge.
#[derive(Clone, Debug)]
pub struct WalkSelection<I, P, W> {
    /// Recorder used for all of the selected services.
    pub instruments: I,
    /// Construct the project policy independently of the worker.
    pub project: P,
    /// Supply the roles for each provider worker.
    pub worker: W,
}

impl<I: Instruments> From<I> for WalkSelection<I, (), ()> {
    fn from(instruments: I) -> Self {
        Self {
            instruments,
            project: (),
            worker: (),
        }
    }
}

/// Roles for a text parser and its relation readers.
#[derive(Clone, Debug)]
pub struct TextRoles<W, L, C, S, D, R> {
    /// Dictionary policy shared with registration.
    pub dictionaries: W,
    /// Lookup policy selected on the registrar.
    pub lookup: L,
    /// Cell encoding.
    pub cells: C,
    /// Text decoding.
    pub source: S,
    /// Diagnostic row projection.
    pub diagnostics: D,
    /// Additional relation-specific services.
    pub relations: R,
}

/// Target policies shared by a parser and its reference readers.
#[derive(Clone, Debug)]
pub struct TargetRoles<T, S> {
    /// Resolve a written path against its source file.
    pub targets: T,
    /// Encode an unknown symbol for an unbound import.
    pub unknown_symbol: S,
}

/// Link resolution policies selected independently for an HTML document.
#[derive(Debug, Clone)]
pub struct BaseRoles<L, B> {
    /// Resolve links relative to the effective base.
    pub links: L,
    /// Resolve the base itself against the document's original address.
    pub base: B,
}
