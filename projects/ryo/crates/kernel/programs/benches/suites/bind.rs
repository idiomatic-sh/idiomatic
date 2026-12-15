//! Replay and growth benchmarks for [`ryo_programs::bind::interface::BindServicePort`].
use crate::fixtures;
use crate::fixtures::format_cut;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCatalogService, OperatorItems,
    PrepareService, RelationInput,
};
use ryo_plan::lower::types::WorkerRule;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::BindParts;
use ryo_programs::{
    BindLanguage, BindRequest, BoundPrograms, InputSource, LinkedLanguage, Programs,
    RelationSupply, Supply, TreeNeed, bound_cut, crossings,
};
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{KindVocabulary, LanguageName};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use std::marker::PhantomData;

/// Construct the production `BindServicePort` over measuring adapter `kit`.
pub(crate) fn build_binder<I>(kit: I) -> impl BindServicePort
where
    I: Instruments,
{
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(OperatorItems::all(), Off),
            CompareService::new(FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        ryo_symbols::factory::new(Off),
        Off,
    );
    ryo_programs::factory::new(BindParts {
        lower: fixtures::build_lower(),
        prepare,
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        instruments: kit,
    })
    .binder()
}

/// Build a synthetic linked language supplying `Relation::Function` for growth benchmarks.
fn bench_language() -> LinkedLanguage {
    LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from("alpha".to_owned()),
            kinds: Vec::new(),
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![RelationSupply {
            relation: Relation::Function,
            supply: Supply::Filled,
        }],
        declares: Vec::new(),
    }
}

/// Benchmark `BindServicePort::bind` at `size` attempted bindings.
pub(crate) fn bind_rules(bencher: Bencher<'_, '_>, size: u32) -> Result<(), ReplayError> {
    let generated = fixtures::generate_rules(size)?;
    let service = fixtures::build_loader(Off);
    let loaded = fixtures::run_corpus_load(&service, &generated);
    let binder = build_binder(Off);
    let language = bench_language();
    bencher
        .with_inputs(|| {
            ryo_symbols::factory::new(Off).seeded(ryo_programs::symbols(&loaded.programs))
        })
        .bench_local_refs(|dict| {
            let bound = binder.bind(
                &loaded.programs,
                BindRequest {
                    language: BindLanguage::Claimed(&language),
                    bindings: &generated.workers,
                    kind_words: &[],
                },
                dict,
            );
            divan::black_box(bound)
        });
    Ok(())
}

/// Format a [`TreeNeed`] tag deterministically.
const fn format_tree_need(need: TreeNeed) -> &'static str {
    match need {
        TreeNeed::Fields => "fields",
        TreeNeed::Render => "render",
        TreeNeed::Words => "words",
    }
}

/// Format an [`InputSource`] deterministically.
fn format_input_source(source: &InputSource) -> String {
    match source {
        InputSource::Filled(relation) => {
            let name: &str = CatalogService.name(*relation).into();
            format!("filled:{name}")
        }
        InputSource::Named(name) => format!("named:{}", name.as_ref()),
        InputSource::Project(name) => format!("project:{}", name.as_ref()),
        InputSource::Hosted(number) => format!("hosted:{}", u32::from(*number)),
        InputSource::Absent => String::from("absent"),
    }
}

/// Select one measurement scope while checking all captured binding results.
pub(crate) trait BindTarget {
    /// Manifest operation.
    const OPERATION: OperationId;
    /// Recorder for the selected binding operation.
    type Kit: Instruments;
    /// Install the recorder before invoking production code.
    fn kit(kit: RecordingKit) -> Self::Kit;
}
/// Collect the complete binding operation and its children.
pub(crate) struct FullBind;
impl BindTarget for FullBind {
    const OPERATION: OperationId = OperationId::new("programs.bind");
    type Kit = RecordingKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit
    }
}

/// Replay a binding operation across the four-corpus matrix.
pub(crate) struct BindReplay<I, B>(PhantomData<(I, B)>);

/// Prepared state for one [`BindReplay`] invocation.
pub(crate) struct BindState<B> {
    /// Service under replay bound to the active measuring kit.
    binder: B,
    /// Fresh symbol dictionary seeded outside the measured invocation.
    dictionary: Dictionary,
    /// Preloaded immutable programs prepared outside timing.
    programs: Programs,
    /// Target linked language for the corpus.
    language: LinkedLanguage,
    /// Selected bindings in call order.
    workers: Vec<WorkerRule>,
}

/// Expected oracle rows and binding metadata for [`BindReplay`].
#[derive(Eq, PartialEq)]
pub(crate) struct BindExpected {
    /// Expected `BIND_SUMMARY` lines.
    summary: Vec<String>,
    /// Expected `BIND_RULE` lines.
    rules: Vec<String>,
    /// Expected `BIND_INPUT` lines.
    inputs: Vec<String>,
    /// Selected bindings in call order.
    workers: Vec<WorkerRule>,
    /// Rule names in ordinal order.
    rule_names: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for BindExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        fixtures::change_rule_cut(&mut self.rules)
    }
}

