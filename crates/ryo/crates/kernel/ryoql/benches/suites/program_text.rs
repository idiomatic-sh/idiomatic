//! Reproduce the original unlocated parser refusal by truncating the captured E902 assignment.
use super::check::{Environment, checker};
use crate::fixtures::text;
use instrumentation::{Instruments, Off};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    Check as _, CheckError, CheckService, CheckedQuery, QueryRequest, Syntax as _, SyntaxError,
    SyntaxService, WrittenProgram,
};
use std::marker::PhantomData;
/// Truncated root and parser with instrumentation retained before timing.
pub(crate) struct Truncated<I: Instruments> {
    /// Actual root reader.
    parser: SyntaxService<Environment<I>>,
    /// The original prefix through the first equals sign.
    source: String,
}
/// Replay the authenticated truncated-statement error.
pub(crate) struct ProgramTextReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ProgramTextReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.program_text");
    type Prepared = Truncated<I>;
    type Expected = String;
    type Output<'a> = Result<WrittenProgram, SyntaxError>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut requests = crate::fixtures::documents(capture)?;
        let control = requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ryoql::syntax::service::root_id(&control.text).to_string();
        let whole = <&str>::from(ryo_ryoql::syntax::service::root(&control.text));
        let (start, _) = whole
            .split_once('=')
            .ok_or_else(|| ReplayError::new("missing first control assignment"))?;
        let prefix = format!("program_text\t{control_id}\t");
        let expected = text(capture, "front.capture")?
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .ok_or_else(|| ReplayError::new("missing original program text refusal"))?
            .to_owned();
        Ok(Preparation {
            prepared: Truncated {
                parser: SyntaxService::new(kit),
                source: format!("{start}="),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.parser.read(state.source.as_str().into())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let got = actual.map_or_else(
            |error| error.to_string(),
            |_| String::from("unexpectedly parsed"),
        );
        checks.check(
            "truncated-captured-statement",
            if &got == expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, observed {got}"
                )))
            },
        );
    }
}

/// Prepared `syntax_path(...)` desugaring, fragment-parameter, and shadowing workloads.
pub(crate) struct SyntaxPathWorkload {
    /// Real front checker over zero-cost instrumentation (no capture points are registered for `ryoql.syntax_path`).
    checker: CheckService<Environment<Off>>,
    /// Root query using `syntax_path(...)` with a repeated kind step.
    desugared: QueryRequest,
    /// Equivalent hand-written `syntax-child` chain sharing the repeated kind filter.
    handwritten: QueryRequest,
    /// Root query importing a fragment that uses `syntax_path(from=$source, ...)`.
    fragment_caller: QueryRequest,
    /// Root query using `from="syntax-tree"` and self-shadowing `let x = syntax_path(from=x, ...)`.
    shadowed: QueryRequest,
}

/// Checked results produced by [`SyntaxPathReplay`].
pub(crate) struct SyntaxPathOutput {
    /// Checked `syntax_path(...)` query.
    desugared: Result<CheckedQuery, CheckError>,
    /// Checked hand-written `syntax-child` equivalent.
    handwritten: Result<CheckedQuery, CheckError>,
    /// Checked fragment-parameter `syntax_path(from=$source, ...)` caller.
    fragment_caller: Result<CheckedQuery, CheckError>,
    /// Checked text-source and self-shadowing `syntax_path(...)` query.
    shadowed: Result<CheckedQuery, CheckError>,
}

/// Replay `syntax_path(...)` desugaring equivalence, fragment parameters, and self-shadowing.
pub(crate) struct SyntaxPathReplay<I>(PhantomData<I>);

