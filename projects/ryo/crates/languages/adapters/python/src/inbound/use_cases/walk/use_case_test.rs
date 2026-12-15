//! The `walk` use case's cases: token coverage over every fixture source, kind count, vocabulary naming,
//! file recognition, file numbering, linked walk parity, absent relation refusal, fixed names, linear growth,
//! keyed-fill equivalence, `uses_project`, ordered `render`, and ordered `named` fills.

use super::fixtures::{absent, fixed, flow_incomplete, growth, keys, render_named};
use super::use_case::{PythonWalkScratch, is_identifier};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::labels::interface::Labels as _;
use crate::domain::labels::service::LabelsService;
use crate::domain::model_lexical::service::ModelLexicalService;

use crate::domain::syntax::service::{kind_name, kind_of, kinds};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts::walk as python_walk;
use crate::fixtures::grown::GrownShape;
use crate::fixtures::table_laws::broken_laws;
use crate::fixtures::walking::walked_with;
use crate::outbound::syntax::fixtures::library::fixture_sources;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, Count, FactSource as _, FieldRequest, FileId, KindBits, LanguageNaming, NoteRequest,
    Offset, Relation, SourcePath, TreeRead as _, VisitRequest, WalkError, WalkRequest, WordRequest,
    writer,
};

/// Input variants exercised by the `walk` use case case table.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Source-coverage laws broken across every fixture source.
    Laws,
    /// The injected policy decides which paths the walk recognizes.
    RecognitionPolicy,
    /// Kind count parity against the language's kinds.
    Kinds,
    /// Vocabulary naming parity for kinds, fields, and the linked walk.
    Names,
    /// Walking a file at the given path.
    Path(&'static str),
    /// File numbering propagated to the lent `ParsedFile`.
    Numbered(FileId),
    /// Direct walk parity against `ryo_python::factory::new`.
    Linked,
    /// `uses_project` returns `ProjectUse::Reads`.
    UsesProject,
    /// Ordered `render` requests and unsupported reason 24.
    RenderOrder,
    /// Ordered `named` relation fills with separate words and error isolation.
    OrderedNamed,
    /// Querying an unsupported relation returns `Refused(NotYetRead)`.
    AbsentRelation(Relation),
    /// Fixed names uniqueness and non-emptiness.
    FixedChecked,
    /// Fixed words reuse one cell across files.
    FixedSameCell,
    /// Every fixed word written across fixtures is declared.
    FixedDeclared,
    /// Linear scaling check for one generated shape.
    GrowthShape(GrownShape),
    /// Coverage across all shapes for filled catalog relations.
    GrowthCoverage,
    /// Element sizes at target scale for all shapes.
    GrowthSizes,
    /// Keyed-fill equivalence against whole fill.
    KeyCheck(keys::KeyCheck),
    /// XID identifier classification counterexamples.
    XidIdentifiers,
    /// `source_kind` edge cases (`pkg/.pyi`, `mod.pyi`, `mod.PYI`).
    SourceKindEdgeCases,
    /// `fills_are_complete` leaves deferred lexical and flow models unbuilt.
    NonEagerCompleteness,
    /// Direct and lazy projections share state only after a successful read.
    IndexedViews,
    /// The direct worker delegates each projected demand to its selected reader.
    ProjectedDemands,
    /// `fills_are_complete` is flow-independent while flow-dependent fills report `Partial` under `FlowState::Incomplete`.
    FlowIncompletePartial,
    /// Every declared `SourceWords` column's emitted identifiers appear in Python's token words.
    SourceWordsDeclaredColumns,
}

type Input = Given;
/// Findings formatted one per line; empty when everything matches.
type Value = String;
type Failure = WalkError;

