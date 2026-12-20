//! Written roots, fragments and their source locations.
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Expression;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::ObservationName;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::TypeName;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenName;
use crate::query_tokens::types::WrittenParameter;
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;

/// A whole query: its parameters, its steps and the one `emit`.
#[derive(Clone, Debug, PartialEq)]
pub struct WrittenProgram {
    /// Whether source-local identities and imports have been linked for a complete query bundle.
    pub linked: Linking,
    /// The imported modules available to root-level calls.
    pub imports: Vec<ImportDeclaration>,
    /// Source attribution for original and linked syntax nodes.
    pub origins: Vec<QueryOrigin>,
    /// Typed signatures retained for every linked fragment invocation.
    pub fragment_contracts: Vec<FragmentContract>,
    /// Original source and call trace for each linked step definition.
    pub step_origins: BTreeMap<StepIdentity, QueryOrigin>,
    /// Original source for the root emit statement.
    pub emit_origin: Attribution,
    /// The `param` lines.
    pub parameters: Vec<ParameterDeclaration>,
    /// The `let` lines, in order.
    pub steps: Vec<LetStep>,
    /// Explicit named observation roots, separate from diagnostics.
    pub observations: Vec<WrittenObservation>,
    /// The `emit` line.
    pub emit: WrittenEmit,
}

/// A fragment invocation's typed input/output contract after hygienic linking.
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentContract {
    /// The first expanded definition, before which inputs are available.
    pub first: StepIdentity,
    /// The returned definition, whose columns must match the declared output.
    pub result: StepIdentity,
    /// Inputs bound at the call site.
    pub inputs: Vec<FragmentContractInput>,
    /// Declared output relation shape.
    pub output: RelationSignature,
    /// Where the output signature is written.
    pub output_span: QuerySpan,
    /// Original fragment identity and import/call trace.
    pub origin: QueryOrigin,
}

/// One input relation and the source actual bound at its call site.
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentContractInput {
    /// The fragment's input name.
    pub name: WrittenName,
    /// The source actual passed to that input.
    pub value: ArgumentValue,
    /// The required relation shape.
    pub relation: RelationSignature,
    /// Where the input is declared.
    pub span: QuerySpan,
}

/// `import suppress from "vendor/tool/suppress";`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportDeclaration {
    /// The local name of the imported module.
    pub alias: WrittenName,
    /// Its logical id in the immutable query bundle.
    pub module: WrittenLiteral,
    /// Where the import is written.
    pub span: QuerySpan,
}

/// A relation shape written in a fragment signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationSignature {
    /// Columns in their declared order.
    pub columns: Vec<SignatureColumn>,
    /// Where the `relation<...>` type is written.
    pub span: QuerySpan,
}

/// One named column and its RyoQL cell type in a relation signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureColumn {
    /// The column name.
    pub name: ColumnName,
    /// The cell type name.
    pub kind: TypeName,
    /// Where the name and type are written.
    pub span: QuerySpan,
}

/// A fragment input relation declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentInput {
    /// The name the fragment body uses as its relation source.
    pub name: WrittenName,
    /// The required relation shape.
    pub relation: RelationSignature,
    /// Where the declaration is written.
    pub span: QuerySpan,
}

/// A reusable RyoQL fragment module, parsed without treating it as a root query.
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentProgram {
    /// Modules visible to calls from this fragment.
    pub imports: Vec<ImportDeclaration>,
    /// Relation-valued inputs.
    pub inputs: Vec<FragmentInput>,
    /// Scalar parameters.
    pub parameters: Vec<ParameterDeclaration>,
    /// The declared output shape.
    pub output: RelationSignature,
    /// Where the output declaration is written.
    pub output_span: QuerySpan,
    /// The fragment's local steps.
    pub steps: Vec<LetStep>,
    /// The step returned as the fragment result.
    pub result: FragmentReturn,
}

/// Parsed fragment programs keyed by their logical module source ids.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FragmentPrograms(pub BTreeMap<QuerySourceId, FragmentProgram>);

