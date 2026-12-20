//! Verified whole and keyed Python fills against the provider conformance row fixtures.
use super::contract::QuietKit;
use super::contract::{TreeRelation, TreeView};
use super::tables_fake::Cell;
use super::tables_fake::ColumnSink;
use super::{contract, relations};
use crate::support::contract::FixtureLanguage;
use crate::support::tables_fake::{self, CheckFile};
use ryo_language::Element;
use ryo_language::FileSummary;
use ryo_language::Offset;
use ryo_language::RenderContext;
use ryo_language::RenderOutcome;
use ryo_language::RenderRequest;
use ryo_replay::rows::ProviderInput;

use ryo_language::CatalogServicePort as _;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::Column;
use ryo_language::ColumnNumber;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::TextBytes;
use ryo_language::UnknownName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_python::settings::{PythonTargetVersion, Settings};
use ryo_replay::rows::{
    CapturedPath, CapturedRows, PathQuery, RowOracle, RowProvider, RowSelection,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError, Suite,
};
use std::io::Stdout;
use std::marker::PhantomData;
use std::path::Path;

/// Exact key column and its independently recorded view of the value.
struct Key<D> {
    /// Fixture key encoder selected before measurement.
    dictionaries: D,
    /// Typed catalog ordinal verified against the selected relation.
    column: ColumnNumber,
    /// Expected DFS node or symbol text.
    value: Cell,
}

/// One recorded demand backed by a separate conformance row oracle.
trait KeyFixture {
    /// Select the item or the nested semantic writer for this request.
    fn component(kit: RecordingKit) -> ComponentKit;
    /// Independent runtime selector.
    const OPERATION: OperationId;
    /// Relation and one of its declared keys.
    const RELATION: Relation;
    /// Catalog column supplied in the key demand.
    const COLUMN: Column;
    /// Digest-checked source file and file name decoded into expected rows.
    const INPUT: &'static str;
    /// Logical file path.
    const SHOWN: &'static str;
    /// Independently recorded key in the capture.
    const KEY_FILE: &'static str;
    /// Compiled typed oracle whose source must match this capture.
    const EXPECTED_SOURCE: &'static [u8];
}

/// Replay a provider's independently selected keyed implementation.
struct KeyFill<K, D, Port>(PhantomData<(K, D, Port)>);

impl<
    K: KeyFixture,
    D: Dictionaries,
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
> ReplayCase<RecordingKit, (Result<LanguageConnection<W, P>, ReplayError>, D)>
    for KeyFill<K, D, LanguageConnection<W, P>>
{
    const OPERATION: OperationId = K::OPERATION;
    type Prepared = (LanguageConnection<W, P>, Vec<u8>, Key<D>);
    type Expected = Vec<Vec<Cell>>;
    type Output<'a> = Result<Vec<Vec<Cell>>, ReplayError>;

    fn prepare(
        capture: &Capture,
        (language, dictionaries): (Result<LanguageConnection<W, P>, ReplayError>, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")? != K::EXPECTED_SOURCE {
            return Err(ReplayError::new(
                "compiled Python row oracle differs from captured expected.rs",
            ));
        }
        let ordinal = ryo_provider_fixtures::catalog(QuietKit)
            .columns(K::RELATION)
            .iter()
            .position(|column| *column == K::COLUMN)
            .ok_or_else(|| ReplayError::new("recorded key is outside this relation"))?;
        let text = std::str::from_utf8(capture.file(K::KEY_FILE)?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .trim_end();
        let value = match ryo_provider_fixtures::catalog(QuietKit)
            .kinds(K::RELATION)
            .get(ordinal)
        {
            Some(CellKind::Node) => Cell::Node(
                text.parse::<u32>()
                    .map_err(|err| ReplayError::new(err.to_string()))?,
            ),
            Some(CellKind::Symbol) => Cell::Name(text.to_owned()),
            _ => return Err(ReplayError::new("unsupported recorded key type")),
        };
        let mut expected = Provider::expected(K::RELATION, Some(K::SHOWN))?;
        expected.retain(|row| row.get(ordinal) == Some(&value));
        if expected.is_empty() {
            return Err(ReplayError::new(
                "this recorded key must select an independently authored row",
            ));
        }
        let key = Key {
            dictionaries,
            column: ColumnNumber::from(
                u32::try_from(ordinal).map_err(|err| ReplayError::new(err.to_string()))?,
            ),
            value,
        };
        Ok(Preparation {
            prepared: (language?, capture.file(K::INPUT)?.to_vec(), key),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.2.read_fill(&state.0, K::RELATION, K::SHOWN, &state.1)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "decoded-rows",
            actual.and_then(|rows| {
                if rows == *expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, got {rows:?}"
                    )))
                }
            }),
        );
    }
}

/// Register the typed key, its independent value, its source and the actual coded oracle.
macro_rules! keyed {
    (@component $kit:ident) => { $kit.lending() };
    (@component $kit:ident, $point:literal) => { $kit.at_point($point) };
    ($suite:ident, $root:ident; $( $case:ident $(at $point:literal)? => ($op:literal, $rel:ident, $col:ident::$field:ident, $folder:literal, $input:literal, $shown:literal, $key_file:literal) ),+ $(,)?) => {
        $(
            struct $case;
            impl KeyFixture for $case {
                fn component(kit: RecordingKit) -> ComponentKit {
                    keyed!(@component kit $(, $point)?)
                }
                const OPERATION: OperationId = OperationId::new($op);
                const RELATION: Relation = Relation::$rel;
                const COLUMN: Column = Column::$rel(ryo_language::$col::$field);
                const INPUT: &'static str = $input;
                const SHOWN: &'static str = $shown;
                const KEY_FILE: &'static str = $key_file;
                const EXPECTED_SOURCE: &'static [u8] = include_bytes!(concat!("../fixtures/relations/", $folder, "/expected.rs"));
            }
            $suite.run_with::<KeyFill<$case,_,_>,_>($root.join($folder).join("case.toml"),|kit| {let kit=$case::component(kit);let dictionaries=ryo_provider_fixtures::dictionaries(kit.clone());(Provider::open(Provider,kit),dictionaries)})?;
        )+
    };
}

/// Borrow the captured source for a walk with named child fields and token words.
fn field_request<'a>(shown: &'a str, bytes: &'a [u8], file_id: FileId) -> VisitRequest<'a> {
    VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(shown),
            file: file_id,
            source: ByteSlice::from(bytes),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    }
}