/// The rows of the contract's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_walk_uses_the_selected_recognizer"),
        word: Word::Succeeds,
        input: || Given::RecognitionPolicy,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_walked_table_keeps_the_laws_of_the_node_table"),
        word: Word::Succeeds,
        input: || Given::Laws,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_language_s_kinds"),
        word: Word::Succeeds,
        input: || Given::Kinds,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_walk_names_each_kind_and_each_field_at_its_code"),
        word: Word::Succeeds,
        input: || Given::Names,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_python_file_is_walked"),
        word: Word::Succeeds,
        input: || Given::Path("package/module.py"),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("fills_are_complete_leaves_deferred_semantic_parts_unbuilt"),
        word: Word::Succeeds,
        input: || Given::NonEagerCompleteness,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("indexed_views_share_analysis_and_materialize_once"),
        word: Word::Succeeds,
        input: || Given::IndexedViews,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("projected_demands_and_selected_import_reader"),
        word: Word::Succeeds,
        input: || Given::ProjectedDemands,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "fills_are_complete_is_flow_independent_and_incomplete_flow_reports_partial",
        ),
        word: Word::Succeeds,
        input: || Given::FlowIncompletePartial,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_lent_file_says_the_number_the_run_gave_it"),
        word: Word::Succeeds,
        input: || Given::Numbered(FileId::from(7_u32)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_linked_language_carries_this_walk_for_the_engine"),
        word: Word::Succeeds,
        input: || Given::Linked,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("python_walk_answers_uses_project"),
        word: Word::Succeeds,
        input: || Given::UsesProject,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("render_in_request_order"),
        word: Word::Succeeds,
        input: || Given::RenderOrder,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("ordered_named_results_keep_partial_and_words_separate"),
        word: Word::Succeeds,
        input: || Given::OrderedNamed,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("xid_identifier_predicate_matches_python_rules"),
        word: Word::Succeeds,
        input: || Given::XidIdentifiers,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("source_kind_distinguishes_dotfiles_and_case"),
        word: Word::Succeeds,
        input: || Given::SourceKindEdgeCases,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_relation_the_walk_does_not_read_is_answered_as_not_read"),
        word: Word::Succeeds,
        input: || Given::AbsentRelation(Relation::FilesystemFile),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_fixed_name_is_unique_and_non_empty"),
        word: Word::Succeeds,
        input: || Given::FixedChecked,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("fixed_words_share_one_cell_across_files"),
        word: Word::Succeeds,
        input: || Given::FixedSameCell,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_fixed_word_written_is_declared"),
        word: Word::Succeeds,
        input: || Given::FixedDeclared,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("statements_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::GrowthShape(GrownShape::Statements),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("scopes_in_scopes_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::GrowthShape(GrownShape::Scopes),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("one_long_expression_grows_linearly"),
        word: Word::Succeeds,
        input: || Given::GrowthShape(GrownShape::Expression),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("many_names_in_one_scope_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::GrowthShape(GrownShape::Names),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("refused_statements_grow_linearly"),
        word: Word::Succeeds,
        input: || Given::GrowthShape(GrownShape::Errors),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_filled_relation_is_exercised_across_shapes"),
        word: Word::Succeeds,
        input: || Given::GrowthCoverage,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("every_grown_source_reaches_requested_element_scale"),
        word: Word::Succeeds,
        input: || Given::GrowthSizes,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("binding_read_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::BindingRead)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("binding_shadow_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::BindingShadow)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("constant_key_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::ConstantKey)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("expression_shape_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::ExpressionShape)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("expression_type_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::ExpressionType)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("function_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::Function)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("inherits_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::Inherits)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("lookup_scope_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::LookupScope)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("raw_format_segment_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::RawFormatSegment)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("reference_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::Reference)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("resolves_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::Resolves)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("scope_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::Scope)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("token_link_by_key_matches_whole"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Relation(Relation::TokenLink)),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("undeclared_key_falls_back_to_whole_fill"),
        word: Word::Succeeds,
        input: || Given::KeyCheck(keys::KeyCheck::Undeclared),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("source_words_declared_columns_present_in_token_words"),
        word: Word::Succeeds,
        input: || Given::SourceWordsDeclaredColumns,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_file_that_is_not_python_is_not_walked"),
        word: Word::Refuses,
        input: || Given::Path("notes.txt"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// Visitor collecting token-coverage violations for one walked source.
struct LawChecker<'a> {
    /// Fixture folder name for reporting.
    folder: &'a str,
    /// Total kind count.
    kinds: Count,
    /// Source byte length.
    length: Offset,
    /// Accumulated error lines.
    found: String,
}

use std::fmt::Write as _;

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for LawChecker<'_>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        self.found.clear();
        for law in broken_laws(file.tree, self.kinds, self.length)
            .iter()
            .take(3_usize)
        {
            let _written: std::fmt::Result = writeln!(self.found, "{}: {law}", self.folder);
        }
    }
}

/// The laws the walked table of one source breaks.
fn law_differences<W>(walk: &W, folder: &str, bytes: &[u8]) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        W::Scratch::default(),
    );
    let length = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
    let mut checker = LawChecker {
        folder,
        kinds: W::KIND_COUNT,
        length,
        found: String::new(),
    };
    walked_with(
        walk,
        "input.py",
        bytes,
        &mut table,
        &mut scratch,
        &mut checker,
    )?;
    Ok(checker.found)
}

