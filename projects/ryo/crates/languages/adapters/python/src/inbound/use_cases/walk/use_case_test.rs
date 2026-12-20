//! The `walk` use case's cases: token coverage over every fixture source, kind count, vocabulary naming,
//! file recognition, file numbering, linked walk parity, absent relation refusal, fixed names, linear growth,
//! keyed-fill equivalence, `uses_project`, ordered `render`, and ordered `named` fills.
use crate::domain::node::interface::NodeServicePort as _;
use crate::fixtures::contract::Receive;
use crate::lib_test::observe::Observe as _;
use crate::settings::Settings;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::fill_item::interface::FillItemServicePort as _;

use super::readers::IndexedGuard;
use super::use_case::Identifier;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_view::types::PythonWalkScratch;
use crate::domain::model_view::types::{Analysed, Built, PartState};
use crate::domain::model_view::types::{PythonFile, PythonWalkState, WalkFileState};

use crate::domain::node::types::{SyntaxFile, WalkedAst, WalkedAstView};
use crate::domain::qualification::types::{PythonMajor, PythonMinor};
use crate::domain::relations::collections::relations::standard_library_import::factory;
use crate::domain::standard_library::interface::{
    StandardImportServicePort, WriteStandardLibraryServicePort,
};

use crate::domain::standard_library::types::TargetVersion;
use crate::domain::syntax::types as syntax_types;
use crate::fixtures::contract::{ColumnSink, QuietKit};

use crate::fixtures::{self as table_laws, SyntaxFixture, contract as walking, contracts};
use crate::inbound::use_cases::walk::fixtures::DirectFile;
use core::cell::OnceCell;
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::AbsenceCause;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::KindBits;
use ryo_language::LookupServicePort as Lookup;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Relation;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TextLookup;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::WorkerFactsServicePort as _;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use ryo_language::{StandardLibraryImport, StandardLibraryImportRow};
use std::collections::HashSet;
use std::fmt::{Debug, Result as FmtResult, Write as _};
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, OnceLock};
use strum::IntoEnumIterator as _;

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
    /// Every declared `SourceWords` column's emitted identifiers appear in Python's token words.
    SourceWordsDeclaredColumns,
    /// Static f-strings with escaped braces never emit bogus `format_specification` rows.
    EscapedBraceFStringFormatSpec,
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
        name: CaseName("escaped_brace_fstring_emits_no_format_specification"),
        word: Word::Succeeds,
        input: || Given::EscapedBraceFStringFormatSpec,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("projected_demands_and_selected_import_reader"),
        word: Word::Succeeds,
        input: || Given::ProjectedDemands,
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

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for LawChecker<'_> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        self.found.clear();
        for law in table_laws::broken_laws(file.tree, self.kinds, self.length)
            .iter()
            .take(3_usize)
        {
            let _written: FmtResult = writeln!(self.found, "{}: {law}", self.folder);
        }
    }
}

/// The laws the walked table of one source breaks.
fn law_differences<W>(walk: &W, folder: &str, bytes: &[u8]) -> Result<String, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
    );
    let length = Offset::from(u32::try_from(bytes.len()).unwrap_or(u32::MAX));
    let mut checker = LawChecker {
        folder,
        kinds: W::KIND_COUNT,
        length,
        found: String::new(),
    };
    walking::walked_with(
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
    if W::KIND_COUNT == Count::from(syntax_types::kinds().count()) {
        String::new()
    } else {
        format!(
            "the walk counts {} kinds, the language has {}",
            usize::from(W::KIND_COUNT),
            syntax_types::kinds().count()
        )
    }
}