/// Demand chosen by the replay case before visiting a file.
trait Selection: Sized {
    /// Translate a recorded key to the restored file's numbering.
    fn demand(
        &self,
        relation: Relation,
        file_id: FileId,
        dfs: &[u32],
        words: &mut Dictionary,
    ) -> Result<Demand, ReplayError>;
    /// Decode native syntax children or invoke one public fill port with the requested demand.
    fn read_fill(
        &self,
        linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
        relation: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        let walk = linked.as_ref().walk.as_ref();
        let mut reader = walk.open();
        let mut symbols = Symbols::default();
        let file_id = FileId::from(0_u32);
        let visit = field_request(shown, bytes, file_id);
        let vocabulary = (relation == Relation::SyntaxChild).then(|| walk.vocabulary());
        let mut output = Err(ReplayError::new(
            "provider did not lend the relation fixture",
        ));
        tables_fake::check_file(
            &mut reader,
            visit,
            &mut symbols,
            ReplayRows {
                output: &mut output,
                file_id,
                shown,
                bytes,
                relation,
                selection: self,
                unknowns: walk.unknown_reasons(),
                vocabulary,
            },
        )
        .map_err(|err| ReplayError::new(format!("relation walk failed: {err:?}")))?;
        output
    }
}
/// Read every projected row.
struct Whole;
impl Selection for Whole {
    fn demand(
        &self,
        relation: Relation,
        _file_id: FileId,
        _dfs: &[u32],
        _words: &mut Dictionary,
    ) -> Result<Demand, ReplayError> {
        Ok(super::conformance::all_columns_demand(relation))
    }
}
impl<D: Dictionaries> Selection for Key<D> {
    fn demand(
        &self,
        _relation: Relation,
        file_id: FileId,
        dfs: &[u32],
        words: &mut Dictionary,
    ) -> Result<Demand, ReplayError> {
        let value = match &self.value {
            Cell::Node(node) => {
                let Some(position) = dfs
                    .iter()
                    .position(|place| place == node)
                    .and_then(|position| u32::try_from(position).ok())
                else {
                    return Err(ReplayError::new(
                        "recorded key lies outside the restored syntax tree",
                    ));
                };
                u64::from(
                    ryo_provider_fixtures::cells(QuietKit)
                        .node_id(file_id, Position::from(position)),
                )
            }
            Cell::Name(text) => u64::from(u32::from(
                self.dictionaries
                    .intern(words, TextBytes::from(text.as_bytes())),
            )),
            Cell::Unlocated
            | Cell::Unknown(_)
            | Cell::File(_)
            | Cell::Span(..)
            | Cell::Number(_)
            | Cell::Flag(_) => {
                return Err(ReplayError::new("unsupported decoded key"));
            }
        };
        Ok(Demand::Key {
            column: self.column,
            key: CellWord::from(value),
        })
    }
}
/// Compose the real provider and use its conformance row decoder for one requested relation.
#[derive(Default)]
pub(crate) struct Provider;
impl Provider {
    /// Bind this replay selection to the supplied recorder.
    pub(crate) fn open(
        _selection: Self,
        kit: ComponentKit,
    ) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, ReplayError>
    {
        FixtureLanguage::linked(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
}
impl RowOracle for Provider {
    type Selection = Relation;
    type Cell = Cell;

    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if (selection, file) == (Relation::FormatParse, Some("percent/malformed.py")) {
            let mut rows = relations::percent_error_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::FormatField, Some("percent/fields.py")) {
            let mut rows = relations::percent_fields_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::ConstantKey, Some("number_keys/input.py")) {
            let mut rows = relations::number_keys_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::FunctionTerminal, Some("terminal_branch/input.py")) {
            let mut rows = relations::terminal_branch_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::StaticCall, Some("callee_category/input.py")) {
            let mut rows = relations::callee_category_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::FormatSpecification, Some("format_specs/input.py")) {
            let mut rows = relations::format_specs_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::BindingRead, Some("mutations/input.py")) {
            let mut rows = relations::mutations_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        if (selection, file) == (Relation::SyntaxError, Some("semantic_diagnostics/input.py")) {
            let mut rows = relations::semantic_diagnostics_expected().rows;
            tables_fake::normalize_rows(selection, &mut rows);
            return Ok(rows);
        }
        let mut rows = relations::catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .map(|fixture| fixture.expected.reading.rows)
            .ok_or_else(|| ReplayError::new("missing relation oracle"))?;
        if let Some(file) = file {
            if rows
                .iter()
                .any(|row| !row.iter().any(|cell| matches!(cell, Cell::File(_))))
            {
                return Err(ReplayError::new(
                    "a grouped reference row is missing its fixture file",
                ));
            }
            rows.retain(|row| {
                row.iter()
                    .any(|cell| matches!(cell, Cell::File(path) if path == file))
            });
        }
        tables_fake::normalize_rows(selection, &mut rows);
        Ok(rows)
    }
}
impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowProvider<LanguageConnection<W, P>> for Provider
{
    fn read(
        port: &LanguageConnection<W, P>,
        selection: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        Whole.read_fill(port, selection, shown, bytes)
    }
}

/// Provider-owned named relations have a separate dispatch path from the catalog.
#[derive(Clone, Copy, Default)]
enum Named {
    /// The declared `indent-region` extension.
    #[default]
    IndentRegion,
}

impl Named {
    /// Bind this replay selection to the supplied recorder.
    pub(crate) fn open(
        _selection: Self,
        kit: ComponentKit,
    ) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, ReplayError>
    {
        Provider::open(Provider, kit)
    }
}
impl RowOracle for Named {
    type Selection = Self;
    type Cell = Cell;

    fn expected(
        Self::IndentRegion: Self,
        file: Option<&str>,
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if file.is_some() {
            return Err(ReplayError::new("named rows use a single file"));
        }
        Ok(relations::indent_region_expected().rows)
    }
}
impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowProvider<LanguageConnection<W, P>> for Named
{
    fn read(
        port: &LanguageConnection<W, P>,
        Self::IndentRegion: Self,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        super::conformance::read_indent_region_fixture(port, shown, bytes).map_err(ReplayError::new)
    }
}

/// This selector links a specific Python target through the production constructor.
#[derive(Default)]
pub(crate) struct Python37;

impl Python37 {
    /// Bind this replay selection to the supplied recorder.
    pub(crate) fn open(
        _selection: Self,
        kit: ComponentKit,
    ) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, ReplayError>
    {
        let settings = Settings::new(PythonTargetVersion::Py37);
        FixtureLanguage::with(kit, |kit| contract::configured_provider(kit, settings))
            .map_err(|error| ReplayError::new(error.to_string()))
    }
}
impl RowOracle for Python37 {
    type Selection = Relation;
    type Cell = Cell;

    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        if (selection, file) != (Relation::SyntaxError, Some("python37/input.py")) {
            return Err(ReplayError::new("unexpected Python 3.7 diagnostic fixture"));
        }
        Ok(relations::python37_expected().rows)
    }
}
impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowProvider<LanguageConnection<W, P>> for Python37
{
    fn read(
        port: &LanguageConnection<W, P>,
        selection: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        Provider::read(port, selection, shown, bytes)
    }
}

/// Observe the actual parser options through the diagnostic their target controls.
struct ModuleOptions;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for ModuleOptions
{
    type Provider = Python37;
    const OPERATION: OperationId = OperationId::new("ruff.module_options");
    const ENTRY_POINT: Option<&'static str> = Some(
        "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::options::RuffPasses.module_options",
    );
    const SELECTION: Relation = Relation::SyntaxError;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "python37/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/python37/expected.rs");
}