/// The walk's kind count against the language's kinds.
fn kind_difference<W>(_walk: &W) -> String
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    if W::KIND_COUNT == Count::from(kinds().count()) {
        String::new()
    } else {
        format!(
            "the walk counts {} kinds, the language has {}",
            usize::from(W::KIND_COUNT),
            kinds().count()
        )
    }
}

/// Vocabulary consistency between the walk and the linked language.
fn name_differences<W>(walk: &W) -> String
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    use ryo_language::{AbsenceCause, Coverage, Fillers as _};
    let names = walk.vocabulary();
    let mut found = String::new();
    if names.kinds.0.len() != usize::from(W::KIND_COUNT) || names.kinds.0.is_empty() {
        let _written: std::fmt::Result = writeln!(
            found,
            "{} kinds named, {} counted",
            names.kinds.0.len(),
            usize::from(W::KIND_COUNT)
        );
    }
    for (code, stated) in names.kinds.0.iter().enumerate() {
        let written = kind_name(kind_of(KindBits::from(
            u16::try_from(code).unwrap_or(u16::MAX),
        )));
        if *stated != written {
            let _written: std::fmt::Result = writeln!(
                found,
                "kind {code} is named {}, the table's is {}",
                <&str>::from(*stated),
                <&str>::from(written)
            );
        }
    }
    if names.fields.0.len() != LabelsService.fields().count() || names.fields.0.is_empty() {
        let _written: std::fmt::Result = writeln!(
            found,
            "{} fields named, {} in the language",
            names.fields.0.len(),
            LabelsService.fields().count()
        );
    }
    for field in LabelsService.fields() {
        let code = usize::from(u16::from(LabelsService.field_bits(field)));
        if names.fields.0.get(code) != Some(&LabelsService.field_name(field)) {
            let _written: std::fmt::Result = writeln!(
                found,
                "field {code} is not named {}",
                <&str>::from(LabelsService.field_name(field))
            );
        }
    }
    let linked = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return format!("linked failed: {error}\n"),
    };
    // Only the registered walk has the format reader. The portless filler shares its grammar.
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    let portless = crate::factory::direct_walk(
        crate::fixtures::contracts::spelling(),
        ryo_language::DiagnosticRowsService::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
        &lookups,
        crate::domain::node::service::NodeService,
        crate::factory::lexical_facts(
            crate::fixtures::contracts::spelling(),
            crate::domain::node::service::NodeService,
            &lookups,
        ),
    );
    assert_eq!(portless.vocabulary(), names);
    for relation in [
        Relation::BraceFormatField,
        Relation::BraceFormatParse,
        Relation::FormatField,
        Relation::FormatParse,
        Relation::FormatSpecification,
        Relation::LiteralExpressionParse,
        Relation::RawFormatField,
        Relation::RawFormatSegment,
    ] {
        assert_eq!(
            portless.coverage(relation),
            Coverage::Absent(AbsenceCause::NotYetRead)
        );
        assert_eq!(walk.coverage(relation), Coverage::Answers);
        assert_eq!(linked.walk().coverage(relation), Coverage::Answers);
    }
    if linked.walk().vocabulary() != names {
        found.push_str("the linked walk states other names\n");
    }
    found
}

/// Captures the `FileId` lent during a walk.
struct Numbering(Option<FileId>);

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for Numbering
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        self.0 = Some(file.request.file);
    }
}

/// Verifies `FileId` propagation through `WalkUseCase::walk`.
fn numbered<W>(walk: &W, number: FileId) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let (mut table, mut numbering) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        Numbering(None),
    );
    let mut tree_writer = writer(&mut table, W::KIND_COUNT);
    ryo_language::walk::factory::new(
        walk,
        &mut tree_writer,
        &mut W::Scratch::default(),
        &mut numbering,
    )
    .walk(WalkRequest {
        path: SourcePath::from("module.py"),
        file: number,
        source: ByteSlice::from(b"x = 1\n".as_slice()),
        fields: FieldRequest::Wanted,
    })?;
    Ok(match numbering.0 {
        Some(lent) if lent == number => String::new(),
        lent => format!("the run gave the file {number:?}, the lent file says {lent:?}"),
    })
}

