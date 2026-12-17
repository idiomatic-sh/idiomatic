//! Reading syntax and assembling immutable source bundles.
use super::errors::SyntaxError;
use super::interface::RyoQlSyntaxServicePort;
use crate::ryo_ql_syntax::schema::CatalogSources;

use crate::parse::types::RyoqlPoint;
use crate::program::types::FragmentProgram;
use crate::program::types::ParsedQueryBundle;
use crate::program::types::WrittenProgram;
use crate::program_text::interface::ProgramTextServicePort;
use crate::query_tokens::types::ArgumentName;
use crate::query_tokens::types::OperationName;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;

use crate::query_tokens::types::QueryText;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::TypeName;
use crate::query_tokens::types::WordText;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenName;
use crate::query_tokens::types::WrittenParameter;
use crate::query_tokens::types::WrittenRelation;
use crate::ryo_ql_syntax::schema::RyoQlQuery;
use instrumentation::Instruments;
use instrumentation::PointName;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// Retains the dependencies selected by the caller.
#[derive(Debug)]
pub(super) struct RyoQlSyntaxService<S, C> {
    /// Parse standalone and fragment documents.
    documents: S,
    /// Record calls for the selected instrumentation kit.
    instruments: C,
}
impl<S: ProgramTextServicePort, C: Instruments> RyoQlSyntaxService<S, C> {
    /// Retain the selected dependencies for subsequent requests.
    pub(super) const fn new(documents: S, instruments: C) -> Self {
        Self {
            documents,
            instruments,
        }
    }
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

impl<S: ProgramTextServicePort, C: Instruments> RyoQlSyntaxServicePort
    for RyoQlSyntaxService<S, C>
{
    ///
    /// # Errors
    ///
    /// Returns a syntax refusal with the byte range that failed to parse.
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        let start = self
            .instruments
            .enter(PointName::from(RyoqlPoint::SyntaxRead));
        let result = self.documents.read_program(text);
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
            for source in CatalogSources::from(&bundle.modules) {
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
        let result = self
            .documents
            .read_module(text)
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
            .read((&bundle.root).into())
            .map_err(|error| locate_syntax_error(&bundle.root.id, error));
        self.instruments.leave(start, &[]);
        result
    }
}

impl Display for StepSpelling {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_ref())
    }
}

/// Standard owned-string conversions for this concept's nominal spellings.
macro_rules! owned_strings {
    ($($name:ty),+ $(,)?) => {$(
        impl From<String> for $name {
            fn from(value: String) -> Self { Self(value.into_boxed_str()) }
        }
        impl From<$name> for String {
            fn from(value: $name) -> Self { value.0.into_string() }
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