/// Replays parser passes through public relation reads.
fn register_syntax(suite: &mut Suite, root: &Path, diagnostics: &Path) -> Result<(), ReplayError> {
    // These four passes share one diagnostic oracle outside the relation catalog.
    macro_rules! diagnostic {
        ($case:ident,$operation:literal,$point:literal) => {{
            struct $case;
            impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
                ryo_replay::rows::RowSelection<LanguageConnection<W, P>> for $case
            {
                type Provider = Provider;
                const OPERATION: OperationId = OperationId::new($operation);
                const ENTRY_POINT: Option<&'static str> = Some($point);
                const SELECTION: Relation = Relation::SyntaxError;
                const INPUT: &'static str = "diagnostics.txt";
                const SHOWN: &'static str = "semantic_diagnostics/input.py";
                const GROUPED: bool = true;
                const EXPECTED_SOURCE: &'static [u8] =
                    include_bytes!("../fixtures/diagnostics/expected.rs");
            }
            suite.run_with::<ryo_replay::rows::CapturedRows<$case, _>, _>(
                diagnostics.join("case.toml"),
                ryo_replay::rows::bind(Provider::open),
            )?;
        }};
    }
    diagnostic!(
        FutureErrors,
        "ruff.directives",
        "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::future::RuffPasses.directives"
    );
    diagnostic!(
        ScopesErrors,
        "ruff.module_scope",
        "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::scopes::RuffPasses.module_scope"
    );
    diagnostic!(
        DeclarationErrors,
        "ruff.declarations",
        "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::declaration::RuffPasses.declarations"
    );
    diagnostic!(
        AnnotationErrors,
        "ruff.annotations",
        "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::annotation::RuffPasses.annotations"
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        AttributeFields as SyntaxChild at "ryo_python::domain::expression_fields::service::ExpressionFieldWriter.attribute_fields" => ("fields.attribute", "syntax_child", "input.py"),
        ModuleFields as SyntaxChild at "ryo_python::domain::node_fields::service::NodeFieldsService.module_body" => ("fields.module_body", "syntax_child", "input.py"),
        EmbeddedExpression at "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::embedded::RuffPasses.write_round" => ("ruff.write_round", "embedded_expression", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxError at "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::lexical::RuffPasses.complete" => ("ruff.lexical", "syntax_error", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Function at "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::writer::RuffPasses.write_module" => ("ruff.write_module", "function", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SyntaxError at "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::walk::RuffPasses.parse_module" => ("ruff.parse_module", "syntax_error", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "ryo_python::inbound::use_cases::walk::readers::fills::service::comment" => ("walk.comment", "comment", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        EmbeddedExpression at "ryo_python::domain::string_annotations::service::StringAnnotationsService.type_strings" => ("strings.classify", "embedded_expression", "input.py"),
        Comment at "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read" => ("syntax.read", "comment", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "python.worker.reset" => ("worker.reset", "comment", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Comment at "python.walk.syntax" => ("walk.syntax", "comment", "input.py"),
    );
    Ok(())
}

/// Run one selected demand at the actual Python production entry.
pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
    let fixtures = Path::new(manifest_dir).join("tests/fixtures");
    let root = fixtures.join("relations");
    let mut suite = Suite::from_env(std::io::stdout())?;
    ryo_replay::row_cases!(suite, root, Named, Named;
        IndentRegion at "ryo_python::domain::layout_facts::service::LayoutFactsService.indent_regions" => ("layout.indents", "indent_region", "input.py"),
    );
    ryo_replay::row_cases!(suite, root, Named, Named;
        IndentRegion at "ryo_python::domain::indent_region::service::IndentRegionService.fill" => ("named.indent_region", "indent_region", "input.py"),
    );
    suite.run_with::<CapturedRows<FormatFields, _>, _>(
        fixtures.join("format_specs/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedRows<FStringSpecs, _>, _>(
        fixtures.join("format_specs/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    register_manifests(&mut suite)?;
    suite.run_with::<Receiver<_>, _>(
        fixtures.join("render/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedPath<ProjectRole, _>, _>(
        fixtures.join("paths/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    register_grammar(&mut suite, &fixtures)?;
    note_cases(&mut suite, &root)?;
    suite.run_with::<CapturedRows<ModuleOptions, _>, _>(
        fixtures.join("python37/case.toml"),
        ryo_replay::rows::bind(Python37::open),
    )?;
    register_syntax(&mut suite, &root, &fixtures.join("diagnostics"))?;
    register_semantics(&mut suite, &root, &fixtures.join("mutations"))?;
    register_writers(&mut suite, &root)?;
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        SourceLocation => ("fill.source_location", "source_location", "input.py"),
        TokenLink => ("fill.token_link", "token_link", "input.py"),
        Reference => ("fill.reference", "reference", "input.py"),
        Annotates => ("fill.annotates", "annotates", "input.py"),
        AnnotationEvaluation => ("fill.annotation_evaluation", "annotation_evaluation", "input.py"),
        Assigns => ("fill.assigns", "assigns", "input.py"),
        BindingEvent => ("fill.binding_event", "binding_event", "input.py"),
        BindingReadAiterPy as BindingRead => ("fill.binding_read.aiter.py", "binding_read", "input.aiter.py", "binding_read/aiter.py"),
        BindingReadPy as BindingRead => ("fill.binding_read.py", "binding_read", "input.py"),
        BindingResolutionC2Py as BindingResolution => ("fill.binding_resolution.c2.py", "binding_resolution", "input.c2.py", "binding_resolution/c2.py"),
        BindingResolutionC3ConditionalDeletePy as BindingResolution => ("fill.binding_resolution.c3-conditional-delete.py", "binding_resolution", "input.c3-conditional-delete.py", "binding_resolution/c3-conditional-delete.py"),
        BindingResolutionC3DeletePy as BindingResolution => ("fill.binding_resolution.c3-delete.py", "binding_resolution", "input.c3-delete.py", "binding_resolution/c3-delete.py"),
        BindingResolutionC3RoutedPy as BindingResolution => ("fill.binding_resolution.c3-routed.py", "binding_resolution", "input.c3-routed.py", "binding_resolution/c3-routed.py"),
        BindingResolutionC3Py as BindingResolution => ("fill.binding_resolution.c3.py", "binding_resolution", "input.c3.py", "binding_resolution/c3.py"),
        BindingResolutionC5MethodPy as BindingResolution => ("fill.binding_resolution.c5-method.py", "binding_resolution", "input.c5-method.py", "binding_resolution/c5-method.py"),
        BindingResolutionC5OutsidePy as BindingResolution => ("fill.binding_resolution.c5-outside.py", "binding_resolution", "input.c5-outside.py", "binding_resolution/c5-outside.py"),
        BindingResolutionC6Py as BindingResolution => ("fill.binding_resolution.c6.py", "binding_resolution", "input.c6.py", "binding_resolution/c6.py"),
        BindingResolutionC8Py as BindingResolution => ("fill.binding_resolution.c8.py", "binding_resolution", "input.c8.py", "binding_resolution/c8.py"),
        BindingResolutionC9Py as BindingResolution => ("fill.binding_resolution.c9.py", "binding_resolution", "input.c9.py", "binding_resolution/c9.py"),
        BindingResolutionPy as BindingResolution => ("fill.binding_resolution.py", "binding_resolution", "input.py"),
        BindingShadowDistinctPy as BindingShadow => ("fill.binding_shadow.distinct.py", "binding_shadow", "input.distinct.py", "binding_shadow/distinct.py"),
        BindingShadowPy as BindingShadow => ("fill.binding_shadow.py", "binding_shadow", "input.py"),
        BindingUseBuiltinPy as BindingUse => ("fill.binding_use.builtin.py", "binding_use", "input.builtin.py", "binding_use/builtin.py"),
        BindingUsePy as BindingUse => ("fill.binding_use.py", "binding_use", "input.py"),
        BytesLiteral => ("fill.bytes_literal", "bytes_literal", "input.py"),
        CallArgument => ("fill.call_argument", "call_argument", "input.py"),
        Comment => ("fill.comment", "comment", "input.py"),
        CompilerFeatureDisabledPy as CompilerFeature => ("fill.compiler_feature.disabled.py", "compiler_feature", "input.disabled.py", "compiler_feature/disabled.py"),
        CompilerFeaturePy as CompilerFeature => ("fill.compiler_feature.py", "compiler_feature", "input.py"),
        ConstantKey => ("fill.constant_key", "constant_key", "input.py"),
        Decorates => ("fill.decorates", "decorates", "input.py"),
        Defines => ("fill.defines", "defines", "input.py"),
        EmbeddedExpression => ("fill.embedded_expression", "embedded_expression", "input.py"),
        ExpressionShape => ("fill.expression_shape", "expression_shape", "input.py"),
        ExpressionType => ("fill.expression_type", "expression_type", "input.py"),
        Function => ("fill.function", "function", "input.py"),
        FunctionTerminal => ("fill.function_terminal", "function_terminal", "input.py"),
        Identifier => ("fill.identifier", "identifier", "input.py"),
        ImplicitSymbol => ("fill.implicit_symbol", "implicit_symbol", "input.py"),
        Inherits => ("fill.inherits", "inherits", "input.py"),
        InterpolatedStringLiteral => ("fill.interpolated_string_literal", "interpolated_string_literal", "input.py"),
        LanguageTarget => ("fill.language_target", "language_target", "input.py"),
        LiteralProperties => ("fill.literal_properties", "literal_properties", "input.py"),
        LookupScopeClassPy as LookupScope => ("fill.lookup_scope.class.py", "lookup_scope", "input.class.py", "lookup_scope/class.py"),
        LookupScopeComprehensionPy as LookupScope => ("fill.lookup_scope.comprehension.py", "lookup_scope", "input.comprehension.py", "lookup_scope/comprehension.py"),
        LookupScopeGlobalPy as LookupScope => ("fill.lookup_scope.global.py", "lookup_scope", "input.global.py", "lookup_scope/global.py"),
        LookupScopeNestedGlobalPy as LookupScope => ("fill.lookup_scope.nested-global.py", "lookup_scope", "input.nested-global.py", "lookup_scope/nested-global.py"),
        LookupScopePy as LookupScope => ("fill.lookup_scope.py", "lookup_scope", "input.py"),
        LookupScopeTypeParameterPy as LookupScope => ("fill.lookup_scope.type-parameter.py", "lookup_scope", "input.type-parameter.py", "lookup_scope/type-parameter.py"),
        NumericLiteral => ("fill.numeric_literal", "numeric_literal", "input.py"),
        Parameter => ("fill.parameter", "parameter", "input.py"),
        QualifiedName => ("fill.qualified_name", "qualified_name", "input.py"),
        Resolves => ("fill.resolves", "resolves", "input.py"),
        Scope => ("fill.scope", "scope", "input.py"),
        StandardLibraryImport => ("fill.standard_library_import", "standard_library_import", "input.py"),
        StaticCall => ("fill.static_call", "static_call", "input.py"),
        StaticImport => ("fill.static_import", "static_import", "input.py"),
        StringLiteral => ("fill.string_literal", "string_literal", "input.py"),
        SyntaxError => ("fill.syntax_error", "syntax_error", "input.py"),
    );
    register_keyed(&mut suite, &root)?;
    suite.finish()
}

/// Register the key selectors at item and semantic writer boundaries.
fn register_keyed(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    keyed!(suite, root;
        BindingReadName => ("fill.binding_read.key", BindingRead, BindingReadColumn::Name, "binding_read", "input.py", "binding_read/input.py", "key.name.txt"),
        BindingReadNameRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_read_rows_of" => ("keyed.binding_read", BindingRead, BindingReadColumn::Name, "binding_read", "input.py", "binding_read/input.py", "key.name.txt"),
        BindingShadowBinding => ("fill.binding_shadow.key", BindingShadow, BindingShadowColumn::Binding, "binding_shadow", "input.py", "binding_shadow/input.py", "key.binding.txt"),
        BindingShadowBindingRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_shadow_rows_of" => ("keyed.binding_shadow", BindingShadow, BindingShadowColumn::Binding, "binding_shadow", "input.py", "binding_shadow/input.py", "key.binding.txt"),
        ConstantKeyId => ("fill.constant_key.key", ConstantKey, ConstantKeyColumn::Id, "constant_key", "input.py", "constant_key/input.py", "key.id.txt"),
        ExpressionShapeId => ("fill.expression_shape.key", ExpressionShape, ExpressionShapeColumn::Id, "expression_shape", "input.py", "expression_shape/input.py", "key.id.txt"),
        ExpressionTypeId => ("fill.expression_type.key", ExpressionType, ExpressionTypeColumn::Id, "expression_type", "input.py", "expression_type/input.py", "key.id.txt"),
        FunctionId => ("fill.function.key", Function, FunctionColumn::Id, "function", "input.py", "function/input.py", "key.id.txt"),
        InheritsOccurrence => ("fill.inherits.key", Inherits, InheritsColumn::Occurrence, "inherits", "input.py", "inherits/input.py", "key.occurrence.txt"),
        LookupScopeReference => ("fill.lookup_scope.key", LookupScope, LookupScopeColumn::Reference, "lookup_scope", "input.comprehension.py", "lookup_scope/comprehension.py", "key.reference.txt"),
        LookupScopeReferenceRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.lookup_scope_rows_of" => ("keyed.lookup_scope", LookupScope, LookupScopeColumn::Reference, "lookup_scope", "input.comprehension.py", "lookup_scope/comprehension.py", "key.reference.txt"),
        ReferenceOccurrence => ("fill.reference.key", Reference, ReferenceColumn::Occurrence, "reference", "input.py", "reference/input.py", "key.occurrence.txt"),
        ReferenceOccurrenceRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.reference_rows_of" => ("keyed.reference", Reference, ReferenceColumn::Occurrence, "reference", "input.py", "reference/input.py", "key.occurrence.txt"),
        ResolvesOccurrence => ("fill.resolves.key", Resolves, ResolvesColumn::Occurrence, "resolves", "input.py", "resolves/input.py", "key.occurrence.txt"),
        ResolvesOccurrenceRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.resolves_rows_of" => ("keyed.resolves", Resolves, ResolvesColumn::Occurrence, "resolves", "input.py", "resolves/input.py", "key.occurrence.txt"),
        ScopeChild => ("fill.scope.key", Scope, ScopeColumn::Child, "scope", "input.py", "scope/input.py", "key.child.txt"),
        ScopeChildRows at "ryo_python::domain::keyed_rows::service::KeyedRowsService.scope_rows_of" => ("keyed.scope", Scope, ScopeColumn::Child, "scope", "input.py", "scope/input.py", "key.child.txt"),
        TokenLinkSource => ("fill.token_link.key.source", TokenLink, TokenLinkColumn::Source, "token_link", "input.py", "token_link/input.py", "key.source.txt"),
        TokenLinkTarget => ("fill.token_link.key.target", TokenLink, TokenLinkColumn::Target, "token_link", "input.py", "token_link/input.py", "key.target.txt"),
    );
    Ok(())
}

/// The project reader decides whether an explicit path is source or configuration.
struct ProjectRole;
impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    PathQuery<LanguageConnection<W, P>> for ProjectRole
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("project.primary_role");
    const POINT: &'static str =
        "ryo_python::inbound::use_cases::project::use_case::ProjectContract.primary_role";
    const REFERENCE: &'static str = "primary.txt";
    fn classify(port: &LanguageConnection<W, P>, path: &str) -> &'static str {
        match port
            .as_ref()
            .project
            .as_ref()
            .primary_role(SourcePath::from(path))
        {
            PrimaryFileRole::Configuration => "configuration",
            PrimaryFileRole::Source => "source",
        }
    }
}

/// Register the linked walk encoder and project decoder for one captured note.
fn note_cases(suite: &mut Suite<Stdout>, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::note_read_case!(
        suite,
        root,
        Provider,
        "ryo_python::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.note_in",
        "static_import/input.py",
        "note.bin",
        ryo_provider_fixtures::collect,
        |out| out.partials().is_empty()
            && out.rows().len() == 1
            && out
                .rows()
                .get(&Relation::AnalyzedSource)
                .is_some_and(|rows| rows == &[vec![0_u64]]),
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.py",
        "ryo_python::outbound::notes::adapters::postcard::adapter::NotesPostcardAdapter.write"
    );
    ryo_replay::note_case!(
        suite,
        root,
        Provider,
        "input.py",
        "notes.extract",
        "ryo_python::domain::fact_notes::service::FactNotesService.noted_walk"
    );
    Ok(())
}

/// Register one independently selected run per project manifest item.
fn register_manifests(suite: &mut Suite) -> Result<(), ReplayError> {
    ryo_replay::manifest_cases!(
        suite, Provider, super::conformance::LoadedManifestCase,
        super::conformance::load_replay_manifest, super::conformance::replay_manifest;
        SourceDependency, "source_dependency", "workspace",
            "ryo_python::domain::manifests::service::ManifestsService.links_demand" as "project.links_needed";
        PackageDependency, "package_dependency", "workspace",
            "ryo_python::domain::manifests::service::ManifestsService.links_demand" as "project.links_skipped";
        PackageDependency, "package_dependency", "workspace",
            "ryo_python::domain::dependencies::service::DependencyReader.wirings_in" as "project.wirings_in";
        WorkspaceMember, "workspace_member", "workspace",
            "ryo_python::domain::packages::service::PackageReader.holdings_in" as "project.holdings_in";
        FilePackage, "file_package", "workspace",
            "ryo_python::domain::packages::service::PackageReader.placed_in" as "project.placed_in";
        WorkspaceMember, "workspace_member", "workspace",
            "ryo_python::domain::patterns::service::WorkspaceMatcher.members_of" as "project.members_of";
        AnalyzedSource, "analyzed_source", "workspace",
            "ryo_python::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem.read";
        FilePackage, "file_package", "workspace",
            "ryo_python::domain::manifests::collections::manifests::file_package::item::FilePackageItem.read";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-project",
            "ryo_python::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem.read";
        ModuleIdentity, "given-package", "given-package",
            "ryo_python::domain::module_context::service::InventoryResolver.given" as "module_context.given";
        ModuleIdentity, "module_identity", "workspace",
            "ryo_python::domain::manifests::collections::manifests::module_identity::item::ModuleIdentityItem.read";
        PackageDependency, "package_dependency", "workspace",
            "ryo_python::domain::merging::service::MergingService.merged" as "packages.merge";
        PackageDependency, "package_dependency", "workspace",
            "ryo_python::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem.read";
        ProjectNamespaceMembership, "project_namespace_membership", "workspace",
            "ryo_python::domain::manifests::collections::manifests::project_namespace_membership::item::ProjectNamespaceMembershipItem.read";
        ProjectNamespaceMembership, "project_namespace_membership", "workspace",
            "ryo_python::domain::project_namespace::service::ProjectNamespaceService.memberships" as "project_namespace.memberships";
        SourceDependency, "source_dependency", "workspace",
            "ryo_python::domain::links::service::LinkResolver.linked" as "links.resolve";
        SourceDependency, "source_dependency", "workspace",
            "ryo_python::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem.read";
        WorkspaceMember, "workspace_member", "workspace",
            "ryo_python::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem.read";
        PackageDependency, "pep621-valid", "pep621-valid",
            "python.project.manifest" as "project.manifest.valid";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-project",
            "python.project.manifest" as "project.manifest.invalid";
        PackageDependency, "pep621-valid", "pep621-valid",
            "ryo_python::outbound::manifest_reading::adapters::pep621::adapter::ManifestReadingPep621Adapter.read" as "parser.pep621.valid";
        ManifestDiagnostic, "manifest_diagnostic", "invalid-project",
            "ryo_python::outbound::manifest_reading::adapters::pep621::adapter::ManifestReadingPep621Adapter.read" as "parser.pep621.invalid";
        PackageDependency, "poetry-valid", "poetry-valid",
            "ryo_python::outbound::manifest_reading::adapters::poetry::adapter::ManifestReadingPoetryAdapter.read" as "parser.poetry.valid";
        PackageDependency, "poetry-invalid", "poetry-invalid",
            "ryo_python::outbound::manifest_reading::adapters::poetry::adapter::ManifestReadingPoetryAdapter.read" as "parser.poetry.invalid";
        PackageDependency, "uv-valid", "uv-valid",
            "ryo_python::outbound::manifest_reading::adapters::uv::adapter::ManifestReadingUvAdapter.read" as "parser.uv.valid";
        PackageDependency, "uv-invalid", "uv-invalid",
            "ryo_python::outbound::manifest_reading::adapters::uv::adapter::ManifestReadingUvAdapter.read" as "parser.uv.invalid";
        PackageDependency, "pip-valid", "pip-valid",
            "ryo_python::outbound::manifest_reading::adapters::pip::adapter::ManifestReadingPipAdapter.read" as "parser.pip.valid";
        ManifestDiagnostic, "pip-invalid", "pip-invalid",
            "ryo_python::outbound::manifest_reading::adapters::pip::adapter::ManifestReadingPipAdapter.read" as "parser.pip.invalid";
        PackageDependency, "pipenv-valid", "pipenv-valid",
            "ryo_python::outbound::manifest_reading::adapters::pipenv::adapter::ManifestReadingPipenvAdapter.read" as "parser.pipenv.valid";
        PackageDependency, "pipenv-invalid", "pipenv-invalid",
            "ryo_python::outbound::manifest_reading::adapters::pipenv::adapter::ManifestReadingPipenvAdapter.read" as "parser.pipenv.invalid";
        ModuleIdentity, "module_identity", "workspace",
            "ryo_python::outbound::module_context::adapters::filesystem::adapter::ModuleContextFilesystemAdapter.resolve" as "project.module_context";
    );
    Ok(())
}

/// Resolve a read whose state depends on a later mutation in a repeating region.
struct LoopMutation;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for LoopMutation
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("model.mutations");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::model_reaching::service::MutationBuilder.list_mutations");
    const SELECTION: Relation = Relation::BindingRead;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "mutations/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/mutations/expected.rs");
}

/// Each stage is selected independently through the real fill that consumes it.
fn register_semantics(suite: &mut Suite, root: &Path, mutations: &Path) -> Result<(), ReplayError> {
    suite.run_with::<CapturedRows<LoopMutation, _>, _>(
        mutations.join("case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        Reference at "ryo_python::domain::model_view::service::ModelBuilder.prepare_lexical" => ("model.view", "reference", "input.py"),
        ExpressionShape at "ryo_python::domain::shape_facts::service::ShapeFactsService.shapes" => ("analysis.expression_shape", "expression_shape", "input.py"),
        ConstantKey at "ryo_python::domain::key_facts::service::KeyFactsService.keyed" => ("analysis.constant_key", "constant_key", "input.py"),
        ExpressionType at "ryo_python::domain::type_facts::service::TypeFactsService.resolutions" => ("analysis.expression_type", "expression_type", "input.py"),
        Scope at "ryo_python::domain::model_lexical::service::LexicalBuilder.build" => ("model.lexical", "scope", "input.py"),
        GlobalScope as LookupScope at "ryo_python::domain::model_declarations::service::DeclarationsBuilder.build" => ("model.declarations", "lookup_scope", "input.global.py", "lookup_scope/global.py"),
        Defines at "ryo_python::domain::model_definitions::service::DefinitionsBuilder.build" => ("model.definitions", "defines", "input.py"),
        Resolves at "ryo_python::domain::model_resolution::service::ResolutionBuilder.build" => ("model.resolution", "resolves", "input.py"),
        FrameRead as BindingResolution at "ryo_python::domain::model_frames::service::FrameInterpreter.interpret" => ("model.frames", "binding_resolution", "input.c3-conditional-delete.py", "binding_resolution/c3-conditional-delete.py"),
        FlowRead as BindingRead at "ryo_python::domain::model_flow::service::FlowBuilder.build" => ("model.flow", "binding_read", "input.py"),
        BindingEvent at "ryo_python::domain::model_schedule::service::ModelScheduleService.build" => ("model.schedule", "binding_event", "input.py"),
    );
    Ok(())
}

/// Whole-file row writers selected by their consuming production relations.
fn register_writers(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    ryo_replay::row_cases!(suite, root, Provider, Relation;
        LiteralProperties at "ryo_python::domain::literal_facts::service::LiteralWriter.literal_properties_rows" => ("rows.literal_properties", "literal_properties", "input.py"),
        InterpolatedStringLiteral at "ryo_python::domain::literal_facts::service::LiteralWriter.interpolated_string_literal_rows" => ("rows.interpolated_string_literal", "interpolated_string_literal", "input.py"),
        StringLiteral at "ryo_python::domain::literal_facts::service::LiteralWriter.string_literal_rows" => ("rows.string_literal", "string_literal", "input.py"),
        CallArgument at "ryo_python::domain::name_facts::service::CallArgumentWriter.call_argument_rows" => ("rows.call_argument", "call_argument", "input.py"),
        StandardLibraryImport at "ryo_python::domain::standard_library::service::StandardImportWriter.standard_library_import_rows" => ("rows.standard_library_import", "standard_library_import", "input.py"),
        Identifier at "ryo_python::domain::node::service::IdentifierWriter.identifier_rows" => ("rows.identifier", "identifier", "input.py"),
        NumericLiteral at "ryo_python::domain::numeric_literals::service::NumericLiteralWriter.numeric_literal_rows" => ("rows.numeric_literal", "numeric_literal", "input.py"),
        ConstantKey at "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table" => ("model.prepare_key_table", "constant_key", "input.py"),
        ExpressionShape at "ryo_python::domain::expression_shapes::service::ExpressionShapeWriter.expression_shape_rows" => ("rows.expression_shape", "expression_shape", "input.py"),
        ExpressionType at "ryo_python::domain::expression_types::service::ExpressionTypeWriter.expression_type_rows" => ("rows.expression_type", "expression_type", "input.py"),
        TokenLink at "ryo_python::domain::token_links::service::TokenScanner.scan" => ("tokens.scan", "token_link", "input.py"),
        ProvenanceLabels as QualifiedName at "ryo_python::domain::model_names::service::NameBatch.fixed_words" => ("model.fixed_words", "qualified_name", "input.py"),
        EmbeddedExpression at "ryo_python::domain::semantic_syntax::service::EmbeddedExpressionWriter.embedded_rows" => ("rows.embedded_expression", "embedded_expression", "input.py"),
        InPlaceAnnotation as LiteralExpressionParse at "ryo_python::outbound::literal_expression::adapters::ruff_string_annotation::adapter::LiteralExpressionRuffStringAnnotationAdapter.parse_in_place" => ("literal.annotation", "literal_expression_parse", "input.py"),
        LiteralExpressionParse at "ryo_python::domain::literal_expression_parsing::service::LiteralParseWriter.parse_rows" => ("rows.literal_expression_parse", "literal_expression_parse", "input.py"),
        FormatParse at "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows" => ("rows.format_parse", "format_parse", "input.py"),
        FormatField at "ryo_python::domain::format_syntax::service::PercentWriter.field_rows" => ("rows.format_field", "format_field", "input.py"),
        RawFormatField at "ryo_python::domain::raw_format::service::RawFieldWriter.field_rows" => ("rows.raw_format_field", "raw_format_field", "input.py"),
        BuiltinVersions as ImplicitSymbol at "ryo_python::domain::qualification::service::BuiltinWriter.builtin_rows" => ("rows.builtin_versions", "implicit_symbol", "input.py"),
        BraceSummary as BraceFormatParse at "ryo_python::outbound::brace_format::adapters::ruff_literal_braceformat::adapter::BraceFormatRuffLiteralBraceformatAdapter.parse" => ("brace.adapter", "brace_format_parse", "input.facets.py", "brace_format_parse/facets.py"),
        BraceFields as BraceFormatField at "ryo_python::outbound::brace_format::adapters::ruff_literal_braceformat::service::BraceGrammar.parse" => ("brace.grammar", "brace_format_field", "input.facets.py", "brace_format_field/facets.py"),
        UnknownOrigin as QualifiedName at "ryo_python::domain::unresolved_names::service::OriginSymbols.unknown_path" => ("names.unknown_origin", "qualified_name", "input.py"),
        BytesLiteral at "ryo_python::domain::literal_facts::service::LiteralWriter.bytes_literal_rows" => ("rows.bytes_literal", "bytes_literal", "input.py"),
        BindingEvent at "ryo_python::domain::binding_facts::service::BindingWriter.binding_event_rows" => ("rows.binding_event", "binding_event", "input.py"),
        BindingReadRows as BindingRead at "ryo_python::domain::binding_facts::service::BindingWriter.binding_read_rows" => ("rows.binding_read", "binding_read", "input.py"),
        BindingUseRows as BindingUse at "ryo_python::domain::binding_facts::service::BindingWriter.binding_use_rows" => ("rows.binding_use", "binding_use", "input.py"),
        BindingShadowRows as BindingShadow at "ryo_python::domain::binding_facts::service::BindingWriter.binding_shadow_rows" => ("rows.binding_shadow", "binding_shadow", "input.py"),
        LookupPaths as LookupScope at "ryo_python::domain::lookup_path::service::PathWriter.paths" => ("lookup.paths", "lookup_scope", "input.py"),
        LookupScopeRows as LookupScope at "ryo_python::domain::binding_facts::service::BindingWriter.lookup_scope_rows" => ("rows.lookup_scope", "lookup_scope", "input.py"),
        BindingResolutionRows as BindingResolution at "ryo_python::domain::binding_facts::service::BindingWriter.binding_resolution_rows" => ("rows.binding_resolution", "binding_resolution", "input.py"),
        Scope at "ryo_python::domain::lexical_facts::service::LexicalWriter.scope_rows" => ("rows.scope", "scope", "input.py"),
        Defines at "ryo_python::domain::lexical_facts::service::LexicalWriter.defines_rows" => ("rows.defines", "defines", "input.py"),
        Reference at "ryo_python::domain::lexical_facts::service::LexicalWriter.reference_rows" => ("rows.reference", "reference", "input.py"),
        Resolves at "ryo_python::domain::lexical_facts::service::LexicalWriter.resolves_rows" => ("rows.resolves", "resolves", "input.py"),
        QualifiedName at "ryo_python::domain::lexical_facts::service::LexicalWriter.qualified_name_rows" => ("rows.qualified_name", "qualified_name", "input.py"),
        ImplicitSymbol at "ryo_python::domain::lexical_facts::service::LexicalWriter.implicit_symbol_rows" => ("rows.implicit_symbol", "implicit_symbol", "input.py"),
        AnnotationEvaluation at "ryo_python::domain::annotation_evaluation::service::AnnotationEvaluationService.rows" => ("rows.annotation_evaluation", "annotation_evaluation", "input.py"),
        FunctionTerminal at "ryo_python::domain::terminal_facts::service::TerminalFactsService.rows" => ("rows.function_terminal", "function_terminal", "input.py"),
    );
    Ok(())
}

/// Ordered field ownership observed through real standard format rows.
struct FormatFields;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for FormatFields
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("spec.owned_fields");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::spec_facts::service::SpecFactsService.owned_fields");
    const SELECTION: Relation = Relation::FormatSpecification;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "format_specs/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/format_specs/expected.rs");
}

/// Specification rows for f-string fields.
struct FStringSpecs;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for FStringSpecs
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("rows.fstring_specs");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::standard_format_spec::service::FStringWriter.fstring_rows");
    const SELECTION: Relation = Relation::FormatSpecification;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "format_specs/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/format_specs/expected.rs");
}

/// Check the linked walk's kind and field catalogs and the provider's filename recognition.
fn register_grammar(suite: &mut Suite, fixtures: &Path) -> Result<(), ReplayError> {
    suite.run_with::<CapturedRows<PercentError, _>, _>(
        fixtures.join("percent/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedRows<PercentFields, _>, _>(
        fixtures.join("percent/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedRows<IntegralFloat, _>, _>(
        fixtures.join("number_keys/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedRows<TerminalBranch, _>, _>(
        fixtures.join("terminal_branch/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    suite.run_with::<CapturedRows<CalleeCategory, _>, _>(
        fixtures.join("callee_category/case.toml"),
        ryo_replay::rows::bind(Provider::open),
    )?;
    ryo_replay::vocabulary_case!(
        suite,
        fixtures.join("vocabulary/case.toml"),
        Provider,
        "python",
        "ryo_python::domain::syntax::service::kind_names",
    );
    ryo_replay::vocabulary_case!(fields;
        suite,
        fixtures.join("field_names/case.toml"),
        Provider,
        "python",
        "ryo_python::domain::labels::service::OrderedFields.names",
    );
    ryo_replay::recognition_cases!(
        suite,
        fixtures.join("recognition/case.toml"),
        Provider,
        "ryo_python::domain::language::service::LanguageService.recognizes",
    );
    Ok(())
}

/// A single string through the linked Python percent-format adapter.
struct PercentError;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for PercentError
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("percent.adapter");
    const ENTRY_POINT: Option<&'static str> = Some(
        "ryo_python::outbound::format_syntax::adapters::ruff_literal_cformat::adapter::FormatSyntaxRuffLiteralCformatAdapter.parse",
    );
    const SELECTION: Relation = Relation::FormatParse;
    const INPUT: &'static str = "malformed.txt";
    const SHOWN: &'static str = "percent/malformed.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/percent/expected.rs");
}

/// A single string through the linked Python percent-format grammar.
struct PercentFields;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for PercentFields
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("percent.grammar");
    const ENTRY_POINT: Option<&'static str> = Some(
        "ryo_python::outbound::format_syntax::adapters::ruff_literal_cformat::service::PercentGrammar.parse_percent_string",
    );
    const SELECTION: Relation = Relation::FormatField;
    const INPUT: &'static str = "fields.txt";
    const SHOWN: &'static str = "percent/fields.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/percent/expected.rs");
}

/// One `ConstantKey` request selecting the `number_keys` pass.
struct IntegralFloat;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for IntegralFloat
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("numbers.float_key");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::constant_numbers::service::ConstantNumbersService.float_key");
    const SELECTION: Relation = Relation::ConstantKey;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "number_keys/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] = include_bytes!("../fixtures/number_keys/expected.rs");
}

/// One `FunctionTerminal` request selecting the `terminal_branch` pass.
struct TerminalBranch;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for TerminalBranch
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("terminal.branch");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::terminal_flow::service::TerminalFlowService.branch");
    const SELECTION: Relation = Relation::FunctionTerminal;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "terminal_branch/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] =
        include_bytes!("../fixtures/terminal_branch/expected.rs");
}

/// One `StaticCall` request selecting the `callee_category` pass.
struct CalleeCategory;

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    RowSelection<LanguageConnection<W, P>> for CalleeCategory
{
    type Provider = Provider;
    const OPERATION: OperationId = OperationId::new("nodes.category");
    const ENTRY_POINT: Option<&'static str> =
        Some("ryo_python::domain::node_categories::service::NodeCategoriesService.category");
    const SELECTION: Relation = Relation::StaticCall;
    const INPUT: &'static str = "input.txt";
    const SHOWN: &'static str = "callee_category/input.py";
    const GROUPED: bool = true;
    const EXPECTED_SOURCE: &'static [u8] =
        include_bytes!("../fixtures/callee_category/expected.rs");
}

impl<Owner: ?Sized> Counterexample<Owner> for Cell {
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Self::Node(id) = self {
            *id ^= 1;
        } else {
            *self = Self::Node(0);
        }
        Ok(())
    }
}

/// Verify the selected relation output while the provider lends this file.
struct ReplayRows<'a, S: Selection> {
    /// Decoded rows or the reason for failure.
    output: &'a mut Result<Vec<Vec<Cell>>, ReplayError>,
    /// Observed file id.
    file_id: FileId,
    /// Logical path of this sample.
    shown: &'a str,
    /// Input bytes for this visit.
    bytes: &'a [u8],
    /// Relation selected by this case.
    relation: Relation,
    /// Demand strategy for this fixture.
    selection: &'a S,
    /// Unknown names from the worker vocabulary.
    unknowns: &'a [UnknownName],
    /// Selected grammar names.
    vocabulary: Option<WalkVocabulary>,
}
impl<S: Selection> CheckFile for ReplayRows<'_, S> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            output,
            file_id,
            shown,
            bytes,
            relation,
            selection,
            unknowns,
            vocabulary,
        } = self;
        let dfs = tables_fake::dfs_order_map(file.tree);
        if let Some(vocabulary) = &vocabulary {
            let view = TreeView {
                tree: file.tree,
                words: file.words,
                symbols,
                kinds: &vocabulary.kinds.0,
                fields: &file.fields.0,
                source: bytes,
                shown,
                dfs_map: &dfs,
            };
            let mut rows = contract::project_tree_relation(TreeRelation::SyntaxChild, &view);
            tables_fake::normalize_rows(relation, &mut rows);
            *output = Ok(rows);
            return;
        }
        let demand = match selection.demand(relation, file_id, &dfs, file.fact_words) {
            Ok(demand) => demand,
            Err(error) => {
                *output = Err(error);
                return;
            }
        };
        let mut sink = ColumnSink::default();
        let answer = tables_fake::fill(facts, relation, &demand, file.fact_words, &mut sink);
        let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
        if let Err(error) = ryo_replay::rows::validate_fill(
            relation,
            &answer,
            &FactAnswer::Answered(relations::all_columns_extent(relation)),
            &sink.columns,
            kinds.len(),
        ) {
            *output = Err(error);
            return;
        }
        let words = &*file.fact_words;
        let decoded = tables_fake::reading(&sink.columns, kinds, words, bytes, shown, unknowns);
        let mut rows = if relation == Relation::AnnotationEvaluation {
            decoded
        } else {
            tables_fake::remap_nodes(decoded, &dfs)
        };
        tables_fake::normalize_rows(relation, &mut rows);
        *output = Ok(rows);
    }
}

