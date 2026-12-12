//! Ordinary and keyed captures for the same private Python reference item.
use super::{
    contract::{Cell, decode_columns, dfs_order_map, remap_nodes},
    relations::catalog_fixtures,
    table_fill::ColumnSink,
};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, Cells as _, CellsService, ColumnNumber,
    Demand, FactAnswer, FieldRequest, FileId, FileTree, FillExtent, LanguageConnection,
    LanguageNaming, NoteRequest, Position, Relation, SourcePath, Symbols, VisitRequest,
    WalkRequest, WordRequest,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite, rows::RowProvider,
};
use std::path::Path;

/// Restored source and optional DFS occurrence requested by the keyed fixture.
struct Input {
    /// Production provider composed with the scoped recorder.
    linked: LanguageConnection,
    /// Digest-checked provider source.
    bytes: Vec<u8>,
    /// Recorded DFS occurrence supplied to a keyed demand.
    occurrence: Option<u32>,
}

/// The regular and keyed demands enter distinct production functions.
struct Reference<const KEYED: bool>;

impl<const KEYED: bool> ReplayCase<RecordingKit> for Reference<KEYED> {
    const OPERATION: OperationId = if KEYED {
        OperationId::new("fill.reference.key")
    } else {
        OperationId::new("fill.reference")
    };
    type Prepared = Input;
    type Expected = Vec<Vec<Cell>>;
    type Output<'a> = Result<Vec<Vec<Cell>>, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Input, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")?
            != include_bytes!("../fixtures/relations/reference/expected.rs")
        {
            return Err(ReplayError::new(
                "compiled Python row oracle differs from the captured expected.rs",
            ));
        }
        let occurrence = if KEYED {
            let text = std::str::from_utf8(capture.file("occurrence.txt")?)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            Some(
                text.trim()
                    .parse::<u32>()
                    .map_err(|err| ReplayError::new(err.to_string()))?,
            )
        } else {
            None
        };
        let mut expected = catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == Relation::Reference)
            .ok_or_else(|| ReplayError::new("missing reference fixture"))?
            .expected
            .rows;
        if let Some(occurrence) = occurrence {
            expected.retain(|row| row.first() == Some(&Cell::Node(occurrence)));
            if expected.is_empty() {
                return Err(ReplayError::new(
                    "the recorded key must select a known occurrence",
                ));
            }
        }
        let linked =
            ryo_python::linked(kit.component()).map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: Input {
                linked,
                bytes: capture.file("input.py")?.to_vec(),
                occurrence,
            },
            expected,
        })
    }

    fn run(state: &mut Input) -> Self::Output<'_> {
        read_fill(
            &state.linked,
            Relation::Reference,
            "reference/input.py",
            &state.bytes,
            state.occurrence,
        )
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

/// Invoke one public fill port with a regular demand or a specific reference occurrence.
fn read_fill(
    linked: &LanguageConnection,
    relation: Relation,
    shown: &str,
    bytes: &[u8],
    occurrence: Option<u32>,
) -> Result<Vec<Vec<Cell>>, ReplayError> {
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let file_id = FileId::from(0_u32);
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(shown),
            file: file_id,
            source: ByteSlice::from(bytes),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut output = Err(ReplayError::new(
        "provider did not lend the relation fixture",
    ));
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _| {
            let dfs = dfs_order_map(file.tree);
            let demand = if let Some(key) = occurrence {
                let Some(position) = dfs
                    .iter()
                    .position(|&node| node == key)
                    .and_then(|position| u32::try_from(position).ok())
                else {
                    return;
                };
                Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key: CellWord::from(u64::from(
                        CellsService.node_id(file_id, Position::from(position)),
                    )),
                }
            } else {
                super::conformance::all_columns_demand(relation)
            };
            let mut sink = ColumnSink::default();
            let answer = file
                .facts
                .fill(relation, &demand, file.fact_words, &mut sink);
            if !matches!(answer, FactAnswer::Answered(FillExtent::Asked)) {
                output = Err(ReplayError::new(format!(
                    "unexpected relation answer: {answer:?}"
                )));
                return;
            }
            let kinds = CatalogService.kinds(relation);
            let words = ryo_language::share(file.fact_words);
            let decoded =
                decode_columns(&sink, kinds, &words, bytes, shown, walk.unknown_reasons());
            let mut rows = if relation == Relation::AnnotationEvaluation {
                decoded
            } else {
                remap_nodes(decoded, &dfs)
            };
            super::conformance::normalize_rows(relation, &mut rows);
            output = Ok(rows);
        })
        .map_err(|err| ReplayError::new(format!("relation walk failed: {err:?}")))?;
    output
}

/// Compose the real provider and use its conformance row decoder for one requested relation.
struct Provider;
impl RowProvider for Provider {
    type Selection = Relation;
    type Port = LanguageConnection;
    type Cell = Cell;
    fn open(kit: ComponentKit) -> Result<Self::Port, ReplayError> {
        ryo_python::linked(kit).map_err(|error| ReplayError::new(error.to_string()))
    }
    fn expected(selection: Relation, file: Option<&str>) -> Result<Vec<Vec<Cell>>, ReplayError> {
        let mut rows = catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == selection)
            .map(|fixture| fixture.expected.rows)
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
        super::conformance::normalize_rows(selection, &mut rows);
        Ok(rows)
    }
    fn read(
        port: &LanguageConnection,
        selection: Relation,
        shown: &str,
        bytes: &[u8],
    ) -> Result<Vec<Vec<Cell>>, ReplayError> {
        read_fill(port, selection, shown, bytes, None)
    }
}

/// Run one selected demand at the actual Python production entry.
pub(super) fn run(root: &str) -> Result<(), ReplayError> {
    let root = Path::new(root).join("tests/fixtures/relations");
    let manifest = root.join("reference/case.toml");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<Reference<false>>(&manifest)?;
    suite.run::<Reference<true>>(&manifest)?;
    ryo_replay::row_cases!(suite, root, Provider, Relation;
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
    suite.finish()
}
