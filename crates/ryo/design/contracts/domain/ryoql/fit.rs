// Compile probes of domain/ryoql: its listed interface used the way the moved code uses it.
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ryo_measure::InstrumentsOff;
use ryo_operators::{OperatorCatalog, OperatorCatalogService, OperatorLookup, OperatorName, OperatorWord, ParameterName};
use ryo_relations::{Catalog, CatalogService, NameRef, RelationLookup, RelationName};
use ryo_ryoql::{
    ArgumentValue, Attribution, ByteOffset, Call, CheckEnv, CheckError, CheckService, Expression, FragmentProgram,
    ParameterType, ParsedQueryBundle, PlanParameter, QuerySource, QuerySourceId, QuerySpan, QueryView, RefusalMessage,
    Parse, ParsedModules, QueryModuleCatalog, RefusedQuery, RuleProgram, RuleText, RyoQlQuery, SourceReference, Syntax,
    SyntaxEnv, SyntaxError, SyntaxService, UnreadFragment, UnreadQuery, WrittenProgram,
};

/// A second `Syntax` implementer outside the crate (checklist A4; mirrors the counting fake of
/// `pub struct SyntaxFake {` @2a207464c:crates/ryo/crates/query_language/src/outbound/syntax/fixtures/fake.rs):
/// canned programs in an `Arc<Mutex<HashMap>>` and a read count meet `Syntax: Send + Sync`.
struct CountingSyntax {
    /// The program each text answers, keyed by the text as written.
    programs: Arc<Mutex<HashMap<Box<str>, WrittenProgram>>>,
    /// How many texts were read, so a test sees one read per module.
    reads: Mutex<u64>,
}

impl CountingSyntax {
    /// One read: the canned program for `text`, cloned out of the map, or the parser's refusal at byte 0.
    fn answer(&self, text: &str) -> Result<WrittenProgram, SyntaxError> {
        *self.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        let programs = self.programs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        programs.get(text).cloned().ok_or_else(|| SyntaxError::Unreadable {
            span: QuerySpan { start: ByteOffset(0), end: ByteOffset(text.len()) },
            message: RefusalMessage(format!("no canned program for `{text}`")),
        })
    }
}