/// Verifies direct walk parity against `ryo_python::factory::new`.
fn linked<W>(walk: &W) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    const SOURCE: &[u8] = b"x = 1\n";
    let request = WalkRequest {
        path: SourcePath::from("module.py"),
        file: FileId::from(3_u32),
        source: ByteSlice::from(SOURCE),
        fields: FieldRequest::Wanted,
    };
    let (mut own, mut numbering) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        Numbering(None),
    );
    let mut tree_writer = writer(&mut own, W::KIND_COUNT);
    ryo_language::walk::factory::new(
        walk,
        &mut tree_writer,
        &mut W::Scratch::default(),
        &mut numbering,
    )
    .walk(request)?;
    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}\n")),
    };
    let engine = connection.walk();
    let mut reader = engine.open();
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = ryo_language::Symbols::default();
    let mut lent_id = None;
    let visit_request = VisitRequest {
        request,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    reader.visit(
        visit_request,
        &mut table,
        &mut symbols,
        &mut |file, _symbols| {
            let _elements: Count = file.tree.element_count();
            lent_id = Some(request.file);
        },
    )?;
    let mut differences = String::new();
    if engine.kind_count() != W::KIND_COUNT {
        let _written: std::fmt::Result = writeln!(
            differences,
            "the linked walk has {} kinds, this walk {}",
            usize::from(engine.kind_count()),
            usize::from(W::KIND_COUNT)
        );
    }
    if lent_id != Some(request.file) {
        let _written: std::fmt::Result = writeln!(
            differences,
            "the linked walk lent the file as {}",
            lent_id.map_or(u32::MAX, u32::from)
        );
    }
    let elements = (table.element_count(), own.element_count());
    if elements.0 != elements.1 || usize::from(elements.0) == 0_usize {
        let _written: std::fmt::Result = writeln!(
            differences,
            "the linked walk wrote {} elements, this walk {}",
            usize::from(elements.0),
            usize::from(elements.1)
        );
    }
    Ok(differences)
}

/// Verifies `fills_are_complete` reports `Complete` on clean Python without building deferred parts.
fn check_non_eager_completeness() -> Result<Value, Failure> {
    use ryo_language::FillCompleteness;

    struct CompletenessProbe<'a, W>(Option<FillCompleteness>, &'a W);

    impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
        for CompletenessProbe<'_, W>
    {
        fn visit<'file>(
            &mut self,
            file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
        ) where
            W: 'file,
        {
            let facts = ryo_language::connection::factory::new(self.1, file.model);
            self.0 = Some(facts.fills_are_complete());
        }
    }

    let walk = python_walk();
    let (mut table, mut scratch) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        PythonWalkScratch::default(),
    );
    let mut probe = CompletenessProbe(None, &walk);
    walked_with(
        &walk,
        "sample.py",
        b"def f(x):\n    y = x + 1\n    return y\n",
        &mut table,
        &mut scratch,
        &mut probe,
    )?;
    let mut issues = Vec::new();
    if probe.0 != Some(FillCompleteness::Complete) {
        issues.push(format!("expected Complete, got {:?}", probe.0));
    }
    if !scratch.file.model.lexical.scope_of.is_empty() {
        issues.push("fills_are_complete eagerly built lexical scopes".to_owned());
    }
    if !scratch.file.model.flow.events.is_empty() || !scratch.file.model.flow.reads.is_empty() {
        issues.push("fills_are_complete eagerly built flow model".to_owned());
    }
    Ok(issues.join("\n"))
}

/// Verifies `TypedWalkReader::visit` path gating under `LanguageNaming::Detected`.
fn check_detected_path(path: &str) -> Result<Value, Failure> {
    let connection = match crate::fixtures::contracts::linked(QuietKit, QuietKit) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let mut reader = connection.walk().open();
    let (mut table, mut symbols) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        ryo_language::Symbols::default(),
    );
    let mut visits = 0_u32;
    reader.visit(
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"x = 1\n".as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut table,
        &mut symbols,
        &mut |_, _| {
            visits += 1_u32;
        },
    )?;
    Ok(if visits == 1_u32 {
        String::new()
    } else {
        format!("visited {visits} times")
    })
}

