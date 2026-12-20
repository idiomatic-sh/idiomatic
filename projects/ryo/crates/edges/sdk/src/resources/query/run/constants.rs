//! Relation metadata, diagnostics and instrumentation names for `query run`.

use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::CellKind;

/// Diagnostic returned when `Runner::run` receives an empty query list.
pub(super) const EMPTY_QUERIES_MESSAGE: &str = "at least one query is required";

/// Diagnostic used if an inner `QueryUseCase` ever returns fewer answers than requests.
pub(crate) const MISSING_ANSWER_MESSAGE: &str =
    "query use case returned fewer answers than requests";

/// Source identifier assigned to the root RyoQL query document.
pub(crate) const ROOT_SOURCE_ID: &str = "<query>";

/// Diagnostic returned when heading resolution receives an empty root query.
pub(crate) const BLANK_ROOT_HEADING_MESSAGE: &str = "query text is blank";

/// Time spent dispatching a checked tabular query.
pub(super) const RUN_DISPATCH: &[u8] = b"sdk.run.dispatch";

/// Fallback message returned when a missing contribution cannot be attributed to a disk open error.
pub(super) const CANNOT_READ_FILE_MESSAGE: &str = "cannot read the file";

/// Refusal message returned when a missing-contribution path escapes its repository root.
pub(super) const PATH_ESCAPES_ROOT_MESSAGE: &str = "path escapes repository root";

/// Diagnostic returned when a disk request supplies an empty repository root path.
pub(crate) const EMPTY_ROOT_MESSAGE: &str = "repository root path must not be empty";

/// Human-readable storage kind label for a relation column.
pub(crate) const CELL_KIND_LABELS: &[(CellKind, &str)] = &[
    (CellKind::Node, "node"),
    (CellKind::Symbol, "name"),
    (CellKind::File, "file"),
    (CellKind::Span, "span"),
    (CellKind::Number, "number"),
    (CellKind::Flag, "flag"),
];

/// Fallback label when a catalog table entry is missing.
pub(crate) const EMPTY_LABEL: &str = "";

