//! Replay the captured `PatternLowerServicePort` operations.

use instrumentation::Off;
use ryo_plan::pattern_lower::{factory as lower_factory, interface::PatternLowerServicePort};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::factory as lowerer_factory,
    types::{
        CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
        PatternFault, SlotNames, StructuralMatch, StructuralTest,
    },
};
use ryo_relations::description::types::{
    KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields, WordText,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Independently selected replay for `PatternLowerServicePort`.
pub(crate) struct PatternLowerReplay;

impl ReplayCase<RecordingKit> for PatternLowerReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_lower");
    type Prepared = (KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, PatternFault>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let kind = str::from_utf8(capture.file("kind.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        Ok(Preparation {
            prepared: (
                KindVocabulary {
                    grammar: Vec::new(),
                    roots: Vec::new(),
                    language: LanguageName::from(String::from("unit")),
                    kinds: vec![KindWord::from(kind)],
                    fields: Vec::new(),
                    fixed: Vec::new(),
                },
                kit,
            ),
            expected: oracle
                .parse::<usize>()
                .map_err(|error| ReplayError::new(error.to_string()))?,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let svc = lower_factory::new(lowerer_factory::new(Off), state.1.clone());
        let clause = MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KindBits::from(0_u16)],
                line_spatial: LineSpatialFilter::Any,
                tests: vec![StructuralTest::Source(WordText::from("abc"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        };
        let finalized = PatternLowerServicePort::finalize_clause(
            &svc,
            clause.clone(),
            SlotNames(vec![WordText::from("x")]),
            &state.0,
            Count(1_usize),
            MultiValuedFields::EMPTY,
        )?;
        let pinned_finalized = PatternLowerServicePort::finalize_clause_with_pinned(
            &svc,
            clause,
            SlotNames(vec![WordText::from("x")]),
            &state.0,
            Count(1_usize),
            MultiValuedFields::EMPTY,
            &[],
        )?;
        PatternLowerServicePort::check_descendant_scans(
            &svc,
            &pinned_finalized.root,
            &state.0,
            MultiValuedFields::EMPTY,
        )?;
        Ok(usize::from(finalized.root.capture == CaptureMode::Project))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "pattern_lower",
            if actual == Ok(*expected) {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected pattern lower output"))
            },
        );
    }
}
