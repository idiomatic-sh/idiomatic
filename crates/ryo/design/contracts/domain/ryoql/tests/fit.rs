// Compile probes of domain/ryoql: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_operators as ops;
use ryo_ryoql::{parse::service as parsing, syntax::service as syntax};
use ryo_relations as rel;
use ryo_operators::{OperatorCatalog, OperatorLookup, OperatorWord, ParameterName};
use ryo_relations::{Catalog, NameRef, RelationLookup};
use ryo_ryoql::{
    Attribution, ByteOffset, CheckEnv, CheckError, CheckService, FragmentProgram, ParameterType, Parse,
    ParsedModules, ParsedQueryBundle, PlanParameter, QueryModuleCatalog, QuerySourceId, QuerySpan, QueryView,
    RefusalMessage, RefusedQuery, RuleProgram, RuleText, RyoQlQuery, Syntax, SyntaxEnv, SyntaxError, SyntaxService,
    UnreadFragment, UnreadQuery, WrittenProgram,
};

/// A4, query_language/src/outbound/syntax/fixtures/fake.rs:18. Supply roots, fragments and located failures.
struct CountingSyntax {
    /// The program each text answers, keyed by the text as written.
    programs: Arc<Mutex<HashMap<Box<str>, WrittenProgram>>>,
    /// Module fixtures keyed by their supplied text.
    fragments: HashMap<Box<str>, FragmentProgram>,
    /// How many texts were read, so a test sees one read per module.
    reads: Mutex<u64>,
}

impl CountingSyntax {
    /// One read: the canned program for `text`, cloned out of the map, or the parser's refusal at byte 0.
    fn answer(&self, text: &str) -> Result<WrittenProgram, SyntaxError> {
        *self.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        let programs = self.programs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        programs.get(text).cloned().ok_or_else(|| SyntaxError::Unreadable {
            span: QuerySpan {
                start: ByteOffset::from(0),
                end: ByteOffset::from(text.len()),
            },
            message: RefusalMessage::from(format!("no canned program for `{text}`")),
        })
    }
}

impl Syntax for CountingSyntax {
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        self.answer(text.into())
    }
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError> {
        let root = self.read_root(query)?;
        let mut fragments = BTreeMap::new();
        for source in syntax::sources(syntax::modules(query)) {
            let fragment = self.read_fragment(source.name, source.text)?;
            fragments.insert(source.name.clone(), fragment);
        }
        Ok(ParsedQueryBundle { root, fragments })
    }

    fn read_fragment(&self, id: &QuerySourceId, text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError> {
        *self.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        self.fragments
            .get(<&str>::from(text))
            .cloned()
            .ok_or_else(|| SyntaxError::Located {
                origin: ryo_ryoql::QueryOrigin {
                    source_id: id.clone(),
                    span: QuerySpan {
                        start: 0.into(),
                        end: 0.into(),
                    },
                    trace: Vec::new().into(),
                },
                message: String::from("unknown fixture fragment").into(),
            })
    }

    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError> {
        self.read(syntax::root(query)).map_err(|error| match error {
            SyntaxError::Unreadable { span, message } => SyntaxError::Located {
                origin: ryo_ryoql::QueryOrigin {
                    source_id: syntax::root_id(query).clone(),
                    span,
                    trace: Vec::new().into(),
                },
                message,
            },
            placed => placed,
        })
    }
}

/// Finding 2, executor/check_session/query.rs:96 and lower.rs:46. Move successful parses into shared products.
struct FixtureParse<S>(S);