fn subject(asked: Input) -> Result<Value, Failure> {
    let walk = python_walk();
    match asked {
        Given::RecognitionPolicy => {
            let selected = crate::fixtures::contracts::selected_walk();
            let probe = SourcePath::from("selected.probe");
            let native = SourcePath::from("native.py");
            if walk.recognizes(probe) == ryo_language::Recognition::Declines
                && selected.recognizes(probe) == ryo_language::Recognition::Reads
                && walk.recognizes(native) == ryo_language::Recognition::Reads
                && selected.recognizes(native) == ryo_language::Recognition::Declines
            {
                Ok(String::new())
            } else {
                Ok(String::from("the walk ignored its recognition policy"))
            }
        }
        Given::Linked => linked(&walk),
        Given::Numbered(number) => numbered(&walk, number),
        Given::Laws => fixture_sources()
            .map_err(|_unread| WalkError::Library)?
            .iter()
            .map(|(path, bytes)| law_differences(&walk, path, bytes))
            .collect(),
        Given::Kinds => Ok(kind_difference(&walk)),
        Given::Names => Ok(name_differences(&walk)),
        Given::UsesProject => Ok(render_named::check_uses_project()),
        Given::RenderOrder => render_named::check_render_in_request_order(),
        Given::OrderedNamed => render_named::check_ordered_named_results(),
        Given::AbsentRelation(relation) => absent::check_absent(relation),
        Given::FixedChecked => Ok(fixed::checked(&walk)),
        Given::FixedSameCell => fixed::same_cell(&walk),
        Given::FixedDeclared => fixed::declared(),
        Given::GrowthShape(shape) => growth::check_shape(shape),
        Given::GrowthCoverage => growth::check_coverage(),
        Given::GrowthSizes => growth::check_sizes(),
        Given::KeyCheck(check) => keys::check_keys(check),
        Given::XidIdentifiers => {
            let mut mismatches = Vec::new();
            let valid = [
                "_",
                "x",
                "e\u{0301}",
                "\u{2118}",
                "a\u{00b7}b",
                "a\u{203f}b",
            ];
            let invalid = ["", "1x", "a\u{00b2}", "x\u{2460}", "\u{24b6}", "\u{0345}a"];
            for sample in valid {
                if is_identifier(ryo_language::NameText::from(sample)) != ryo_language::Flag::Raised
                {
                    mismatches.push(format!("expected valid identifier: {sample:?}"));
                }
            }
            for sample in invalid {
                if is_identifier(ryo_language::NameText::from(sample))
                    != ryo_language::Flag::Lowered
                {
                    mismatches.push(format!("expected invalid identifier: {sample:?}"));
                }
            }
            Ok(mismatches.join("\n"))
        }
        Given::SourceKindEdgeCases => {
            use crate::domain::language::types::PythonSourceKind;
            let mut mismatches = Vec::new();
            let cases = [
                ("pkg/mod.pyi", PythonSourceKind::Stub),
                ("pkg/.pyi", PythonSourceKind::Python),
                (".pyi", PythonSourceKind::Python),
                ("pkg/mod.PYI", PythonSourceKind::Python),
                ("pkg/mod.py", PythonSourceKind::Python),
            ];
            for (path, want) in cases {
                let got = PythonSourceKind::from(SourcePath::from(path));
                if got != want {
                    mismatches.push(format!("{path}: got {got:?}, want {want:?}"));
                }
            }
            Ok(mismatches.join("\n"))
        }
        Given::NonEagerCompleteness => check_non_eager_completeness(),
        Given::IndexedViews => indexed_views_share_analysis_and_materialize_once(),
        Given::ProjectedDemands => {
            projected_demands_and_selected_import_reader();
            Ok(String::new())
        }
        Given::FlowIncompletePartial => Ok(flow_incomplete::check_flow_incomplete_partial()),
        Given::SourceWordsDeclaredColumns => {
            check_source_words_declared_columns();
            Ok(String::new())
        }
        Given::Path(path) => check_detected_path(path),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

fn verify_python_declared_columns(
    file: &mut ryo_language::NumberedFile<'_, QuietKit>,
    syms: &ryo_language::Symbols,
    src_bytes: ByteSlice<'_>,
    identifier: ryo_language::IdentifierClassifier,
    columns: &[ryo_language::DeclaredColumn],
) -> usize {
    use ryo_language::{
        Catalog as _, CatalogService, ColumnNumber, ColumnSet, Demand, FactAnswer, NO_SYMBOL,
        NameText, Spelling, SymbolTable as _, SymbolTableService, SymbolText, TextId, TextLookup,
        WordForm,
    };
    use std::collections::HashSet;

    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != NO_SYMBOL
            && let SymbolText::Text(name) = SymbolTableService.text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = CatalogService
            .all()
            .iter()
            .copied()
            .find(|&candidate| CatalogService.name(candidate) == decl.relation)
            .expect("unknown declared relation");
        let col_idx = CatalogService
            .columns(rel)
            .iter()
            .position(|&col| CatalogService.column_name(col) == decl.column)
            .expect("declared column must exist in relation");
        let width = CatalogService.kinds(rel).len();
        let cols: Box<[ColumnNumber]> = (0..width)
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));
        let mut sink = ColumnSink::default();
        let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "declared relation {rel:?} must answer"
        );
        let Some(col_cells) = sink.columns.get(col_idx) else {
            continue;
        };
        for &cell in col_cells {
            let Ok(id_u32) = u32::try_from(u64::from(cell)) else {
                continue;
            };
            let id = TextId::from(id_u32);
            let bytes: &[u8] = ryo_language::TextBytes::from(&file.fact_words[id]).into();
            if ryo_language::Lookup::find(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
                &*file.fact_words,
                ryo_language::TextBytes::from(&file.fact_words[id]),
            ) != TextLookup::Found(id)
            {
                continue;
            }
            let Ok(raw) = core::str::from_utf8(bytes) else {
                continue;
            };
            let spelling = match decl.spelling {
                Spelling::Whole => raw,
                Spelling::LastSegment(sep) => raw.rsplit(char::from(sep)).next().unwrap_or(raw),
            };
            let mut form = [WordForm::NotIdentifier];
            identifier(&[NameText::from(spelling)], &mut form);
            if form[0] == WordForm::Identifier {
                checked_rows += 1;
                assert!(
                    token_words.contains(spelling),
                    "Python SourceWords violation: {rel:?}.{:?} emitted {raw:?} -> {spelling:?}, missing from token_words",
                    decl.column
                );
            }
        }
    }
    checked_rows
}