/// Vocabulary consistency between the walk and the linked language.
fn name_differences<W>(walk: &W) -> String
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let names = walk.vocabulary();
    let mut found = String::new();
    if names.kinds.0.len() != usize::from(W::KIND_COUNT) || names.kinds.0.is_empty() {
        let _written: FmtResult = writeln!(
            found,
            "{} kinds named, {} counted",
            names.kinds.0.len(),
            usize::from(W::KIND_COUNT)
        );
    }
    for (code, stated) in names.kinds.0.iter().enumerate() {
        let written = syntax_types::kind_name(syntax_types::kind_of(KindBits::from(
            u16::try_from(code).unwrap_or(u16::MAX),
        )));
        if *stated != written {
            let _written: FmtResult = writeln!(
                found,
                "kind {code} is named {}, the table's is {}",
                <&str>::from(*stated),
                <&str>::from(written)
            );
        }
    }
    if names.fields.0.len() != Field::iter().count() || names.fields.0.is_empty() {
        let _written: FmtResult = writeln!(
            found,
            "{} fields named, {} in the language",
            names.fields.0.len(),
            Field::iter().count()
        );
    }
    for field in Field::iter() {
        let code = usize::from(u16::from(FieldCode::from(field)));
        if names.fields.0.get(code) != Some(&NameText::from(field)) {
            let _written: FmtResult = writeln!(
                found,
                "field {code} is not named {}",
                <&str>::from(NameText::from(field))
            );
        }
    }
    let linked = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return format!("linked failed: {error}\n"),
    };
    // Only the registered walk has the format reader. The portless filler shares its grammar.
    let lookups = contracts::model_lookups(contracts::scopes(), QuietKit);
    let portless = contracts::direct_walk(
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        lookups.names.clone(),
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        &lookups,
        contracts::nodes(),
        contracts::lexical_facts(contracts::spelling(), contracts::nodes(), &lookups),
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
        assert_eq!(linked.as_ref().walk.coverage(relation), Coverage::Answers);
    }
    if linked.as_ref().walk.vocabulary() != names {
        found.push_str("the linked walk states other names\n");
    }
    found
}

/// Captures the `FileId` lent during a walk.
struct Numbering(Option<FileId>);

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for Numbering {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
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
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        Numbering(None),
    );
    let tree_writer = TreeRead::writer(&mut table, W::KIND_COUNT);
    W::UseCase::from((
        walk,
        tree_writer,
        &mut walk.parser_scratch(),
        &mut numbering,
    ))
    .walk(WalkRequest {
        path: SourcePath::from("module.py"),
        file: number,
        source: ByteSlice::from(b"x = 1\n".as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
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
        fills: FillDemand::Unwanted,
    };
    let (mut own, mut numbering) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        Numbering(None),
    );
    let tree_writer = TreeRead::writer(&mut own, W::KIND_COUNT);
    W::UseCase::from((
        walk,
        tree_writer,
        &mut walk.parser_scratch(),
        &mut numbering,
    ))
    .walk(request)?;
    let connection = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}\n")),
    };
    let engine = &connection.as_ref().walk;
    let mut reader = engine.open();
    let mut linked_elements = Count::default();
    let mut symbols = Symbols::default();
    let mut lent_id = None;
    let visit_request = VisitRequest {
        request,
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    reader.visit(visit_request, &mut symbols, &mut |file, _symbols| {
        linked_elements = FileSummary::from(file.tree).elements;
        lent_id = Some(request.file);
    })?;
    let mut differences = String::new();
    if engine.kind_count() != W::KIND_COUNT {
        let _written: FmtResult = writeln!(
            differences,
            "the linked walk has {} kinds, this walk {}",
            usize::from(engine.kind_count()),
            usize::from(W::KIND_COUNT)
        );
    }
    if lent_id != Some(request.file) {
        let _written: FmtResult = writeln!(
            differences,
            "the linked walk lent the file as {}",
            lent_id.map_or(u32::MAX, u32::from)
        );
    }
    let elements = (linked_elements, FileSummary::from(own.as_ref()).elements);
    if elements.0 != elements.1 || usize::from(elements.0) == 0_usize {
        let _written: FmtResult = writeln!(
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
    struct CompletenessProbe<'a, W>(Option<FillCompleteness>, &'a W);

    impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for CompletenessProbe<'_, W> {
        fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
        where
            W: 'file,
        {
            let policies = contracts::policies(QuietKit);
            let bound = contracts::bind(&policies, self.1);
            let facts = bound.open(file.model);
            self.0 = Some(facts.fills_are_complete());
        }
    }

    let walk = contracts::walk();
    let (mut table, mut scratch) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        walk.parser_scratch(),
    );
    let mut probe = CompletenessProbe(None, &walk);
    walking::walked_with(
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
    if !scratch.as_mut().file.model.lexical.scope_of.is_empty() {
        issues.push("fills_are_complete eagerly built lexical scopes".to_owned());
    }
    if !scratch.as_mut().file.model.flow.events.is_empty()
        || !scratch.as_mut().file.model.flow.reads.is_empty()
    {
        issues.push("fills_are_complete eagerly built flow model".to_owned());
    }
    Ok(issues.join("\n"))
}