/// An attribute receiver with nested attribute and subscript operands.
struct Receiver<Port>(PhantomData<Port>);

impl<W: WalkEngineServicePort + 'static, P: LinkedServicePort + 'static>
    ReplayCase<RecordingKit, ProviderInput<Provider, LanguageConnection<W, P>>>
    for Receiver<LanguageConnection<W, P>>
{
    const OPERATION: OperationId = OperationId::new("render.receiver");
    type Prepared = (LanguageConnection<W, P>, Vec<u8>);
    type Expected = String;
    type Output<'a> = Result<String, ReplayError>;

    fn prepare(
        capture: &Capture,
        (kit, open): ProviderInput<Provider, LanguageConnection<W, P>>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let language = open(
            Provider,
            kit.at_point("ryo_python::domain::rendering::service::RenderingService.render"),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: (language, capture.file("input.txt")?.to_vec()),
            expected: String::from_utf8(capture.file("expected.txt.capture")?.to_vec())
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }

    fn run((language, input): &mut Self::Prepared) -> Self::Output<'_> {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("render/input.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(input.as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let context = RenderContext::from("attribute-receiver".to_owned());
        let mut result = Err(ReplayError::new("missing tuple expression"));
        tables_fake::check_file(
            &mut language.as_ref().walk.as_ref().open(),
            request,
            &mut Symbols::default(),
            Rendered {
                result: &mut result,
                context,
            },
        )
        .map_err(|error| ReplayError::new(format!("render walk failed: {error:?}")))?;
        result
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "rendered-text",
            actual.and_then(|text| {
                if &text == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, got {text:?}"
                    )))
                }
            }),
        );
    }
}

/// Verify the selected relation output while the provider lends this file.
struct Rendered<'a> {
    /// Rendered receiver bytes or the observed error.
    result: &'a mut Result<String, ReplayError>,
    /// Rendering mode for the selected receiver.
    context: RenderContext,
}
impl CheckFile for Rendered<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self { result, context } = self;
        // The tuple occupies bytes 9..29, excluding the assignment and newline.
        let count = usize::from(FileSummary::from(file.tree).nodes);
        let Some(node) = (0..count)
            .filter_map(|n| u32::try_from(n).ok())
            .map(Position::from)
            .find(|&position| {
                let span = Element::from((file.tree, position)).span;
                span.start == Offset::from(9_u32) && span.end == Offset::from(29_u32)
            })
        else {
            return;
        };
        *result = match facts.render(
            RenderRequest {
                node,
                context: &context,
            },
            file.fact_words,
        ) {
            Ok(RenderOutcome::Rendered(id)) => {
                String::from_utf8(<&[u8]>::from(TextBytes::from(&file.fact_words[id])).to_vec())
                    .map_err(|error| ReplayError::new(error.to_string()))
            }
            other => Err(ReplayError::new(format!("tuple render returned {other:?}"))),
        };
    }
}