fn check_source_words_declared_columns() {
    use ryo_language::SourceWords;

    let linked = crate::fixtures::contracts::linked(QuietKit, QuietKit).expect("link python");
    let SourceWords::Declared {
        identifier,
        columns,
    } = linked.walk().source_words()
    else {
        panic!("Python must declare SourceWords::Declared");
    };
    assert!(
        !columns.is_empty(),
        "Python must declare source-word columns"
    );

    let source = concat!(
        "import os\n",
        "import os.path as osp\n",
        "from sys import version as ver\n",
        "from . import helper\n",
        "def dec(fn):\n",
        "    return fn\n",
        "class Base:\n",
        "    pass\n",
        "@dec\n",
        "class Child(Base):\n",
        "    def run(self, param: 'Child') -> 'Base':\n",
        "        x = eval('1')\n",
        "        y = osp.join(os.curdir, ver, helper())\n",
        "        return x or y\n",
    );
    let mut reader = linked.walk().open();
    let (mut tree, mut symbols) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        ryo_language::Symbols::default(),
    );
    let mut checked_rows = 0_usize;
    let src_bytes = ByteSlice::from(source.as_bytes());
    reader
        .visit(
            VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from("contract.py"),
                    file: FileId::from(0_u32),
                    source: src_bytes,
                    fields: FieldRequest::Wanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            },
            &mut tree,
            &mut symbols,
            &mut |mut file, syms| {
                checked_rows +=
                    verify_python_declared_columns(&mut file, syms, src_bytes, identifier, columns);
            },
        )
        .expect("visit contract.py");
    assert!(
        checked_rows > 0_usize,
        "contract test must verify emitted identifier rows"
    );
}

/// Capture every row and reject partial results on the complete source below.
struct ProjectedRows<R>(Vec<R>);

impl<R> ryo_language::Rows<R> for ProjectedRows<R> {
    fn write(&mut self, row: R) {
        self.0.push(row);
    }
    fn partial(&mut self, report: ryo_language::ReportText<'_>, missing: ryo_language::Missing) {
        panic!("unexpected partial projection {report:?} {missing:?}");
    }
    fn partial_at(
        &mut self,
        file: FileId,
        report: ryo_language::ReportText<'_>,
        missing: ryo_language::Missing,
    ) {
        panic!("unexpected partial projection at {file:?} {report:?} {missing:?}");
    }
}

/// Observe a worker's release and project membership for the selected catalog.
struct CatalogProbe<W> {
    writer: W,
    observed:
        std::sync::Arc<std::sync::OnceLock<crate::domain::standard_library::types::TargetVersion>>,
    release: crate::domain::standard_library::types::TargetVersion,
}

impl<W: crate::domain::standard_library::interface::WriteStandardLibrary>
    crate::domain::standard_library::interface::WriteStandardLibrary for CatalogProbe<W>
{
    fn standard_library_import_rows(
        &self,
        syntax: &crate::domain::node::types::SyntaxFile<'_, impl ryo_language::Instruments>,
        target: crate::domain::standard_library::types::TargetVersion,
        names: &mut crate::domain::model::types::TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::StandardLibraryImportRow>,
    ) {
        assert_eq!(self.observed.set(target), Ok(()));
        self.writer
            .standard_library_import_rows(syntax, self.release, names, words, rows);
    }
}