impl core::ops::Deref for FragmentPrograms {
    type Target = BTreeMap<QuerySourceId, FragmentProgram>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for FragmentPrograms {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<QuerySourceId, FragmentProgram>> for FragmentPrograms {
    fn from(value: BTreeMap<QuerySourceId, FragmentProgram>) -> Self {
        Self(value)
    }
}

impl From<FragmentPrograms> for BTreeMap<QuerySourceId, FragmentProgram> {
    fn from(value: FragmentPrograms) -> Self {
        value.0
    }
}

impl IntoIterator for FragmentPrograms {
    type Item = (QuerySourceId, FragmentProgram);
    type IntoIter = std::collections::btree_map::IntoIter<QuerySourceId, FragmentProgram>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a FragmentPrograms {
    type Item = (&'a QuerySourceId, &'a FragmentProgram);
    type IntoIter = std::collections::btree_map::Iter<'a, QuerySourceId, FragmentProgram>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut FragmentPrograms {
    type Item = (&'a QuerySourceId, &'a mut FragmentProgram);
    type IntoIter = std::collections::btree_map::IterMut<'a, QuerySourceId, FragmentProgram>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl FromIterator<(QuerySourceId, FragmentProgram)> for FragmentPrograms {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (QuerySourceId, FragmentProgram)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl Extend<(QuerySourceId, FragmentProgram)> for FragmentPrograms {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (QuerySourceId, FragmentProgram)>,
    {
        self.0.extend(iter);
    }
}

/// Parsed root and module syntax before query-language linking runs.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedQueryBundle {
    /// Parsed root query.
    pub root: WrittenProgram,
    /// Parsed module documents keyed by their bundle ids.
    pub fragments: BTreeMap<QuerySourceId, FragmentProgram>,
}

/// The step returned by a fragment and the source location of its declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentReturn {
    /// The local result step.
    pub step: StepName,
    /// Where the return declaration is written.
    pub span: QuerySpan,
}

/// `param max-lines: integer;`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParameterDeclaration {
    /// The parameter's name.
    pub parameter: WrittenParameter,
    /// Its type, as written: `integer`, `list<string>`.
    pub kind: TypeName,
    /// Where it is written.
    pub span: QuerySpan,
}

/// `let long = select * from "filesystem.line-count";`.
#[derive(Clone, Debug, PartialEq)]
pub struct LetStep {
    /// The step's name.
    pub name: StepName,
    /// What it computes.
    pub expression: Expression,
    /// Where it is written.
    pub span: QuerySpan,
}

/// `emit step subject column key(columns);`.
#[derive(Clone, Debug, PartialEq)]
pub struct WrittenEmit {
    /// The step whose rows answer the query.
    pub step: StepName,
    /// The column holding the path a row is about.
    pub subject: ColumnName,
    /// The columns that identify a row.
    pub key: Vec<ColumnName>,
    /// Where it is written.
    pub span: QuerySpan,
}

/// An explicit top-level named-output declaration. Linking resolves its source identity once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenObservation {
    /// The actual source step.
    pub step: StepName,
    /// The exported name.
    pub name: ObservationName,
    /// The complete declaration's source range.
    pub span: QuerySpan,
    /// Attribution preserved through hygienic fragment expansion.
    pub origin: Attribution,
}

/// Eight 32-bit working words of a running SHA-256 catalog digest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DigestWords(pub [u32; 8]);

/// One 64-byte message block for SHA-256 catalog compression.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DigestBlock(pub [u8; 64]);

/// Number of pending bytes currently stored in a [`DigestBlock`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct DigestBuffered(pub usize);

/// Total input bytes absorbed into a running SHA-256 catalog digest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DigestLength(pub u64);

/// Running SHA-256 state for computing [`crate::ryo_ql_syntax::schema::CatalogDigest`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct CatalogDigestState {
    /// Eight 32-bit state words.
    pub words: DigestWords,
    /// Partial 64-byte block buffer.
    pub buffer: DigestBlock,
    /// Number of valid prefix bytes in `buffer`.
    pub buffered: DigestBuffered,
    /// Total byte count absorbed so far.
    pub total: DigestLength,
}