impl Syntax for CountingSyntax {
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        self.answer(text.0)
    }
    fn read_bundle(&self, query: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError> {
        let root = self.answer(&query.to_string())?;
        Ok(ParsedQueryBundle { root, fragments: BTreeMap::new() })
    }
    fn read_fragment(&self, id: &QuerySourceId, _text: QueryView<'_>) -> Result<FragmentProgram, SyntaxError> {
        Err(SyntaxError::Unreadable {
            span: QuerySpan { start: ByteOffset(0), end: ByteOffset(0) },
            message: RefusalMessage(format!("module {id}: no fragments in this fixture")),
        })
    }
    fn read_root(&self, query: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError> {
        self.answer(&query.to_string())
    }
}

/// A `Parse` implementer outside the crate, as programs' tests fake one (mirrors
/// `pub fn parse_modules(&self) -> Result<ParsedModules, String> {` @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:83):
/// a refusal per catalog kept in a `Mutex<HashMap>` behind an `Arc`, every rule text answered in order.
struct RefusingParse {
    /// The refusal each module answers, keyed by the module's written id.
    refusals: Arc<Mutex<HashMap<Box<str>, RefusalMessage>>>,
}

impl Parse for RefusingParse {
    fn modules(&self, _catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        let refusals = self.refusals.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (id, message) = refusals.iter().next().map_or_else(
            || (QuerySourceId::from(QueryView("fixture/empty")), RefusalMessage(String::from("no module"))),
            |(id, message)| (QuerySourceId::from(QueryView(id)), message.clone()),
        );
        let span = QuerySpan { start: ByteOffset(0), end: ByteOffset(0) };
        Err(UnreadFragment { id, error: SyntaxError::Unreadable { span, message } })
    }
    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram> {
        rules
            .iter()
            .map(|rule| match rule {
                RuleText::Missing => RuleProgram::Unread(UnreadQuery(Box::from("no query"))),
                RuleText::Written(text) => RuleProgram::Unread(UnreadQuery(text.0.clone())),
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
/// `let Some(shape) = shape_named(&call.name) else {` @2a207464c:crates/ryo/crates/query_language/src/domain/validation/service.rs:256):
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
/// `TypecheckUseCaseImpl::new(syntax::winnow(), catalog::language())` @2a207464c:crates/ryo/crates/sdk/src/resources/query/validate/schemas.rs).
fn compose() -> CheckService<CheckKit> {
    let syntax = SyntaxService::<ParserKit>::new(InstrumentsOff::new());
    let operators = OperatorCatalogService::new(InstrumentsOff::new());
    CheckService::<CheckKit>::new(syntax, CatalogService::default(), operators, InstrumentsOff::new())
}

/// The front checks' operator lookup through `E::Operators` (review finding 1, ledger L29; mirrors
/// `let Some(shape) = shape_named(&call.name) else {` @2a207464c:crates/ryo/crates/query_language/src/domain/validation/service.rs:256
/// and `operators_used` @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/service.rs:344): an unknown
/// operation word refuses at the call's span, a known one is collected for `CheckedQuery.operators`.
fn operators_used<E: CheckEnv>(operators: &E::Operators, program: &WrittenProgram) -> Result<Vec<OperatorName>, CheckError> {
    let mut used = Vec::new();
    for step in &program.steps {
        if let Expression::Call(Call { name, span, .. }) = &step.expression {
            match operators.find(OperatorWord(&name.0)) {
                OperatorLookup::Named(operator) => used.push(operator),
                OperatorLookup::Unknown => {
                    return Err(CheckError::Invalid { span: *span, message: RefusalMessage(format!("no operation `{}`", name.0)) });
                }
            }
        }
    }
    Ok(used)
}

/// The front checks' relation lookup through `E::Catalog` (review finding 1; mirrors
/// `relation_named(` @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/service.rs:293): a select from a
/// relation the catalog does not hold refuses as `UnknownRelation` with the written name and span.
fn relation_read<E: CheckEnv>(catalog: &E::Catalog, source: &QuerySource) -> Result<(), CheckError> {
    if let SourceReference::Relation(written) = &source.reference
        && let RelationLookup::NotARelation = catalog.relation_named(NameRef(&written.0))
    {
        return Err(CheckError::UnknownRelation { name: RelationName(written.0.clone()), span: source.span });
    }
    Ok(())
}

/// The declared parameter types resolved by `check` after validation, from the type as written (review finding 2;
/// mirrors `let kind = parameter_kind_named(&parameter.kind.0).ok_or_else(|| {`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/assembling/service.rs:46): `ParameterDeclaration.kind` is a
/// `TypeName`, the first unknown type refuses unwrapped as `Invalid`, and the same pass fills `CheckedQuery.parameters`.
fn parameters(linked: &WrittenProgram) -> Result<Vec<PlanParameter>, CheckError> {
    let mut kinds = Vec::new();
    for declared in &linked.parameters {
        let kind = match &*declared.kind.0 {
            "boolean" => ParameterType::Flag,
            "integer" => ParameterType::Number,
            "string" | "path" | "glob" => ParameterType::Text,
            "list<integer>" => ParameterType::Numbers,
            "list<string>" => ParameterType::Texts,
            unknown => {
                return Err(CheckError::Invalid {
                    span: declared.span,
                    message: RefusalMessage(format!("no parameter type `{unknown}`")),
                });
            }
        };
        kinds.push(PlanParameter { name: ParameterName(declared.parameter.0.clone()), kind });
    }
    Ok(kinds)
}

/// A fragment declaration keeps its written type for the fragment vocabulary (review finding 2; mirrors
/// `if fragment_scalar_kind_named(&parameter.kind.0).is_none() {`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/checking/service.rs:73): `path` is refused in a fragment.
fn fragment_parameters(fragment: &FragmentProgram) -> Result<(), CheckError> {
    for parameter in &fragment.parameters {
        if !matches!(&*parameter.kind.0, "string" | "text" | "integer" | "number" | "boolean") {
            return Err(CheckError::Invalid {
                span: parameter.span,
                message: RefusalMessage(format!("unsupported fragment parameter type `{}`", parameter.kind.0)),
            });
        }
    }
    Ok(())
}

/// The checks keep the root as read beside the linked program (moved code needs `WrittenProgram: Clone`; mirrors
/// `let root = parsed.root.clone();` @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/use_case.rs:79).
fn keep_root(parsed: ParsedQueryBundle) -> (WrittenProgram, WrittenProgram) {
    let root = parsed.root.clone();
    (root, parsed.root)
}

/// A step's origin found and copied, as `locate` places a comparison (ledger L32; mirrors
/// `.and_then(|identity| program.step_origins.get(&identity)).cloned();`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/kind_check/location.rs:42): root steps carry an origin too.
fn placed(program: &WrittenProgram, at: usize, span: QuerySpan) -> Attribution {
    let Some(step) = program.steps.get(at) else { return Attribution::Unlocated };
    let ryo_ryoql::StepIdentified::Assigned(identity) = step.name.1 else { return Attribution::Unlocated };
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

/// Plan's `PlanError::Refused(CheckError)` is `Clone + Debug` (ledger L76 (a), L27): `CheckError` and the
/// `RefusalMessage` its variants hold are cloned and debug-printed (mirrors
/// `#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]` above `pub enum TypecheckError {`
/// @2a207464c:crates/ryo/crates/query_language/src/inbound/use_cases/typecheck/errors.rs).
fn kept_check_error(error: &CheckError) -> String {
    let kept = error.clone();
    let message = RefusalMessage(String::from("kept")).clone();
    format!("{kept:?} {message:?}")
}

/// `check` and `check_parsed` answer equal `CheckedQuery`s for one bundle, and a request is compared and printed
/// (decision row 13; mirrors `#[derive(Clone, Debug, PartialEq)]` above `pub struct QueryRequest {`
/// @2a207464c:crates/ryo/crates/values/src/domain/query_requests/types.rs).
fn same_answer(request: &ryo_ryoql::QueryRequest, first: &ryo_ryoql::CheckedQuery, second: &ryo_ryoql::CheckedQuery) -> String {
    format!("{request:?} {} {first:?}", first == second && request.clone() == *request)
}

/// Programs keeps a load's refusal and prints it again (ledger L27, consumed; mirrors
/// `.map_err(|e| format!("module {name}: {e}"))` @2a207464c:crates/ryo/crates/executor/src/check_session/query.rs:93):
/// `UnreadFragment` is `Clone` and `Debug` beside its `Display`.
fn kept_refusal(unread: &UnreadFragment) -> String {
    let kept = unread.clone();
    format!("{kept:?} {kept}")
}

/// The relations constants moved callers name stay public (ledger L20 proof, consumed; mirrors
/// `use ryo_relations::domain::relations::constants::{CONTEXT, PARENT, SOURCE};`
/// @2a207464c:crates/ryo/crates/query_language/src/domain/syntax/constants.rs).
fn relations_constants() {
    let _ = (ryo_relations::CONTEXT, ryo_relations::DIAGNOSTIC_BASE, ryo_relations::UNPARSED);
}

/// Every probe named once, so the compiler checks each signature against the listing.
#[test]
fn probes_type_check() {
    let _ = compose;
    let _ = operators_used::<CheckKit>;
    let _ = relation_read::<CheckKit>;
    let _ = parameters;
    let _ = fragment_parameters;
    let _ = keep_root;
    let _ = placed;
    let _ = printed;
    let _ = kept_check_error;
    let _ = same_answer;
    let _ = kept_refusal;
    let _ = relations_constants;
    let _ = |v: &ArgumentValue| matches!(v, ArgumentValue::Step(_));
    let _ = RefusingParse { refusals: Arc::new(Mutex::new(HashMap::new())) };
    let _ = CountingSyntax { programs: Arc::new(Mutex::new(HashMap::new())), reads: Mutex::new(0) };
}