/// Require the legacy unkeyed extent and identical ordered rows in all demand modes.
fn check_projection<R>(
    relation: Relation,
    mut read: impl FnMut(&ryo_language::Demand, &mut ProjectedRows<R>) -> ryo_language::Fill,
) where
    R: std::fmt::Debug + PartialEq,
{
    use ryo_language::{Demand, Fill, FillExtent};
    let key = Demand::Key {
        column: ryo_language::ColumnNumber::from(0_u32),
        key: ryo_language::CellWord::from(0_u64),
    };
    let mut all = ProjectedRows(Vec::new());
    let columns = crate::fixtures::walking::whole_demand(relation);
    assert_eq!(read(&columns, &mut all), Fill::Written(FillExtent::Asked));
    assert!(!all.0.is_empty(), "{relation:?}");
    for (demand, extent) in [
        (&key, FillExtent::Whole),
        (&Demand::Exists, FillExtent::Asked),
    ] {
        let mut rows = ProjectedRows(Vec::new());
        assert_eq!(read(demand, &mut rows), Fill::Written(extent));
        assert_eq!(rows.0, all.0);
    }
}

/// All worker projections write their complete ordered result for an undeclared key.
fn projected_demands_and_selected_import_reader() {
    use crate::domain::model_view::types::{Analysed, Built};
    use crate::domain::node::service::NodeService;
    use crate::domain::relations::collections::relations::standard_library_import::factory;
    use crate::domain::standard_library::types::{PythonMajor, PythonMinor, TargetVersion};

    use ryo_language::{FillItem as _, Fillers as _};
    let source = "import os, tomllib\n# example\n@decorate\ndef f(x: int):\n    name = 'ok'\n    return show(x, 42, b'abc', f'hello {x}')\n";
    let walk = crate::fixtures::contracts::walk_with_nodes(crate::domain::node::factory::new());
    let worker = &walk.ports.direct;
    let mut visits = 0_usize;
    crate::fixtures::syntax_files::with_file(source, &mut |syntax| {
        let mut scratch = PythonWalkScratch::default();
        visits = visits.saturating_add(1);
        let target = TargetVersion {
            major: PythonMajor(3),
            minor: PythonMinor(11),
        };
        let mut file = crate::inbound::use_cases::walk::use_case::DirectFile {
            indentation: &walk.ports.direct.indentation,
            renderer: &walk.ports.renderer,
            indexed: crate::domain::relations::types::PythonFile {
                builder: &walk.ports.builder,
                types: &walk.ports.types,
                syntax: *syntax,
                target,
                model: &mut scratch.file.model,
                built: Built::default(),
                analysed: Analysed::default(),
                buffers: &mut scratch.buffers,
            },
        };
        let Ok(mut words) = crate::fixtures::walking::walk_words(&walk) else {
            panic!("invalid Python vocabulary")
        };
        macro_rules! check {
            ($($method:ident: $relation:ident;)*) => {$(
                check_projection(Relation::$relation, |demand, rows| {
                    worker.$method(&mut file, &mut words, demand, rows)
                });
            )*};
        }
        check! {
            annotates: Annotates;
            assigns: Assigns;
            static_call: StaticCall;
            bytes_literal: BytesLiteral;
            call_argument: CallArgument;
            comment: Comment;
            decorates: Decorates;
            identifier: Identifier;
            interpolated_string_literal: InterpolatedStringLiteral;
            literal_properties: LiteralProperties;
            numeric_literal: NumericLiteral;
            parameter: Parameter;
            standard_library_import: StandardLibraryImport;
            static_import: StaticImport;
            string_literal: StringLiteral;
        }
        let mut ordinary = ProjectedRows(Vec::new());
        let demand = crate::fixtures::walking::whole_demand(Relation::StandardLibraryImport);
        assert_eq!(
            worker.standard_library_import(&mut file, &mut words, &demand, &mut ordinary),
            ryo_language::Fill::Written(ryo_language::FillExtent::Asked)
        );
        check_import_targets(&ordinary.0, &mut words);
        // tomllib joined the standard library in Python 3.11.
        for minor in [11, 10] {
            let observed = std::sync::Arc::new(std::sync::OnceLock::new());
            let probe = CatalogProbe {
                writer: crate::domain::standard_library::service::StandardImportWriter::new(
                    crate::fixtures::contracts::spelling(),
                    NodeService,
                    QuietKit,
                    crate::domain::name_facts::service::CallArgumentWriter::new(
                        crate::fixtures::contracts::spelling(),
                        NodeService,
                        QuietKit,
                    ),
                ),
                observed: std::sync::Arc::clone(&observed),
                release: TargetVersion {
                    major: PythonMajor(3),
                    minor: PythonMinor(minor),
                },
            };
            let selected = factory::new(QuietKit, probe);
            let mut actual = ProjectedRows(Vec::new());
            selected.fill(&mut file.indexed, &mut words, &mut actual);
            assert_eq!(observed.get(), Some(&target));
            if minor == 11 {
                assert_eq!(actual.0, ordinary.0);
            } else {
                assert_eq!(actual.0, ordinary.0[..1]);
            }
        }
    });
    assert_eq!(visits, 1);
}