impl<S: Syntax> Parse for FixtureParse<S> {
    fn modules(&self, catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        let mut parsed = BTreeMap::new();
        for source in syntax::sources(catalog) {
            let fragment = self
                .0
                .read_fragment(source.name, source.text)
                .map_err(|error| UnreadFragment {
                    id: source.name.clone(),
                    error,
                })?;
            parsed.insert(source.name.clone(), fragment);
        }
        Ok(parsed.into())
    }

    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram> {
        rules
            .iter()
            .map(|rule| match rule {
                RuleText::Missing => RuleProgram::Unread(UnreadQuery::from(String::from("no query"))),
                RuleText::Written(text) => match self.0.read(syntax::query_text_text(text)) {
                    Ok(program) => RuleProgram::Parsed(program.into()),
                    Err(error) => RuleProgram::Unread(UnreadQuery::from(error.to_string())),
                },
            })
            .collect()
    }
}

/// Empty relation catalog for a request that declares its own named schema.
struct LocalCatalog;

impl Catalog for LocalCatalog {
    fn all(&self) -> &'static [rel::Relation] { &[] }
    fn relation_named(&self, _: NameRef<'_>) -> RelationLookup { RelationLookup::NotARelation }
    fn column_named(&self, _: rel::Relation, _: NameRef<'_>) -> rel::ColumnLookup { rel::ColumnLookup::NotAColumn }
    fn columns(&self, _: rel::Relation) -> &'static [rel::Column] { &[] }
    fn key_columns(&self, _: rel::Relation) -> &'static [rel::Column] { &[] }
    fn kinds(&self, _: rel::Relation) -> &'static [ryo_table::CellKind] { &[] }
    fn covers_own_tree_for(&self, _: rel::Relation, _: rel::Expansions) -> rel::TreeCoverage {
        rel::TreeCoverage::NotOwnTree
    }
    fn effective_extent(&self, extent: rel::NodeExtent, _: rel::Expansions) -> rel::NodeExtent { extent }
    fn host_cell_kind(&self, _: rel::HostKind) -> ryo_table::CellKind { panic!("unexpected hosted input") }
    fn column_name(&self, _: rel::Column) -> NameRef<'static> { panic!("empty catalog has no column") }
    fn kind(&self, _: rel::Column) -> ryo_table::CellKind { panic!("empty catalog has no column") }
    fn is_key(&self, _: rel::Column) -> rel::ColumnKeyness { panic!("empty catalog has no column") }
    fn relation_of(&self, _: rel::Column) -> rel::Relation { panic!("empty catalog has no column") }
    fn fact_form(&self, _: rel::Relation) -> rel::FactForm { panic!("empty catalog has no relation") }
    fn name(&self, _: rel::Relation) -> NameRef<'static> { panic!("empty catalog has no relation") }
    fn number_of(&self, _: rel::Relation) -> ryo_table::Count { panic!("empty catalog has no relation") }
    fn scope_of(&self, _: rel::Relation) -> rel::RowScope { panic!("empty catalog has no relation") }
    fn tree_reading(&self, _: rel::Relation) -> rel::TreeReading { panic!("empty catalog has no relation") }
}

/// The select-only request uses no operator calls. Any lookup misses.
struct LocalOperators;

impl OperatorCatalog for LocalOperators {
    fn operators(&self) -> &'static [ops::OperatorName] { &[] }
    fn find(&self, _: OperatorWord<'_>) -> OperatorLookup { OperatorLookup::Unknown }
    fn shape(&self, _: &ops::OperatorCall, _: &[&ryo_table::Shape]) -> Result<ryo_table::Shape, ops::OperatorFault> {
        panic!("unexpected operator call")
    }
    fn name(&self, _: &ops::OperatorCall) -> ops::OperatorName { panic!("unexpected operator call") }
    fn inputs(&self, _: &ops::OperatorCall) -> ops::StepInputs { panic!("unexpected operator call") }
    fn word(&self, _: ops::OperatorName) -> OperatorWord<'static> { panic!("empty operator catalog") }
}

/// L29, query_language/src/domain/validation/service.rs:256. Inject both local catalogs into the checker.
struct CheckKit;

impl CheckEnv for CheckKit {
    type Syntax = SyntaxService<ObservedParser>;
    type Catalog = LocalCatalog;
    type Operators = LocalOperators;
    type Instruments = LocalInstruments;
}

/// L29, sdk/src/resources/query/validate/composition.rs:39. The parser and checker share the probe's event log.
fn compose(kit: LocalInstruments) -> CheckService<CheckKit> {
    let syntax = SyntaxService::<ObservedParser>::new(kit.clone());
    CheckService::<CheckKit>::new(syntax, LocalCatalog, LocalOperators, kit)
}

/// Finding 24, syntax/service.rs:344. Look up one written call in the injected operator catalog.
fn operators_used<E: CheckEnv>(operators: &E::Operators, call: &ryo_ryoql::Call) -> OperatorLookup {
    operators.find(OperatorWord::from(<&str>::from(syntax::operation_name_text(&call.name))))
}

/// Finding 24, syntax/service.rs:293. Probe just the catalog lookup for a written relation.
fn relation_read<E: CheckEnv>(catalog: &E::Catalog, written: &ryo_ryoql::WrittenRelation) -> RelationLookup {
    catalog.relation_named(NameRef::from(<&str>::from(syntax::written_relation_text(written))))
}

/// Finding 24, assembling/service.rs:46. Pair a declared name with its already resolved root kind.
fn parameters(declared: &ryo_ryoql::ParameterDeclaration, kind: ParameterType) -> PlanParameter {
    PlanParameter {
        name: ParameterName::from(String::from(declared.parameter.clone())),
        kind,
    }
}

/// Finding 24, checking/service.rs:73. Lend the written type of each fragment parameter for signature checking.
fn fragment_parameters(fragment: &FragmentProgram) -> impl Iterator<Item = &str> {
    fragment.parameters.iter().map(|declared| <&str>::from(syntax::type_name_text(&declared.kind)))
}

/// Finding 26, typecheck/use_case.rs:83. Retain a root clone while passing the entire bundle into linking.
fn keep_root<T>(parsed: ParsedQueryBundle, link: impl FnOnce(ParsedQueryBundle) -> T) -> (WrittenProgram, T) {
    let root = parsed.root.clone();
    (root, link(parsed))
}

/// L32, query_language/src/domain/kind_check/location.rs:42. Keep the step origin with the comparison span.
fn placed(program: &WrittenProgram, at: usize, span: QuerySpan) -> Attribution {
    let Some(step) = program.steps.get(at) else {
        return Attribution::Unlocated;
    };
    let ryo_ryoql::StepIdentified::Assigned(identity) = step.name.1 else {
        return Attribution::Unlocated;
    };
    match program.step_origins.get(&identity).cloned() {
        Some(mut origin) => {
            origin.span = span;
            Attribution::Located(origin)
        }
        None => Attribution::Unlocated,
    }
}

/// What validate, lint and `query validate` print (ledger L28 proof; mirrors
/// `impl std::fmt::Display for RefusedQuery {` @2a207464c:crates/ryo/crates/values/src/domain/program/types.rs:231).
fn d(r: &ryo_ryoql::RefusedQuery) -> String {
    r.to_string()
}

/// L28, values/src/domain/program/types.rs:237. Print a converted refusal and its underlying message.
fn printed(error: CheckError) -> String {
    let refused = RefusedQuery::from(error);
    format!("{} / {}", d(&refused), refused.message)
}

/// Finding 23. Build 139 typecheck/errors.rs:14-19 retains the origin and boxed refusal in Located.
fn underlying_refusal(error: &CheckError) -> &CheckError {
    match error {
        CheckError::Located { origin, error } => {
            let _: &ryo_ryoql::QueryOrigin = origin;
            underlying_refusal(error)
        }
        CheckError::Invalid { .. }
        | CheckError::ObservationInputs { .. }
        | CheckError::Syntax { .. }
        | CheckError::Type { .. }
        | CheckError::UnknownRelation { .. } => error,
    }
}

/// L76, query_language/src/inbound/use_cases/typecheck/errors.rs:7. Retain and print the refusal and message.
fn kept_check_error(error: &CheckError) -> String {
    let kept: CheckError = error.clone();
    let message = RefusalMessage::from(String::from("kept")).clone();
    format!("{kept:?} {message:?}")
}

/// Decision 13, values/src/domain/query_requests/types.rs:21. Compare request and answer values in the contract.
fn same_answer(
    request: &ryo_ryoql::QueryRequest,
    first: &ryo_ryoql::CheckedQuery,
    second: &ryo_ryoql::CheckedQuery,
) -> String {
    format!(
        "{request:?} {} {first:?}",
        first == second && request.clone() == *request
    )
}

/// L27, executor/src/check_session/query.rs:93. Retain the module error and its printed diagnostic.
fn kept_refusal(unread: &UnreadFragment) -> String {
    let kept: UnreadFragment = unread.clone();
    format!("{kept:?} {kept}")
}

/// Findings 1, 2, 4 and 16. Winnow adapter.rs:92,136 reads a named root first and iterates supplied modules.
fn bundle_contract(
    root_program: WrittenProgram,
    fragment_program: FragmentProgram,
) -> Result<(), Box<dyn std::error::Error>> {
    let valid_root = QueryView::from("valid");
    let syntax = CountingSyntax {
        programs: Arc::new(Mutex::new(HashMap::from([(Box::from("valid"), root_program)]))),
        fragments: HashMap::from([(Box::from("fragment"), fragment_program)]),
        reads: Mutex::new(0),
    };
    let module = syntax::query_module_source_try_new("a".into(), "fragment".into())?;
    let catalog = syntax::query_module_catalog_try_new([module])?;
    let named = syntax::with_modules("named".into(), "invalid".into(), &catalog)?;
    assert!(
        matches!(syntax.read_bundle(&named), Err(SyntaxError::Located { origin, .. })
        if &origin.source_id == syntax::root_id(&named))
    );
    let query = syntax::with_modules("named".into(), valid_root, &catalog)?;
    let bundle = syntax.read_bundle(&query)?;
    let source = syntax::sources(&catalog).next().expect("fixture catalog has a source");
    assert_eq!(syntax.read_fragment(source.name, source.text)?, bundle.fragments[source.name]);
    assert!(matches!(syntax.read_fragment(source.name, "bad".into()), Err(SyntaxError::Located { origin, .. })
        if origin.source_id == *source.name));
    let parse = FixtureParse(syntax);
    assert_eq!(
        parsing::fragments(&parse.modules(syntax::modules(&query)).map_err(|error| error.to_string())?),
        &bundle.fragments
    );
    let rule = RuleText::Written(ryo_ryoql::QueryText::from(String::from(<&str>::from(valid_root))));
    assert!(matches!(parse.rules(&[&rule]).as_slice(), [RuleProgram::Parsed(p)] if parsing::program(p) == &bundle.root));
    Ok(())
}

/// M1.67, sdk/src/resources/linter/lint/session/call_cache.rs:231. Feed one backing's ordered content to the digest.
fn catalog_fields(catalog: &QueryModuleCatalog, mut frame_text: impl FnMut(&str)) {
    for source in syntax::sources(catalog) {
        frame_text(syntax::query_source_id_text(source.name).into());
        frame_text(syntax::query_source_id_text(source.id).into());
        frame_text(source.text.into());
    }
}

/// M1.54 and finding 10, schemas.rs:30. Borrowed standalone conversion has the named constructor error.
fn standalone(text: &str) -> Result<RyoQlQuery, ryo_ryoql::QueryBundleError> {
    RyoQlQuery::try_from(QueryView::from(text))
}

/// M1.55 and M3.21, typecheck/use_case.rs:143-170. A successful judge permits collection of the summary.
fn after_judge<C: ryo_ryoql::Check, E>(
    check: &C,
    checked: &ryo_ryoql::CheckedQuery,
    judge: impl FnOnce(&ryo_ryoql::CheckedQuery) -> Result<(), E>,
) -> Result<ryo_ryoql::QuerySummary, E> {
    judge(checked)?;
    let summary: ryo_ryoql::QuerySummary = check.summary(checked);
    Ok(summary)
}

/// Finding 13, validation/service.rs:86. Validation inserts export names in an ordered set.
fn ordered(name: ryo_ryoql::ObservationName) -> bool {
    let mut exports = std::collections::BTreeSet::new();
    exports.insert(name.clone()) && !exports.insert(name)
}

/// Private event log shared with the injected parser so the probe can inspect its observations.
#[derive(Clone, Default)]
struct LocalInstruments(Arc<Mutex<Vec<Event>>>);

/// Preserve event order and payloads to detect missing leaves and wrong outcomes.
#[derive(Debug, PartialEq)]
enum Event {
    /// A service began measuring the named operation.
    Enter(instrumentation::PointName),
    /// The operation ended with its input and output counts.
    Leave(instrumentation::PointName, Vec<instrumentation::MeasurementCount>),
    /// The service reported a named result at this point.
    Outcome(instrumentation::PointName, instrumentation::OutcomeName),
}

impl instrumentation::Instruments for LocalInstruments {
    type Start = instrumentation::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        self.0.lock().unwrap().push(Event::Enter(point));
        point
    }

    fn leave(&self, point: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        self.0.lock().unwrap().push(Event::Leave(point, counts.to_vec()));
    }

    fn outcome(&self, point: Self::Start, outcome: instrumentation::OutcomeName) {
        self.0.lock().unwrap().push(Event::Outcome(point, outcome));
    }
}

/// Inject the test's event log through the parser's production constructor.
struct ObservedParser;

impl SyntaxEnv for ObservedParser {
    type Instruments = LocalInstruments;
}

/// REQ-RYOQL measurement, typecheck/use_case.rs:68. A real parser call enters and leaves the public point name.
fn points(valid_named_select: ryo_ryoql::QueryRequest) {
    let kit = LocalInstruments::default();
    let parser = SyntaxService::<ObservedParser>::new(kit.clone());
    let text = QueryView::from("let f = select * from \"function\"; emit f subject \"file\" key(\"span\");");
    assert!(parser.read(text).is_ok());
    let point = instrumentation::PointName::from("ryoql.syntax.read");
    let events = kit.0.lock().unwrap();
    assert_eq!(events.iter().filter(|e| **e == Event::Enter(point)).count(), 1);
    assert_eq!(events.iter().filter(|e| matches!(e, Event::Leave(p, _) if *p == point)).count(), 1);
    assert!(matches!(events.first(), Some(Event::Enter(p)) if *p == point));
    assert!(matches!(events.last(), Some(Event::Leave(p, _)) if *p == point));
    drop(events);

    let check = compose(kit.clone());
    assert!(ryo_ryoql::Check::check(&check, valid_named_select).is_ok());
    let point = instrumentation::PointName::from("ryoql.check");
    let accepted = instrumentation::outcome_literal(b"accepted");
    let events = kit.0.lock().unwrap();
    let at_check = events.iter().filter(|e| match e {
        Event::Enter(p) | Event::Leave(p, _) | Event::Outcome(p, _) => *p == point,
    }).collect::<Vec<_>>();
    assert!(matches!(at_check.as_slice(), [Event::Enter(_), Event::Outcome(_, result), Event::Leave(_, _)]
        if *result == accepted));
}

/// Finding 16, typecheck/acceptance.rs:40. Each direct diagnostic implements Error with its own Display.
fn diagnostics(bundle: &ryo_ryoql::QueryBundleError, syntax: &SyntaxError, check: &CheckError) -> Vec<String> {
    let errors: [&dyn std::error::Error; 3] = [bundle, syntax, check];
    errors.iter().map(ToString::to_string).collect()
}

/// Findings 13 and 29, program/types.rs:130 and query_tokens/types.rs:7-26. Use canonical tokens and ordered keys.
fn vocabulary(parameter: ryo_ryoql::WrittenParameter, text: ryo_ryoql::QueryText) {
    let mut parameters = std::collections::BTreeSet::new();
    parameters.insert(parameter.clone());
    assert!(parameters.contains(&parameter));
    let offset = ryo_ryoql::syntax::types::ByteOffset::from(<&str>::from(syntax::query_text_text(&text)).len());
    let span: ryo_ryoql::syntax::types::QuerySpan = QuerySpan {
        start: 0.into(),
        end: offset,
    };
    assert_eq!(usize::from(span.end), <&str>::from(syntax::query_text_text(&text)).len());
    assert!(parsing::fragments(&ParsedModules::default()).is_empty());
}

/// M1.55, validation/service.rs:212-222. Carry a named schema independently of hosted and observed inputs.
fn named<C: ryo_ryoql::Check>(
    check: &C,
    mut request: ryo_ryoql::QueryRequest,
    name: ryo_relations::RelationName,
    column: ryo_table::ColumnName,
) -> Result<(), CheckError> {
    let schema = ryo_ryoql::NamedRelationSchema {
        name,
        columns: vec![ryo_table::ShapeColumn {
            name: column,
            kind: ryo_table::CellKind::Span,
        }],
    };
    request.named.push(schema.clone());
    let checked = check.check(request)?;
    assert!(checked.named.contains(&schema));
    Ok(())
}

/// P1.30, sdk/src/resources/linter/lint/session/call_cache.rs:124,231. Frame one digest per referring rule.
fn frame_catalogs<D>(
    queries: &[RyoQlQuery],
    mut digest_catalog: impl FnMut(&QueryModuleCatalog) -> D,
    mut frame: impl FnMut(QueryView<'_>, QueryView<'_>, &D),
) {
    let mut by_backing = HashMap::new();
    for query in queries {
        let catalog = syntax::modules(query);
        let digest = by_backing.entry(syntax::identity(catalog)).or_insert_with(|| digest_catalog(catalog));
        frame(syntax::query_source_id_text(syntax::root_id(query)), syntax::root(query), digest);
    }
}

/// Finding 20, values/src/domain/query_bindings/types.rs:57-59. Reuse a copied kind as an indexed key.
fn parameter_count(counts: &mut HashMap<ParameterType, usize>, kind: &ParameterType) {
    *counts.entry(*kind).or_default() += 1;
}

/// Finding 21, query_language/src/inbound/use_cases/typecheck/service.rs:89-113. Preserve the innermost query offset.
#[cfg(target_pointer_width = "64")]
fn query_width(inner: &ryo_ryoql::QueryOrigin, outer: ryo_ryoql::QueryOrigin) {
    let byte = u32::MAX as usize + 1;
    let span = QuerySpan { start: byte.into(), end: (byte + 1).into() };
    let invalid = CheckError::Invalid { span, message: String::from("bad").into() };
    let mut origin = inner.clone();
    origin.span = span;
    let located = CheckError::Located { origin, error: Box::new(invalid) };
    let refusal = RefusedQuery::from(CheckError::Located { origin: outer, error: Box::new(located) });
    assert_eq!(usize::from(refusal.span.start), byte);
    assert_eq!(usize::from(refusal.span.end), byte + 1);
}

/// Exercise the injected public reader/checker with a named file and span schema.
#[test]
fn named_query_reports_reader_and_checker_outcomes_to_its_supplied_kit() {
    let text = standalone("let f = select * from \"function\"; emit f subject \"file\" key(\"span\");")
        .expect("named query text");
    points(ryo_ryoql::QueryRequest {
        text,
        hosted: Vec::new(),
        observations: Vec::new(),
        named: vec![ryo_ryoql::NamedRelationSchema {
            name: rel::RelationName::from(String::from("function")),
            columns: vec![
                ryo_table::ShapeColumn { name: String::from("file").into(), kind: ryo_table::CellKind::File },
                ryo_table::ShapeColumn { name: String::from("span").into(), kind: ryo_table::CellKind::Span },
            ],
        }],
    });
}
