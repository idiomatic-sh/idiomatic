//! Reading syntax and assembling immutable source bundles.
use super::{
    errors::SyntaxError,
    interface::Syntax,
    types::{
        ArgumentName, CatalogContent, CatalogIdentity, CatalogSource, FragmentProgram,
        OperationName, ParsedQueryBundle, QueryModuleCatalog, QueryModuleSource, QueryOrigin,
        QuerySourceId, QueryText, QueryTrace, QueryTraceSite, QueryView, RyoQlQuery, StepSpelling,
        TypeName, WordText, WrittenLiteral, WrittenName, WrittenParameter, WrittenProgram,
        WrittenRelation,
    },
};
use crate::parse::types::RyoqlPoint;
use crate::syntax::errors::QueryBundleError;
use instrumentation::{Instruments, PointName};
use std::collections::BTreeMap;
use winnow::{Parser as _, stream::LocatingSlice};
/// Instrumentation selected when wiring a syntax service.
pub trait SyntaxEnv: Send + Sync {
    /// The injected recorder or Off.
    type Instruments: Instruments;
}
/// RyoQL grammar reader bound to its instrumentation.
#[derive(Debug)]
pub struct SyntaxService<E: SyntaxEnv> {
    /// Recorder supplied when constructing this service.
    instruments: E::Instruments,
}
impl<E: SyntaxEnv> SyntaxService<E> {
    /// Bind the recorder for the lifetime of this service.
    #[must_use = "use the constructed syntax reader to parse the source"]
    pub const fn new(instruments: E::Instruments) -> Self {
        Self { instruments }
    }
}
/// Borrow the import trace.
#[must_use = "use the returned source information in the calling operation"]
pub fn sites(trace: &QueryTrace) -> &[QueryTraceSite] {
    crate::program::service::trace_sites(trace)
}
/// Borrow the source id.
#[must_use = "use the returned source information in the calling operation"]
pub fn root_id(query: &RyoQlQuery) -> &QuerySourceId {
    crate::program::service::document_id(crate::program::service::root_document(query))
}
/// Borrow the exact document identifier.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn query_source_id_text(id: &QuerySourceId) -> QueryView<'_> {
    crate::program::service::source_text(id)
}
/// Read the root source.
#[must_use = "use the returned source information in the calling operation"]
pub fn root(query: &RyoQlQuery) -> QueryView<'_> {
    crate::program::service::document_text(crate::program::service::root_document(query))
}
/// Read the module catalog.
#[must_use = "use the returned source information in the calling operation"]
pub fn modules(query: &RyoQlQuery) -> &QueryModuleCatalog {
    crate::program::service::bundle_modules(query)
}
/// Identify the shared catalog deterministically by its ordered module contents.
#[must_use = "use the resolved catalog identity when grouping documents"]
pub fn identity(catalog: &QueryModuleCatalog) -> CatalogIdentity {
    crate::program::service::catalog_identity(catalog.clone())
}
/// Determine whether this catalog contains documents.
#[must_use = "use the returned source information in the calling operation"]
pub fn content(catalog: &QueryModuleCatalog) -> CatalogContent {
    if crate::program::service::indexed(catalog).is_empty() {
        CatalogContent::Empty
    } else {
        CatalogContent::Modules
    }
}
/// Visit every module in source-id order.
pub fn sources(catalog: &QueryModuleCatalog) -> impl Iterator<Item = CatalogSource<'_>> {
    crate::program::service::indexed(catalog)
        .iter()
        .map(|(id, source)| CatalogSource {
            id,
            name: crate::program::service::document_id(source),
            text: crate::program::service::document_text(source),
        })
}
/// Construct a source module without changing any bytes.
///
/// # Errors
///
/// Rejects a blank or whitespace-only source id.
pub fn query_module_source_try_new(
    id: QueryView<'_>,
    text: QueryView<'_>,
) -> Result<QueryModuleSource, QueryBundleError> {
    if <&str>::from(id).trim().is_empty() {
        return Err(QueryBundleError::BlankSourceId);
    }
    Ok(crate::program::service::document(id.into(), text))
}
/// Index each module exactly once, rejecting duplicate identities.
///
/// # Errors
///
/// Rejects the first duplicate source id.
pub fn query_module_catalog_try_new(
    sources: impl IntoIterator<Item = QueryModuleSource>,
) -> Result<QueryModuleCatalog, QueryBundleError> {
    let mut indexed = BTreeMap::new();
    for source in sources {
        let id = crate::program::service::document_id(&source).clone();
        if indexed.insert(id.clone(), source).is_some() {
            return Err(QueryBundleError::DuplicateSourceId { id });
        }
    }
    Ok(crate::program::service::pack_catalog(indexed))
}
/// Bind a nonblank root to a validated catalog.
///
/// # Errors
///
/// Rejects blank root text, a blank root id or an id already present in the module catalog.
pub fn with_modules(
    id: QueryView<'_>,
    text: QueryView<'_>,
    catalog: &QueryModuleCatalog,
) -> Result<RyoQlQuery, QueryBundleError> {
    if <&str>::from(text).trim().is_empty() {
        return Err(QueryBundleError::BlankRootText);
    }
    let root = query_module_source_try_new(id, text)?;
    if crate::program::service::indexed(catalog)
        .contains_key(crate::program::service::document_id(&root))
    {
        return Err(QueryBundleError::DuplicateSourceId {
            id: crate::program::service::document_id(&root).clone(),
        });
    }
    Ok(crate::program::service::bundle(root, catalog.clone()))
}
/// Validate a standalone source and assign its canonical root id.
pub(super) fn standalone(text: QueryView<'_>) -> Result<RyoQlQuery, QueryBundleError> {
    if <&str>::from(text).trim().is_empty() {
        return Err(QueryBundleError::BlankQuery);
    }
    with_modules(
        super::constants::STANDALONE_SOURCE.into(),
        text,
        &query_module_catalog_try_new([])?,
    )
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn query_text_text(value: &QueryText) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn step_spelling_text(value: &StepSpelling) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn written_relation_text(value: &WrittenRelation) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn operation_name_text(value: &OperationName) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn argument_name_text(value: &ArgumentName) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn written_literal_text(value: &WrittenLiteral) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn word_text_text(value: &WordText) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn written_name_text(value: &WrittenName) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn written_parameter_text(value: &WrittenParameter) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}
/// Borrow the original spelling.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub fn type_name_text(value: &TypeName) -> QueryView<'_> {
    crate::program::service::spelling(value).into()
}