/// Verifies `TypedWalkReader::visit` path gating under `LanguageNaming::Detected`.
fn check_detected_path(path: &str) -> Result<Value, Failure> {
    let connection = match contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    ) {
        Ok(connection) => connection,
        Err(error) => return Ok(format!("linked failed: {error}")),
    };
    let mut reader = connection.as_ref().walk.open();
    let mut symbols = Symbols::default();
    let mut visits = 0_u32;
    reader.visit(
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"x = 1\n".as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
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
    let walk = contracts::walk();
    match asked {
        Given::RecognitionPolicy => {
            let selected = contracts::selected_walk();
            let probe = SourcePath::from("selected.probe");
            let native = SourcePath::from("native.py");
            if walk.recognizes(probe) == Recognition::Declines
                && selected.recognizes(probe) == Recognition::Reads
                && walk.recognizes(native) == Recognition::Reads
                && selected.recognizes(native) == Recognition::Declines
            {
                Ok(String::new())
            } else {
                Ok(String::from("the walk ignored its recognition policy"))
            }
        }
        Given::Linked => linked(&walk),
        Given::Numbered(number) => numbered(&walk, number),
        Given::Laws => crate::outbound::syntax::fixtures::library::fixture_sources()
            .map_err(|_unread| WalkError::Library)?
            .iter()
            .map(|(path, bytes)| law_differences(&walk, path, bytes))
            .collect(),
        Given::Kinds => Ok(kind_difference(&walk)),
        Given::Names => Ok(name_differences(&walk)),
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
                if Identifier::from(NameText::from(sample)).0 != WordForm::Identifier {
                    mismatches.push(format!("expected valid identifier: {sample:?}"));
                }
            }
            for sample in invalid {
                if Identifier::from(NameText::from(sample)).0 != WordForm::NotIdentifier {
                    mismatches.push(format!("expected invalid identifier: {sample:?}"));
                }
            }
            Ok(mismatches.join("\n"))
        }
        Given::SourceKindEdgeCases => {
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
        Given::SourceWordsDeclaredColumns => {
            check_source_words_declared_columns();
            Ok(String::new())
        }
        Given::EscapedBraceFStringFormatSpec => check_escaped_brace_fstring_format_spec(),
        Given::Path(path) => check_detected_path(path),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

fn verify_python_declared_columns<W>(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    syms: &Symbols,
    src_bytes: ByteSlice<'_>,
    walk: &W,
    columns: &[DeclaredColumn],
) -> usize
where
    W: WalkEngineServicePort,
{
    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != Symbol::NO_SYMBOL
            && let SymbolText::Text(name) = contracts::table(QuietKit).text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = ryo_provider_fixtures::catalog(QuietKit)
            .all()
            .iter()
            .copied()
            .find(|&candidate| {
                ryo_provider_fixtures::catalog(QuietKit).name(candidate) == decl.relation
            })
            .expect("unknown declared relation");
        let col_idx = ryo_provider_fixtures::catalog(QuietKit)
            .columns(rel)
            .iter()
            .position(|&col| {
                ryo_provider_fixtures::catalog(QuietKit).column_name(col) == decl.column
            })
            .expect("declared column must exist in relation");
        let width = ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len();
        let cols: Box<[ColumnNumber]> = (0..width)
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));
        let mut sink = ColumnSink::default();
        let answer = contracts::fill(facts, rel, &demand, file.fact_words, &mut sink);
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
            let bytes: &[u8] = TextBytes::from(&file.fact_words[id]).into();
            if Lookup::find(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &*file.fact_words,
                TextBytes::from(&file.fact_words[id]),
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
            walk.classify_source_words(&[NameText::from(spelling)], &mut form);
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
    let linked = contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &contracts::ordinary(QuietKit),
    )
    .expect("link python");
    let SourceWords::Declared { columns } = linked.as_ref().walk.source_words() else {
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
    let mut reader = linked.as_ref().walk.open();
    let mut symbols = Symbols::default();
    let mut checked_rows = 0_usize;
    let src_bytes = ByteSlice::from(source.as_bytes());
    crate::fixtures::contract::visit(
        &mut reader,
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("contract.py"),
                file: FileId::from(0_u32),
                source: src_bytes,
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        },
        &mut symbols,
        &mut DeclaredCheck {
            checked_rows: &mut checked_rows,
            src_bytes,
            walk: linked.as_ref().walk.as_ref(),
            columns,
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

impl<R> Rows<R> for ProjectedRows<R> {
    fn write(&mut self, row: R) {
        self.0.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial projection {report:?} {missing:?}");
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        panic!("unexpected partial projection at {file:?} {report:?} {missing:?}");
    }
}

/// Observe a worker's release and project membership for the selected catalog.
struct CatalogProbe<W> {
    writer: W,
    observed: Arc<OnceLock<TargetVersion>>,
    release: TargetVersion,
}

impl<W: WriteStandardLibraryServicePort> WriteStandardLibraryServicePort for CatalogProbe<W> {
    type Output<'a, O: Rows<StandardLibraryImportRow> + 'a>
        = Observation<'a, W, O>
    where
        Self: 'a;
}
struct Observation<'a, W, O>(&'a CatalogProbe<W>, &'a mut O);
impl<'a, W, O> From<(&'a CatalogProbe<W>, &'a mut O)> for Observation<'a, W, O> {
    fn from((worker, rows): (&'a CatalogProbe<W>, &'a mut O)) -> Self {
        Self(worker, rows)
    }
}
impl<W: WriteStandardLibraryServicePort, O: Rows<StandardLibraryImportRow>>
    StandardImportServicePort for Observation<'_, W, O>
{
    fn standard_library_import_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        target: TargetVersion,
        names: &mut TextBuffer,
        words: &mut Dictionary,
    ) {
        assert_eq!(self.0.observed.set(target), Ok(()));
        W::Output::from((&self.0.writer, &mut *self.1)).standard_library_import_rows(
            syntax,
            self.0.release,
            names,
            words,
        );
    }
}
/// Require the legacy unkeyed extent and identical ordered rows in all demand modes.
fn check_projection<R>(
    relation: Relation,
    mut read: impl FnMut(&Demand, &mut ProjectedRows<R>) -> Fill,
) where
    R: Debug + PartialEq,
{
    let key = Demand::Key {
        column: ColumnNumber::from(0_u32),
        key: CellWord::from(0_u64),
    };
    let mut all = ProjectedRows(Vec::new());
    let columns = walking::whole_demand(relation);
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

/// Compare a worker-selected standard-library policy using the typed file projection.
fn project_imports<B>(
    reader: &B,
    file: &mut PythonFile<'_>,
    words: &mut Dictionary,
) -> ProjectedRows<StandardLibraryImportRow>
where
    B: for<'f> FillBindingServicePort<Relation = StandardLibraryImport, File<'f> = PythonFile<'f>>,
{
    let mut rows = ProjectedRows(Vec::new());
    B::Reader::from((reader, &mut rows, ())).fill(file, words);
    rows
}

/// All worker projections write their complete ordered result for an undeclared key.
fn projected_demands_and_selected_import_reader() {
    let source = "import os, tomllib\n# example\n@decorate\ndef f(x: int):\n    name = 'ok'\n    return show(x, 42, b'abc', f'hello {x}')\n";
    let walk = contracts::indexed();
    let worker = &walk;
    let mut visits = 0_usize;
    crate::fixtures::with_file(source, &mut |syntax| {
        let mut scratch = PythonWalkScratch::default();
        visits = visits.saturating_add(1);
        let target = TargetVersion {
            major: PythonMajor(3),
            minor: PythonMinor(11),
        };
        let mut file = DirectFile {
            indexed: PythonFile {
                syntax: *syntax,
                target,
                model: &mut scratch.file.model,
                built: Built::default(),
                analysed: Analysed::default(),
                buffers: &mut scratch.buffers,
            },
        };
        let Ok(mut words) = walking::walk_words(&walk) else {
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
        let demand = walking::whole_demand(Relation::StandardLibraryImport);
        assert_eq!(
            worker.standard_library_import(&mut file, &mut words, &demand, &mut ordinary),
            Fill::Written(FillExtent::Asked)
        );
        check_import_targets(&ordinary.0, &mut words);
        // tomllib joined the standard library in Python 3.11.
        for minor in [11, 10] {
            let observed = Arc::new(OnceLock::new());
            let probe = CatalogProbe {
                writer: crate::domain::standard_library::factory::new(
                    contracts::spelling(),
                    contracts::nodes(),
                    QuietKit,
                    crate::domain::name_facts::factory::new(
                        contracts::spelling(),
                        contracts::nodes(),
                        QuietKit,
                    ),
                ),
                observed: Arc::clone(&observed),
                release: TargetVersion {
                    major: PythonMajor(3),
                    minor: PythonMinor(minor),
                },
            };
            let selected = factory::new(QuietKit, probe);
            let actual = project_imports(&selected, &mut file.indexed, &mut words);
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
fn check_import_targets(ordinary: &[StandardLibraryImportRow], words: &mut Dictionary) {
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let targets = ordinary.iter().map(|row| row.target).collect::<Vec<_>>();
    assert_eq!(
        targets,
        [
            Symbol::from(u32::from(ryo_language::InternServicePort::intern(
                &dictionaries,
                words,
                TextBytes::from(&b"os"[..])
            ))),
            Symbol::from(u32::from(ryo_language::InternServicePort::intern(
                &dictionaries,
                words,
                TextBytes::from(&b"tomllib"[..])
            )))
        ]
    );
}

/// Lazy fills reuse the index and publish progress only when a projection finishes normally.
fn indexed_views_share_analysis_and_materialize_once() -> Result<String, WalkError> {
    struct ProjectionProbe<'a, W>(usize, &'a W);

    impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for ProjectionProbe<'_, W> {
        fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
        where
            W: 'file,
        {
            self.0 = self.0.saturating_add(1);
            let Ok(mut words) = walking::walk_words(self.1) else {
                panic!("invalid Python vocabulary")
            };
            let mut identifiers = ProjectedRows(Vec::new());
            let mut functions = ProjectedRows(Vec::new());
            assert_eq!(
                self.1.identifier(
                    file.model,
                    &mut words,
                    &walking::whole_demand(Relation::Identifier),
                    &mut identifiers,
                ),
                Fill::Written(FillExtent::Asked)
            );
            assert_eq!(
                self.1.function(
                    file.model,
                    &mut words,
                    &walking::whole_demand(Relation::Function),
                    &mut functions,
                ),
                Fill::Written(FillExtent::Asked)
            );
            assert_ne!(identifiers.0.len(), 0);
            assert_ne!(functions.0.len(), 0);
        }
    }

    let source = "def f(x):\n    return x + 1\n";
    let walk = contracts::walk_with_nodes(contracts::nodes());
    let mut probe = ProjectionProbe(0, &walk);
    walking::walked_with(
        &walk,
        "sample.py",
        source.as_bytes(),
        &mut FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        &mut walk.parser_scratch(),
        &mut probe,
    )?;
    assert_eq!(probe.0, 1);
    check_indexed_guard_lifecycle(source);
    Ok(String::new())
}

/// Verifies static f-strings with escaped braces (`f"{{0:>10}}"`) emit no `format_specification`
/// rows while ordinary brace-format strings (`"{0:>10}"`) still emit their row.
fn check_escaped_brace_fstring_format_spec() -> Result<String, WalkError> {
    struct FormatSpecProbe<'a, W> {
        visits: usize,
        walk: &'a W,
        second_line_start: u32,
    }

    impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for FormatSpecProbe<'_, W> {
        fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
        where
            W: 'file,
        {
            self.visits = self.visits.saturating_add(1);
            let Ok(mut words) = walking::walk_words(self.walk) else {
                panic!("invalid Python vocabulary")
            };
            let mut rows = ProjectedRows(Vec::new());
            let _fill: Fill = self.walk.format_specification(
                file.model,
                &mut words,
                &walking::whole_demand(Relation::FormatSpecification),
                &mut rows,
            );
            assert_eq!(rows.0.len(), 1);
            assert!(
                u32::from(rows.0[0].span.start) >= self.second_line_start,
                "escaped-brace f-string must not emit a format_specification row"
            );
        }
    }

    let first_line = "x = f\"{{0:>10}}\"\n";
    let source = format!("{first_line}y = \"{{0:>10}}\"\n");
    let walk = contracts::walk();
    let mut probe = FormatSpecProbe {
        visits: 0,
        walk: &walk,
        second_line_start: u32::try_from(first_line.len()).unwrap_or(u32::MAX),
    };
    walking::walked_with(
        &walk,
        "escaped.py",
        source.as_bytes(),
        &mut FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        &mut walk.parser_scratch(),
        &mut probe,
    )?;
    assert_eq!(probe.visits, 1);
    Ok(String::new())
}

/// Verifies `IndexedGuard::from_index` rolls back progress on panic, commits on normal drop, and reuses one index.
fn check_indexed_guard_lifecycle(source: &str) {
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = fixture.file();
    let ast = WalkedAst {
        module: Some(parsed.syntax().clone()),
        embedded: Vec::new(),
        node_count: Count::from(file.nodes.len()),
        parents: file.tree.parents.to_vec(),
        ends: file.tree.ends.to_vec(),
        segments: Vec::new(),
        annotations: file.tree.annotations,
        declarations: file.tree.declarations,
        recovered: None,
        completeness: file.completeness,
    };
    let mut scratch = PythonWalkScratch::default();
    let mut state = PythonWalkState {
        file: WalkFileState {
            table: file.table,
            ast: &ast,
            text: file.text,
            file_id: file.file,
            target: TargetVersion::default(),
            model: &mut scratch.file.model,
            built: Built::default(),
            analysed: Analysed::default(),
            buffers: &mut scratch.buffers,
        },
        typed: OnceCell::new(),
    };
    let node_service = contracts::nodes();
    let mut materializations = 0_usize;
    assert!(state.typed.get().is_none());
    let interrupted = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let index = state.typed.get_or_init(|| {
            materializations = materializations.saturating_add(1);
            node_service.index_ast(WalkedAstView::from(state.file.ast))
        });
        let mut view = IndexedGuard::from_index(&mut state.file, index);
        view.built.flow = PartState::Ready;
        view.analysed.links = PartState::Ready;
        panic!("interrupted projection");
    }));
    let reason = interrupted.expect_err("the projection must unwind");
    assert_eq!(
        reason.downcast_ref::<&str>(),
        Some(&"interrupted projection")
    );
    assert_eq!(materializations, 1);
    assert_eq!(state.file.built.flow, PartState::Pending);
    assert_eq!(state.file.analysed.links, PartState::Pending);

    let nodes = {
        let index = state.typed.get_or_init(|| {
            materializations = materializations.saturating_add(1);
            node_service.index_ast(WalkedAstView::from(state.file.ast))
        });
        let mut view = IndexedGuard::from_index(&mut state.file, index);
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
    let index = state
        .typed
        .get()
        .expect("the first projection indexed the file");
    assert_eq!(materializations, 1);
    assert_eq!(index.nodes.as_ptr().addr(), nodes);
    let reused = state.typed.get_or_init(|| {
        materializations = materializations.saturating_add(1);
        node_service.index_ast(WalkedAstView::from(state.file.ast))
    });
    let next = IndexedGuard::from_index(&mut state.file, reused);
    assert_eq!(materializations, 1);
    assert_eq!(next.syntax.nodes.as_ptr().addr(), nodes);
    assert_eq!(next.built.flow, PartState::Ready);
    assert_eq!(next.analysed.links, PartState::Ready);
}

/// Checks a delivery while its tree, dictionary and facts are live.
struct DeclaredCheck<'a, W> {
    checked_rows: &'a mut usize,
    src_bytes: ByteSlice<'a>,
    walk: &'a W,
    columns: &'a [DeclaredColumn],
}
impl<W> Receive for DeclaredCheck<'_, W>
where
    W: WalkEngineServicePort,
{
    fn receive<F>(&mut self, mut file: NumberedFile<'_>, facts: &mut F, symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        *self.checked_rows += verify_python_declared_columns(
            facts,
            &mut file,
            symbols,
            self.src_bytes,
            self.walk,
            self.columns,
        );
    }
}