impl<I: Instruments> ReplayCase<I> for SyntaxPathReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.syntax_path");
    type Prepared = SyntaxPathWorkload;
    type Expected = usize;
    type Output<'a> = SyntaxPathOutput;

    fn prepare(
        _capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let empty = query_module_catalog_try_new([])
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let desugared_src = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"function\";
let hits = syntax_path(from=roots, kinds=[\"path-type\", \"path\", \"path-type\"]);
emit hits subject \"file\" key(\"span\");";
        let handwritten_src = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"function\";
let k0 = select id, file, span from \"syntax-tree\" where kind = \"path-type\";
let h0 = select e.parent as parent, e.child as child from \"syntax-child\" as e join roots as r on e.parent = r.id;
let n0 = select k.id as id from h0 as h join k0 as k on h.child = k.id;
let k1 = select id from \"syntax-tree\" where kind = \"path\";
let h1 = select e.parent as parent, e.child as child from \"syntax-child\" as e join n0 as r on e.parent = r.id;
let n1 = select k.id as id from h1 as h join k1 as k on h.child = k.id;
let h2 = select e.parent as parent, e.child as child from \"syntax-child\" as e join n1 as r on e.parent = r.id;
let hits = select k.id as id, k.file as file, k.span as span from h2 as h join k0 as k on h.child = k.id;
emit hits subject \"file\" key(\"span\");";
        let frag_src = "\
param source: string;
output relation<id: node, file: file, span: span>;
let hits = syntax_path(from=$source, kinds=[\"path-type\"]);
return hits;";
        let frag_catalog = query_module_catalog_try_new([query_module_source_try_new(
            "path-frag".into(),
            frag_src.into(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?])
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let caller_src = "\
import pf from \"path-frag\";
let hits = pf(source=\"syntax-tree\");
emit hits subject \"file\" key(\"span\");";
        let shadowed_src = "\
let a = syntax_path(from=\"syntax-tree\", kinds=[\"path-type\"]);
let b = syntax_path(from=a, kinds=[\"path\"]);
emit b subject \"file\" key(\"span\");";
        let make_req = |id: &str, src: &str, catalog: &ryo_ryoql::QueryModuleCatalog| {
            let text = with_modules(id.into(), src.into(), catalog)
                .map_err(|error| ReplayError::new(error.to_string()))?;
            Ok::<QueryRequest, ReplayError>(QueryRequest {
                text,
                named: Vec::new(),
                hosted: Vec::new(),
                observations: Vec::new(),
            })
        };
        Ok(Preparation {
            prepared: SyntaxPathWorkload {
                checker: checker(Off),
                desugared: make_req("syntax-path-desugared", desugared_src, &empty)?,
                handwritten: make_req("syntax-path-handwritten", handwritten_src, &empty)?,
                fragment_caller: make_req("syntax-path-fragment", caller_src, &frag_catalog)?,
                shadowed: make_req("syntax-path-shadowed", shadowed_src, &empty)?,
            },
            expected: 9,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        SyntaxPathOutput {
            desugared: state.checker.check(state.desugared.clone()),
            handwritten: state.checker.check(state.handwritten.clone()),
            fragment_caller: state.checker.check(state.fragment_caller.clone()),
            shadowed: state.checker.check(state.shadowed.clone()),
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let equivalence = match (actual.desugared, actual.handwritten) {
            (Ok(desugared), Ok(handwritten)) => {
                if desugared.linked.steps.len() == *expected
                    && handwritten.linked.steps.len() == *expected
                {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected} deduplicated steps, got desugared={} handwritten={}",
                        desugared.linked.steps.len(),
                        handwritten.linked.steps.len()
                    )))
                }
            }
            (Err(error), _) | (_, Err(error)) => Err(ReplayError::new(error.to_string())),
        };
        checks.check("syntax-path-desugaring-equivalence", equivalence);
        checks.check(
            "syntax-path-fragment-parameter",
            actual
                .fragment_caller
                .map(|_| ())
                .map_err(|error| ReplayError::new(error.to_string())),
        );
        checks.check(
            "syntax-path-text-source-and-chaining",
            actual
                .shadowed
                .map(|_| ())
                .map_err(|error| ReplayError::new(error.to_string())),
        );
    }
}