/// One-sentence summaries of every built-in catalog relation.
pub(crate) const RELATION_SUMMARIES: &[(Relation, &str)] = &[
    (Relation::Function, "A function declaration."),
    (
        Relation::Annotates,
        "The type a binding, a parameter or a function result is annotated with, as written.",
    ),
    (
        Relation::Assigns,
        "The string literal a name is bound to, linked to the binding and the literal.",
    ),
    (
        Relation::Comment,
        "A line, block or doc comment: content without delimiters, with the full source span, and whether it is documentation.",
    ),
    (
        Relation::Directive,
        "An instruction to the build tool written in source, by its kind and its text as the tool reads it.",
    ),
    (
        Relation::Decorates,
        "A decoration of a declaration, by the path it names and the arguments it passes, in its place.",
    ),
    (
        Relation::Defines,
        "A name a file declares or brings in, under its shared kind, with the language's own refinement.",
    ),
    (
        Relation::Visibility,
        "The visibility a declaration is written with, as written.",
    ),
    (
        Relation::Inherits,
        "A base a type is declared to extend or implement, by the name it gives.",
    ),
    (
        Relation::Parameter,
        "A parameter of a function, method or closure.",
    ),
    (Relation::Reference, "A name used where it is not declared."),
    (
        Relation::Scope,
        "A scope of a file and the scope that directly encloses it; the module of the file encloses itself.",
    ),
    (
        Relation::StaticCall,
        "A call of a path written out, by the path it names.",
    ),
    (
        Relation::CallArgument,
        "An argument of a call of a path written out, by its place among the arguments.",
    ),
    (
        Relation::Resolves,
        "A type name written in a type position, with the declaration or import that binds it in the file.",
    ),
    (
        Relation::BindingEvent,
        "Ordered static name events within explicit evaluation phases.",
    ),
    (
        Relation::BindingRead,
        "Static reference classification; definite absence, possible absence and unsupported knowledge are distinct.",
    ),
    (
        Relation::BindingUse,
        "Known real declaration candidates for a semantic reference; unresolved references have no fake target edge.",
    ),
    (
        Relation::BindingResolution,
        "For each read or deletion and each namespace on its lookup path, the event in effect there in schedule order.",
    ),
    (
        Relation::LookupScope,
        "For each read or deletion of a name, the namespaces in which the name is looked up, nearest first.",
    ),
    (
        Relation::BindingShadow,
        "Concrete replacement and lexical-shadow associations between distinct declaration occurrences.",
    ),
    (
        Relation::ImplicitSymbol,
        "Potential implicit environment names, recorded origins and numeric availability, independent of occurrences or current-host presence.",
    ),
    (
        Relation::QualifiedName,
        "Canonical lexical import/builtin origins of load expressions; dynamic origins remain unknown. Builtin availability is compared numerically by since-major and since-minor against the consumer's language target. Version fields are inapplicable to non-builtin origins.",
    ),
    (
        Relation::Identifier,
        "Canonical lexical identifier spelling at its original syntax occurrence and source extent; independent of binding resolution.",
    ),
    (
        Relation::ExpressionShape,
        "Collision-safe file-local parsed expression identity: ignore source positions, trivia, redundant parentheses and read/write context; retain operators, semantic fields, child order within fields, canonical identifiers and typed parsed literal payloads. Unsupported expressions have no known class and are explicitly partial.",
    ),
    (
        Relation::LiteralProperties,
        "Optional parsed primitive kind and narrow zero, empty-string-or-bytes, and true-boolean properties; these columns do not imply general truthiness or runtime equality.",
    ),
    (
        Relation::FunctionTerminal,
        "Optional basic terminal behavior of function bodies.",
    ),
    (
        Relation::ExpressionType,
        "Optional basic parser-derived types of individual expressions.",
    ),
    (
        Relation::InterpolatedStringLiteral,
        "Optional parser-decoded literal fragments inside interpolated strings, with their owner; interpolation expressions and format specifications are not fragments.",
    ),
    (
        Relation::LanguageTarget,
        "The parser language target configured for a source file, as major and minor version numbers.",
    ),
    (
        Relation::CompilerFeature,
        "Explicit known file-wide compiler-language feature states; absent or unsupported capability is not an enabled=false row.",
    ),
    (
        Relation::AnnotationEvaluation,
        "When a language evaluates the expression of an annotation, computed by a language provider.",
    ),
    (
        Relation::ConstantKey,
        "Optional keys for parser-supported primitive and constant tuple expressions; keys are language-policy facts, not a general evaluator or a claim about unsupported expressions.",
    ),
    (
        Relation::FormatParse,
        "Optional parsed string-format outcome; parsed zero-field formats, malformed formats and dynamic unknown inputs are distinct.",
    ),
    (
        Relation::FormatField,
        "Optional conversion fields from successfully parsed decoded string formats; each row identifies its positional or mapping argument use.",
    ),
    (
        Relation::BraceFormatParse,
        "Optional outcomes for decoded brace-format strings, distinguishing valid, malformed, dynamic, and unavailable inputs.",
    ),
    (
        Relation::BraceFormatField,
        "Optional field selectors from decoded brace-format strings, including nested format-spec fields and duplicate occurrences.",
    ),
    (
        Relation::RawFormatSegment,
        "One outcome per raw string token, including empty and malformed bodies.",
    ),
    (
        Relation::RawFormatField,
        "Ordered fields from complete raw-token parses, retaining canonical unique flags without conversion policy; malformed segments contribute no fields.",
    ),
    (
        Relation::LiteralExpressionParse,
        "Syntactic parse outcomes for original string carriers, independent of type position.",
    ),
    (
        Relation::StaticImport,
        "A name an import brings into scope.",
    ),
    (
        Relation::StandardLibraryImport,
        "An import occurrence whose absolute module root is in the configured language release's standard library.",
    ),
    (Relation::StringLiteral, "A string literal, decoded."),
    (
        Relation::BytesLiteral,
        "Optional parser-decoded byte-string literals; hex-value contains two lowercase hexadecimal digits per octet, with adjacent pieces joined.",
    ),
    (
        Relation::FormatSpecification,
        "Optional decoded brace-string and f-string format specifications, field ancestry, source origins and target-version standard mini-language outcomes; custom __format__ semantics and call policy are separate.",
    ),
    (
        Relation::SyntaxChild,
        "An edge of the syntax tree, ordered under its parent, with the child's role under it.",
    ),
    (
        Relation::SyntaxError,
        "A parser or validation diagnostic with its stable provider code and its impact on semantic tree completeness.",
    ),
    (
        Relation::SyntaxTree,
        "A node or a token of the syntax tree, whitespace and comments included.",
    ),
    (
        Relation::SemanticSyntax,
        "Native syntax and parsed embedded expressions; token text is logical and spans retain physical source locations.",
    ),
    (
        Relation::SemanticChild,
        "An edge of the semantic syntax projection, ordered under its parent with its grammatical role.",
    ),
    (
        Relation::EmbeddedExpression,
        "A parsed semantic expression and its physical source carrier, context, and source-map fidelity.",
    ),
    (
        Relation::SourceLocation,
        "One-based lines, zero-based UTF-8 byte offsets and byte columns for syntax nodes and tokens.",
    ),
    (
        Relation::Mapping,
        "A mapping of a data document: a table of keys, however it is written.",
    ),
    (Relation::Entry, "A key of a data document with its value."),
    (
        Relation::SequenceElement,
        "A position of a sequence of a data document.",
    ),
    (
        Relation::Prose,
        "The text a reader of a document reads, in runs, with its markup joined and its code masked.",
    ),
    (
        Relation::NumericLiteral,
        "Optional parser-decoded integer or binary64 literal payload, with canonical decimal integer text of arbitrary precision and round-trip float text. Excludes booleans and complex values; unary signs remain syntax. Missing required parser payload makes the relation partial.",
    ),
    (
        Relation::TokenLink,
        "Physical native token successor, matching and immediate enclosing delimiter edges; absent links are omitted, never sentinel nodes.",
    ),
    (
        Relation::PatternParse,
        "Optional parse outcomes of the regular-expression patterns source elements carry, with the flags they were read with, and rows for refused carriers outside the patterns the language's constructor reads.",
    ),
    (
        Relation::PatternSyntax,
        "Optional elements of the parsed regular-expression patterns source elements carry, with the value a character or reference stands for.",
    ),
    (
        Relation::PatternChild,
        "Optional edges of the parsed regular-expression patterns source elements carry, ordered under their parent, with the child's role.",
    ),
    (
        Relation::FlowEdge,
        "The edges between the basic blocks of the control flow graphs of a file's functions.",
    ),
    (
        Relation::FlowBlock,
        "The basic blocks of the control flow graphs of a file's functions.",
    ),
    (
        Relation::FlowMember,
        "The basic block each element of a file's functions is evaluated in.",
    ),
    (
        Relation::FlowStep,
        "The steps of the basic blocks of the control flow graphs of a file's functions, in order: the statements, exits and tests that pass control.",
    ),
    (
        Relation::AttributePath,
        "Every path an attribute writes, as one name: its segments as written, joined by `::`, with comments and whitespace left out.",
    ),
    (
        Relation::DocumentLink,
        "A link in a document, with its enclosing node and target as written.",
    ),
    (
        Relation::ImplBlock,
        "An inherent or trait implementation block, with its self type and kind.",
    ),
    (
        Relation::TypeBound,
        "A trait bound on a generic parameter or associated type, with its enclosing declaration.",
    ),
    (
        Relation::PackageDependency,
        "A package that depends on another, with how, and the versions it admits.",
    ),
    (
        Relation::WorkspaceMember,
        "A package that belongs to a workspace.",
    ),
    (
        Relation::SourceDependency,
        "A path written in one source file that names what another source file owns.",
    ),
    (
        Relation::AnalyzedSource,
        "A source file whose written paths a language examined in full.",
    ),
    (
        Relation::FilePackage,
        "The package a file of the repository belongs to.",
    ),
    (
        Relation::ModuleIdentity,
        "The importable module identity of a source file, established from project context.",
    ),
    (
        Relation::ProjectNamespaceMembership,
        "Observed module, package, and namespace entry kinds for each imported dotted prefix under host-declared ordered project search roots; unknown rows make the relation incomplete.",
    ),
    (
        Relation::ManifestDiagnostic,
        "A source-mapped syntax or schema diagnostic reported by a requested metadata validator; it is not a filesystem read failure.",
    ),
    (
        Relation::FilesystemFile,
        "A file of the repository, whatever kind of file it is; the engine gives it, no language does.",
    ),
    (
        Relation::FilesystemLineCount,
        "A file of the repository with its total line count, whatever kind of file it is; the engine gives it, no language does.",
    ),
    (
        Relation::FilesystemExecutable,
        "A file with a known input-edge POSIX executable-bit observation; unknown observations remain incomplete, and unsupported permission models have no row.",
    ),
    (
        Relation::FilesystemReadFailure,
        "An inventoried primary path whose discovery or disk read failed; no source or syntax is implied.",
    ),
    (
        Relation::FilesystemLine,
        "Every line of each inventoried file, with its 1-based line number, byte span, and UTF-8 text.",
    ),
];
