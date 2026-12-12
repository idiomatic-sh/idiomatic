//! Component captures reuse the provider's independently authored conformance rows.
use super::{conformance::read_catalog_fixture, contract::Cell, relations::catalog_fixtures};
use ryo_language::{LanguageConnection, Relation};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::{collections::BTreeSet, marker::PhantomData, path::Path};

/// A relation with its independent row oracle compiled from the pinned artifact.
trait Fixture {
    /// Independent selector for this fixture.
    const OPERATION: OperationId;
    /// Typed relation registered by the production provider.
    const RELATION: Relation;
    /// The exact independently authored Rust fixture used by the compiled oracle.
    const EXPECTED: &'static [u8];
}

/// Public provider port, verified input bytes and fixture path lent to this invocation.
struct Input {
    /// Production provider composed with the scoped recorder.
    linked: LanguageConnection,
    /// Digest-checked provider source.
    bytes: Vec<u8>,
    /// Logical file name used by the row oracle.
    shown: String,
    /// Relation selected for this capture.
    relation: Relation,
}

/// Run only this fixture's relation through the root-injected measurement adapter.
struct Fill<F>(PhantomData<F>);

impl<F: Fixture> ReplayCase<RecordingKit> for Fill<F> {
    const OPERATION: OperationId = F::OPERATION;
    type Prepared = Input;
    type Expected = Vec<Vec<Cell>>;
    type Output<'a> = Result<Vec<Vec<Cell>>, String>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Input, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")? != F::EXPECTED {
            return Err(ReplayError::new(
                "compiled provider oracle differs from the captured expected.rs",
            ));
        }
        let fixture = catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == F::RELATION)
            .ok_or_else(|| ReplayError::new("missing relation fixture"))?;
        let linked =
            ryo_json::linked(kit.component()).map_err(|err| ReplayError::new(err.to_string()))?;
        let prepared = Input {
            linked,
            bytes: capture.file(fixture.input_name)?.to_vec(),
            shown: format!("{}/{}", fixture.expected.relation, fixture.input_name),
            relation: fixture.relation,
        };
        Ok(Preparation {
            prepared,
            expected: fixture.expected.rows,
        })
    }
    fn run(state: &mut Input) -> Self::Output<'_> {
        read_catalog_fixture(
            &state.linked,
            state.relation,
            &state.shown,
            &state.bytes,
            &mut BTreeSet::new(),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "decoded-rows",
            match actual {
                Ok(rows) if rows == *expected => Ok(()),
                Ok(rows) => Err(ReplayError::new(format!(
                    "expected {expected:?}, got {rows:?}"
                ))),
                Err(reason) => Err(ReplayError::new(reason)),
            },
        );
    }
}

/// Register the per-relation captures from the same source files used by conformance.
macro_rules! selections {
    ($( $relation:ident => $folder:literal ),+) => {
        $(
            struct $relation;
            impl Fixture for $relation {
                const OPERATION: OperationId = OperationId::new(concat!("fill.", $folder));
                const RELATION: Relation = Relation::$relation;
                const EXPECTED: &'static [u8] = include_bytes!(concat!("../fixtures/relations/", $folder, "/expected.rs"));
            }
        )+
        pub(super) fn run(manifest_dir: &str) -> Result<(), ReplayError> {
            let root = Path::new(manifest_dir).join("tests/fixtures/relations");
            let mut suite = Suite::from_env(std::io::stdout())?;
            $( suite.run::<Fill<$relation>>(root.join($folder).join("case.toml"))?; )+
            suite.finish()
        }
    }
}

selections!(
    Comment => "comment",
    Entry => "entry",
    Mapping => "mapping",
    SequenceElement => "sequence_element",
    SourceLocation => "source_location",
    StringLiteral => "string_literal",
    SyntaxError => "syntax_error"
);