/// Attach `source_id` to an unlocated syntax refusal so root and fragment readers report
/// identical `SyntaxError::Located` errors.
fn locate_syntax_error(source_id: &QuerySourceId, error: SyntaxError) -> SyntaxError {
    match error {
        SyntaxError::Unreadable { span, message } => SyntaxError::Located {
            origin: QueryOrigin {
                source_id: source_id.clone(),
                span,
                trace: Vec::new().into(),
            },
            message,
        },
        SyntaxError::Located { .. } => error,
    }
}

impl<E: SyntaxEnv> Syntax for SyntaxService<E> {
    ///
    /// # Errors
    ///
    /// Returns a syntax refusal with the byte range that failed to parse.
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::SyntaxRead));
        let reader = crate::program_text::service::ProgramReader::new(&self.instruments);
        let result = (|input: &mut LocatingSlice<&str>| reader.program(input))
            .parse(LocatingSlice::new(<&str>::from(text)))
            .map_err(|error| crate::program_text::service::unreadable(&error))
            .and_then(|program| reader.desugar_program(program));
        self.instruments.leave(start, &[]);
        result
    }

    ///
    /// # Errors
    ///
    /// Identifies the first unreadable root or fragment by its original source id and byte offset.
    fn read_bundle(&self, bundle: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError> {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::SyntaxBundle));
        let result = (|| {
            let root = self.read_root(bundle)?;
            let mut fragments = BTreeMap::new();
            for source in sources(modules(bundle)) {
                let fragment = self.read_fragment(source.id, source.text)?;
                let _previous_fragment = fragments.insert(source.id.clone(), fragment);
            }
            Ok(ParsedQueryBundle { root, fragments })
        })();
        self.instruments.leave(start, &[]);
        result
    }

    ///
    /// # Errors
    ///
    /// Returns the fragment id and the byte offset of the parser failure.
    fn read_fragment(
        &self,
        source_id: &QuerySourceId,
        text: QueryView<'_>,
    ) -> Result<FragmentProgram, SyntaxError> {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::SyntaxFragment));
        let result = (|cursor: &mut LocatingSlice<&str>| {
            crate::program_text::service::ProgramReader::new(&self.instruments)
                .fragment_program(cursor)
        })
        .parse(LocatingSlice::new(<&str>::from(text)))
        .map_err(|error| crate::program_text::service::unreadable(&error))
        .and_then(crate::program_text::service::desugar_fragment)
        .map_err(|error| locate_syntax_error(source_id, error));
        self.instruments.leave(start, &[]);
        result
    }

    ///
    /// # Errors
    ///
    /// Returns a located syntax refusal in the named root.
    fn read_root(&self, bundle: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError> {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::SyntaxRoot));
        let result = self
            .read(root(bundle))
            .map_err(|error| locate_syntax_error(root_id(bundle), error));
        self.instruments.leave(start, &[]);
        result
    }
}

use crate::query_tokens::types::OwnedSpelling;

impl std::fmt::Display for StepSpelling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.as_ref().0)
    }
}

/// Standard owned-string conversions for this concept's nominal spellings.
macro_rules! owned_strings {
    ($($name:ty),+ $(,)?) => {$(
        impl From<String> for $name {
            fn from(value: String) -> Self { Self::from(OwnedSpelling(value.into_boxed_str())) }
        }
        impl From<$name> for String {
            fn from(value: $name) -> Self { OwnedSpelling::from(value).0.into_string() }
        }
    )+};
}
owned_strings!(
    QueryText,
    StepSpelling,
    WrittenRelation,
    OperationName,
    ArgumentName,
    WrittenLiteral,
    WordText,
    WrittenName,
    WrittenParameter,
    TypeName
);

// ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor pinned in SDK API
impl TryFrom<QueryView<'_>> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(value: QueryView<'_>) -> Result<Self, Self::Error> {
        standalone(value)
    }
}
// ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor pinned in SDK API
impl TryFrom<QueryText> for RyoQlQuery {
    type Error = QueryBundleError;
    fn try_from(value: QueryText) -> Result<Self, Self::Error> {
        standalone(crate::program::service::spelling(&value).into())
    }
}
