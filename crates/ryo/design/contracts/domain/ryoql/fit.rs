// Compile probes of domain/ryoql: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_measure::InstrumentsOff;
use ryo_operators::{OperatorCatalog, OperatorCatalogService, OperatorLookup, OperatorWord, ParameterName};
use ryo_relations::{Catalog, CatalogService, NameRef, RelationLookup};
use ryo_ryoql::{
    ArgumentValue, Attribution, ByteOffset, CheckEnv, CheckError, CheckService, FragmentProgram, ParameterType, Parse,
    ParsedModules, ParsedQueryBundle, PlanParameter, QueryModuleCatalog, QuerySourceId, QuerySpan, QueryView,
    RefusalMessage, RefusedQuery, RuleProgram, RuleText, RyoQlQuery, Syntax, SyntaxEnv, SyntaxError, SyntaxService,
    UnreadFragment, UnreadQuery, WrittenProgram,
};

/// A second `Syntax` implementer outside the crate (checklist A4; mirrors the counting fake of
/// `pub struct SyntaxFake {` @2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/fixtures/fake.rs):
/// canned programs in an `Arc<Mutex<HashMap>>` and a read count meet `Syntax: Send + Sync`.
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
        for source in query.modules().sources() {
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
        self.read(query.root()).map_err(|error| match error {
            SyntaxError::Unreadable { span, message } => SyntaxError::Located {
                origin: ryo_ryoql::QueryOrigin {
                    source_id: query.root_id().clone(),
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
        for source in catalog.sources() {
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
                RuleText::Missing => RuleProgram::Unread(UnreadQuery("no query".into())),
                RuleText::Written(text) => match self.0.read(text.0.as_ref().into()) {
                    Ok(program) => RuleProgram::Parsed(program.into()),
                    Err(error) => RuleProgram::Unread(UnreadQuery(error.to_string().into())),
                },
            })
            .collect()
    }
}

/// The parser's environment as an edge writes it (review finding 1, ledger L29; mirrors
/// `pub fn winnow() -> impl SyntaxPort {` @2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/factory.rs):
/// the parser takes only the kit, no operator catalog.
struct ParserKit;

impl SyntaxEnv for ParserKit {
    type Instruments = InstrumentsOff;
}

/// The checks' environment as an edge writes it (review finding 1, ledger L29; mirrors
/// validation/service.rs:256 at 2a207464c):
/// relations' and operators' catalogs both reach `CheckService` through `new`.
struct CheckKit;

impl CheckEnv for CheckKit {
    type Syntax = SyntaxService<ParserKit>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<InstrumentsOff>;
    type Instruments = InstrumentsOff;
}

/// The edge's composition after L29: `SyntaxService::new(kit)` and
/// `CheckService::new(syntax, catalog, operators, kit)` (mirrors
/// the typecheck composition in sdk/resources/query/validate/schemas.rs at 2a207464c).
fn compose() -> CheckService<CheckKit> {
    let syntax = SyntaxService::<ParserKit>::new(InstrumentsOff::new());
    let operators = OperatorCatalogService::new(InstrumentsOff::new());
    CheckService::<CheckKit>::new(syntax, CatalogService::default(), operators, InstrumentsOff::new())
}

/// Finding 24, syntax/service.rs:344. Look up one written call in the injected operator catalog.
fn operators_used<E: CheckEnv>(operators: &E::Operators, call: &ryo_ryoql::Call) -> OperatorLookup {
    operators.find(OperatorWord::from(call.name.0.as_ref()))
}

/// Finding 24, syntax/service.rs:293. Probe just the catalog lookup for a written relation.
fn relation_read<E: CheckEnv>(catalog: &E::Catalog, written: &ryo_ryoql::WrittenRelation) -> RelationLookup {
    catalog.relation_named(NameRef::from(written.0.as_ref()))
}

/// Finding 24, assembling/service.rs:46. Pair a declared name with its already resolved root kind.
fn parameters(declared: &ryo_ryoql::ParameterDeclaration, kind: ParameterType) -> PlanParameter {
    PlanParameter {
        name: ParameterName(declared.parameter.0.clone()),
        kind,
    }
}

/// Finding 24, checking/service.rs:73. Lend the written type of each fragment parameter for signature checking.
fn fragment_parameters(fragment: &FragmentProgram) -> impl Iterator<Item = &str> {
    fragment.parameters.iter().map(|declared| declared.kind.0.as_ref())
}

/// Finding 26, typecheck/use_case.rs:83. Retain a root clone while passing the entire bundle into linking.
fn keep_root<T>(parsed: ParsedQueryBundle, link: impl FnOnce(ParsedQueryBundle) -> T) -> (WrittenProgram, T) {
    let root = parsed.root.clone();
    (root, link(parsed))
}

/// A selected step's origin is copied and its comparison span substituted (ledger L32; mirrors
/// `.and_then(|identity| program.step_origins.get(&identity)).cloned();`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/location.rs:42): root steps carry an origin too.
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

/// A check error printed through the conversion, its message alone through `RefusalMessage`'s Display (ledger L28;
/// mirrors `RefusedKind::Type | RefusedKind::Invalid => write!(f, "{message}"),`
/// @2a207464c:crates/ryo/crates/values/src/domain/program/types.rs:237).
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

/// Plan's `PlanError::Refused(CheckError)` is `Clone + Debug` (ledger L76 (a), L27): `CheckError` and the
/// `RefusalMessage` its variants hold are cloned and debug-printed (mirrors
/// `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]` above `pub enum TypecheckError {`
/// @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/errors.rs).
fn kept_check_error(error: &CheckError) -> String {
    let kept: CheckError = error.clone();
    let message = RefusalMessage::from(String::from("kept")).clone();
    format!("{kept:?} {message:?}")
}

/// Request and answer types support comparison and debug formatting for the equivalence contract
/// (decision row 13; mirrors `#[derive(Clone, Debug, PartialEq)]` above `pub struct QueryRequest {`
/// @2a207464c:crates/ryo/crates/values/src/domain/query_requests/types.rs).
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

/// Programs keeps a load's refusal and prints it again (ledger L27, consumed; mirrors
/// `.map_err(|e| format!("module {name}: {e}"))` @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:93):
/// `UnreadFragment` is `Clone` and `Debug` beside its `Display`.
fn kept_refusal(unread: &UnreadFragment) -> String {
    let kept: UnreadFragment = unread.clone();
    format!("{kept:?} {kept}")
}

/// The relations constants moved callers name stay public (ledger L20 proof, consumed; mirrors
/// `use ryo_relations::domain::relations::constants::{CONTEXT, PARENT, SOURCE};`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs).
fn relations_constants() {
    let _ = (
        ryo_relations::CONTEXT,
        ryo_relations::SOURCE,
        ryo_relations::PARENT,
        ryo_relations::NUMBER,
    );
}

/// Every probe named once, so the compiler checks each signature against the listing.
#[test]
fn probes_type_check() {
    let _ = compose;
    let _ = operators_used::<CheckKit>;
    let _ = relation_read::<CheckKit>;
    let _ = parameters;
    let _ = fragment_parameters;
    let _ = |bundle| keep_root(bundle, |input| input.root);
    let _ = placed;
    let _ = printed;
    let _ = kept_check_error;
    let _ = underlying_refusal;
    let _ = same_answer;
    let _ = kept_refusal;
    let _ = relations_constants;
    let _ = |v: &ArgumentValue| matches!(v, ArgumentValue::Step(_));
    let syntax = CountingSyntax {
        programs: Arc::default(),
        fragments: HashMap::new(),
        reads: Mutex::new(0),
    };
    let _ = FixtureParse(syntax);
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
    let module = ryo_ryoql::QueryModuleSource::try_new("a".into(), "fragment".into())?;
    let catalog = QueryModuleCatalog::try_new([module])?;
    let named = RyoQlQuery::with_modules("named".into(), "invalid".into(), &catalog)?;
    assert!(
        matches!(syntax.read_bundle(&named), Err(SyntaxError::Located { origin, .. })
        if &origin.source_id == named.root_id())
    );
    let query = RyoQlQuery::with_modules("named".into(), valid_root, &catalog)?;
    let bundle = syntax.read_bundle(&query)?;
    let parse = FixtureParse(syntax);
    assert_eq!(
        parse
            .modules(query.modules())
            .map_err(|error| error.to_string())?
            .fragments(),
        &bundle.fragments
    );
    let rule = RuleText::Written(ryo_ryoql::QueryText(<&str>::from(valid_root).into()));
    assert!(matches!(parse.rules(&[&rule]).as_slice(), [RuleProgram::Parsed(p)] if p.program() == &bundle.root));
    Ok(())
}

/// M1.67, kept.rs:349. Borrow root and ordered source triples while distinguishing shared catalog backing.
fn identity(query: &RyoQlQuery, other: &QueryModuleCatalog, mut hash: impl FnMut(&str)) -> ryo_ryoql::CatalogMatch {
    hash(query.root_id().text().into());
    hash(query.root().into());
    for source in query.modules().sources() {
        hash(source.name.text().into());
        hash(source.id.text().into());
        hash(source.text.into());
    }
    query.modules().same(other)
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
    Ok(check.summary(checked))
}

/// Finding 13, validation/service.rs:86. Validation inserts export names in an ordered set.
fn ordered(name: ryo_ryoql::ObservationName) -> bool {
    let mut exports = std::collections::BTreeSet::new();
    exports.insert(name.clone()) && !exports.insert(name)
}

/// M1.3 and M1.5, finding 5. Enter and leave a listed point, then verify the recorder events with measure's contract.
fn points(kit: ryo_measure::instruments::fixtures::recording_instruments::service::RecordingInstruments) {
    use ryo_measure::Instruments;
    let point = ryo_measure::PointName::literal(b"ryoql.check");
    let start = kit.enter(point);
    kit.leave(start, 1u64.into(), 1u64.into());
    ryo_measure::reports_every_point(&kit.events(), &[point]);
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
    let offset = ryo_ryoql::syntax::types::ByteOffset::from(text.0.len());
    let span: ryo_ryoql::syntax::types::QuerySpan = QuerySpan {
        start: 0.into(),
        end: offset,
    };
    assert_eq!(usize::from(span.end), text.0.len());
    assert!(ParsedModules::default().fragments().is_empty());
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
