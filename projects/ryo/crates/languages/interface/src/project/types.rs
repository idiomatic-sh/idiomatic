//! Typed selection of a registration policy.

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

/// Worker policies for structural keys, flow reparsing, and literal decoding.
#[derive(Debug, Clone)]
pub struct FlowRoles<K, S, D, F, T> {
    /// Convert flow facts to the symbols of the selected catalog.
    pub terms: T,
    /// Translate flow graph values with the vocabulary selected at registration.
    pub flow_words: F,
    /// Index keys for the current file.
    pub keys: K,
    /// Read the same input while constructing the flow graph.
    pub flow_source: S,
    /// Decode numeric literals for both tree writing and syntax reading.
    pub decoded: D,
}

/// Worker policies for resolving names and expanding syntax in source order.
#[derive(Debug, Clone)]
pub struct ExpansionRoles<E, D, S, N, B, M, H, P> {
    /// Read elements of the input file.
    pub elements: E,
    /// Decode source tokens.
    pub decoded: D,
    /// Manage the per-file symbols.
    pub symbols: S,
    /// Read and compare names.
    pub names: N,
    /// Attach generated syntax to the file.
    pub builders: B,
    /// Distinguish expansions from original source.
    pub expansion_marks: M,
    /// Reset retained structural classes between inputs.
    pub shapes: H,
    /// Prepare expression classes on the worker recorder.
    pub index: P,
}

/// The registration observer and worker constructors used after project selection.
#[derive(Debug)]
pub struct WorkerSelection<I, W> {
    /// Measurement kit retained by each worker.
    pub instruments: I,
    /// Construct the selected provider roles.
    pub worker: W,
}

/// Vocabulary and selection policies retained by the relation reader.
#[derive(Debug, Clone)]
pub struct ReaderRoles<T, S> {
    /// Vocabulary chosen at registration.
    pub terms: T,
    /// Row selector supplied by the worker.
    pub selector: S,
}
