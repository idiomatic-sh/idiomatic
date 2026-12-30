//! Replay the captured top-level `PatternLowerServicePort` operations and verify answers.

use instrumentation::Off;
use ryo_plan::pattern_lower::{
    factory as lower_factory,
    interface::PatternLowerServicePort,
    types::{ConditionEnv, RuleDefs, ScalarDomain},
};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::factory as lowerer_factory,
    types::{CaptureMode, MatchPlan, PatternFault},
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, KindVocabulary,
    KindWord, LanguageName, MultiValuedFields, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::{PatternLibrary, WrittenValue};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;

/// Independently selected replay for `PatternLowerServicePort`.
pub(crate) struct PatternLowerReplay;

impl ReplayCase<RecordingKit> for PatternLowerReplay {
    const OPERATION: OperationId = OperationId::new("plan.pattern_lower");
    type Prepared = (String, KindVocabulary, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<MatchPlan, PatternFault>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("rule.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim()
            .to_owned();
        let oracle = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim();
        Ok(Preparation {
            prepared: (
                source,
                KindVocabulary {
                    grammar: Vec::new(),
                    roots: Vec::new(),
                    language: LanguageName::from(String::from("unit")),
                    kinds: vec![KindWord::from(String::from("root"))],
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
        let tokens = ryo_ryoql::query_tokens::factory::new(Off);
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
        let rule = parser
            .parse(state.0.as_str().into())
            .map_err(PatternFault::Syntax)?;
        let svc = lower_factory::new(lowerer_factory::new(Off), state.2.clone());
        let capabilities = ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::MayBeSynthetic,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
        };
        let mut plan =
            PatternLowerServicePort::lower_rule(&svc, &rule, &state.1, Count(1), capabilities)?;
        debug_assert!(plan.alternatives.is_empty(), "expected one compiled clause");
        let finalize_names = vec![WordText::from("x")];
        plan.first = PatternLowerServicePort::finalize_clause(
            &svc,
            plan.first,
            finalize_names,
            &state.1,
            Count(1),
            MultiValuedFields::EMPTY,
        )?;

        let defs = RuleDefs {
            patterns: &rule.patterns,
            steps: &rule.steps,
            consts: &rule.consts,
        };
        let bound = PatternLowerServicePort::bind_clause_set(
            &svc,
            defs,
            &rule.first,
            &[],
            &state.1,
            Count(1),
            MultiValuedFields::EMPTY,
        )?;
        if let Some(first_bound) = bound.0.first() {
            PatternLowerServicePort::check_descendant_scans(
                &svc,
                &first_bound.matcher.root,
                &state.1,
                MultiValuedFields::EMPTY,
            )?;
        }
        let mut names = vec![WordText::from("x")];
        let aliases = BTreeMap::new();
        let mut env = ConditionEnv {
            names: &mut names,
            aliases: &aliases,
            consts: &[],
            vocabulary: &state.1,
            node_count: Count(1),
        };
        let slot = PatternLowerServicePort::resolve_slot(&svc, &WordText::from("x"), &mut env)?;
        debug_assert_eq!(slot, Count(0), "expected projected slot 0");
        let scalar = PatternLowerServicePort::lower_extract_scalar(
            &svc,
            &WrittenValue::Bytes(WordText::from("abc")),
            &mut env,
        )?;
        debug_assert_eq!(scalar.domain, ScalarDomain::Text, "expected text scalar");
        Ok(plan)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = actual.is_ok_and(|plan| {
            plan.first.root.capture == CaptureMode::Project
                && matches!(
                    plan.first.root.kinds.as_slice(),
                    [kind] if usize::from(u16::from(*kind)) == *expected
                )
        });
        checks.check(
            "pattern_lower",
            if correct {
                Ok(())
            } else {
                Err(ReplayError::new("unexpected pattern lower output"))
            },
        );
    }
}