impl<T: BindTarget, B: BindServicePort + 'static> ReplayCase<RecordingKit, B> for BindReplay<T, B> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = BindState<B>;
    type Expected = BindExpected;
    type Output<'a>
        = BoundPrograms
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: B,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = fixtures::load_inputs(capture)?;
        if capture.operation_count(Self::OPERATION)? != 1_u64 {
            return Err(ReplayError::new("expected one programs.bind operation"));
        }
        let service = fixtures::build_loader(Off);
        let loaded = fixtures::run_corpus_load(&service, &inputs);
        if !loaded.refused.is_empty() {
            return Err(ReplayError::new(format!(
                "corpus load refused {} rule(s) during bind setup",
                loaded.refused.len()
            )));
        }
        let expected = BindExpected {
            summary: fixtures::expected_lines(capture, "BIND_SUMMARY\t")?,
            rules: fixtures::expected_lines(capture, "BIND_RULE\t")?,
            inputs: fixtures::expected_lines(capture, "BIND_INPUT\t")?,
            workers: inputs.workers.clone(),
            rule_names: inputs.rule_names,
        };
        Ok(Preparation {
            prepared: BindState {
                binder: kit,
                dictionary: ryo_symbols::factory::new(Off)
                    .seeded(ryo_programs::symbols(&loaded.programs)),
                programs: loaded.programs,
                language: inputs.language,
                workers: inputs.workers,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.binder.bind(
            &state.programs,
            BindRequest {
                language: BindLanguage::Claimed(&state.language),
                bindings: &state.workers,
                kind_words: &[],
            },
            &mut state.dictionary,
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut accepted = 0_usize;
        let mut refused = 0_usize;
        let mut rules_found = Vec::with_capacity(expected.workers.len());
        for (index, worker) in expected.workers.iter().enumerate() {
            let name = expected
                .rule_names
                .get(index)
                .map_or("unknown", String::as_str);
            match ryo_programs::reads(&actual, worker.binding) {
                Ok(rule_reads) => {
                    accepted += 1;
                    let filled = rule_reads
                        .filled
                        .iter()
                        .map(|entry| {
                            let rel: &str = CatalogService.name(entry.relation).into();
                            rel
                        })
                        .collect::<Vec<_>>()
                        .join(",");
                    let declared = rule_reads
                        .declared
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    let tree = rule_reads
                        .tree
                        .iter()
                        .map(|need| format_tree_need(*need))
                        .collect::<Vec<_>>()
                        .join(",");
                    let rule_emit = ryo_programs::bound_emit(&actual, worker.binding);
                    rules_found.push(format!(
                        "BIND_RULE\t{index}\t{name}\tcut={}\tfilled={filled}\tdeclared={declared}\ttree={tree}\thosted={}\tcrossings={}\temit_col={}",
                        format_cut(bound_cut(&actual, worker.binding)),
                        rule_reads.hosted.len(),
                        crossings(&actual, worker.binding).len(),
                        u32::from(rule_emit.subject),
                    ));
                }
                Err(reason) => {
                    refused += 1;
                    rules_found.push(format!("BIND_RULE\t{index}\t{name}\trefused={reason}"));
                }
            }
        }
        let summary_found = vec![format!("BIND_SUMMARY\tbound={accepted}\trefused={refused}")];
        let mut inputs_found = Vec::with_capacity(expected.inputs.len());
        for idx in 0..expected.inputs.len() {
            let slot = RelationInput::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let source = ryo_programs::input(&actual, slot);
            inputs_found.push(format!(
                "BIND_INPUT\t{idx}\t{}",
                format_input_source(&source)
            ));
        }
        fixtures::matches_rows(checks, "bind-summary", &expected.summary, &summary_found);
        fixtures::matches_rows(checks, "bind-rules", &expected.rules, &rules_found);
        fixtures::matches_rows(checks, "bind-inputs", &expected.inputs, &inputs_found);
    }
}

/// Measure merge for a complete binding request.
pub(crate) struct PublishBindings;
impl BindTarget for PublishBindings {
    const OPERATION: OperationId = OperationId::new("programs.publish-bindings");
    type Kit = ComponentKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit.at_point("ryo_programs::bind::concepts::merge::service::publish_entries")
    }
}

/// Measure classification for a complete binding request.
pub(crate) struct ClassifyBindings;
impl BindTarget for ClassifyBindings {
    const OPERATION: OperationId = OperationId::new("programs.classify-bindings");
    type Kit = ComponentKit;
    fn kit(kit: RecordingKit) -> Self::Kit {
        kit.at_point("ryo_programs::bind::concepts::classification::service::classify_bindings")
    }
}