/// Both imports belong to Python 3.11 in their source order.
fn check_import_targets(
    ordinary: &[ryo_language::StandardLibraryImportRow],
    words: &mut ryo_language::Dictionary,
) {
    use ryo_language::TextBytes;
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let targets = ordinary.iter().map(|row| row.target).collect::<Vec<_>>();
    assert_eq!(
        targets,
        [
            ryo_language::Symbol::from(u32::from(ryo_language::Dictionaries::intern(
                &dictionaries,
                words,
                TextBytes::from(&b"os"[..])
            ))),
            ryo_language::Symbol::from(u32::from(ryo_language::Dictionaries::intern(
                &dictionaries,
                words,
                TextBytes::from(&b"tomllib"[..])
            )))
        ]
    );
}

/// Lazy fills reuse the index and publish progress only when a projection finishes normally.
fn indexed_views_share_analysis_and_materialize_once() -> Result<Value, Failure> {
    use super::use_case::IndexedGuard;
    use crate::domain::model_view::types::PartState;
    use crate::domain::relations::types::PythonWalkFile;
    use crate::types::{PythonSemantics, SemanticProvider};

    struct ProjectionProbe(usize);

    impl<W, N, B, F, L, U, Voc: crate::domain::model_names::interface::NameBatchServicePort>
        ryo_language::ParsedVisitServicePort<W> for ProjectionProbe
    where
        W: for<'f> ryo_language::Fillers<
                Instruments = QuietKit,
                File<'f> = PythonWalkFile<
                    'f,
                    N,
                    B,
                    F,
                    L,
                    QuietKit,
                    <PythonSemantics as SemanticProvider<QuietKit>>::Builder,
                    <PythonSemantics as SemanticProvider<QuietKit>>::Nodes,
                    U,
                    Voc,
                >,
            >,
    {
        fn visit<'file>(
            &mut self,
            file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
        ) where
            W: 'file,
        {
            self.0 = self.0.saturating_add(1);
            assert!(file.model.typed.get().is_none());
            let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut view = IndexedGuard::from(&mut *file.model);
                view.built.flow = PartState::Ready;
                view.analysed.links = PartState::Ready;
                panic!("interrupted projection");
            }));
            let reason = interrupted.expect_err("the projection must unwind");
            assert_eq!(
                reason.downcast_ref::<&str>(),
                Some(&"interrupted projection")
            );
            assert_eq!(file.model.built.flow, PartState::Pending);
            assert_eq!(file.model.analysed.links, PartState::Pending);

            let nodes = {
                let mut view = IndexedGuard::from(&mut *file.model);
                let direct = &mut *view;
                assert_eq!(direct.built.flow, PartState::Pending);
                assert_eq!(direct.analysed.links, PartState::Pending);
                direct.built.flow = PartState::Ready;
                direct.analysed.links = PartState::Ready;
                let root = direct
                    .syntax
                    .nodes
                    .first()
                    .expect("indexed file has a root node");
                std::ptr::from_ref(root).addr()
            };
            let index = file
                .model
                .typed
                .get()
                .expect("the first projection indexed the file");
            assert_eq!(index.nodes.as_ptr().addr(), nodes);
            let next = IndexedGuard::from(&mut *file.model);
            assert_eq!(next.syntax.nodes.as_ptr().addr(), nodes);
            assert_eq!(next.built.flow, PartState::Ready);
            assert_eq!(next.analysed.links, PartState::Ready);
        }
    }

    let mut probe = ProjectionProbe(0);
    walked_with(
        &crate::fixtures::contracts::walk_with_nodes(crate::domain::node::factory::new()),
        "sample.py",
        b"def f(x):\n    return x + 1\n",
        &mut ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        &mut PythonWalkScratch::default(),
        &mut probe,
    )?;
    assert_eq!(probe.0, 1);
    Ok(String::new())
}
