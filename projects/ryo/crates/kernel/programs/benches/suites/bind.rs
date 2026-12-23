//! Replay and growth benchmarks for [`ryo_programs::bind::interface::BindServicePort`].
use crate::composition::BindParts;
use crate::fixtures;
use crate::fixtures::format_cut;
use divan::Bencher;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::steps::types::RelationInput;
use ryo_plan::lower::types::WorkerRule;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindLanguage;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundCrossingsView;
use ryo_programs::bind::types::BoundCutView;
use ryo_programs::bind::types::BoundEmitView;
use ryo_programs::bind::types::BoundInputView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_programs::bind::types::InputSource;
use ryo_programs::bind::types::TreeNeed;
use ryo_programs::load::types::ProgramSymbolsView;

use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RelationSupply;
use ryo_programs::load::types::Supply;
use ryo_programs::selection::interface::SelectionServicePort as _;

use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::description::types::LanguageName;
use ryo_replay::Capture;
use ryo_replay::ComponentKit;
use ryo_replay::Counterexample;
use ryo_replay::OperationId;
use ryo_replay::OracleChecks;
use ryo_replay::Preparation;
use ryo_replay::RecordingKit;
use ryo_replay::ReplayCase;
use ryo_replay::ReplayError;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use std::marker::PhantomData;

/// Construct the production `BindServicePort` over measuring adapter `kit`.
pub(crate) fn build_binder<I>(kit: I) -> impl BindServicePort
where
    I: Instruments,
{
    let prepare = crate::prepare::preparation(crate::composition::symbols(Off), Off);
    crate::composition::bind(BindParts {
        lower: fixtures::build_lower(),
        prepare,
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(kit.clone()),
        instruments: kit,
    })
    .binder()
}

/// Build a synthetic linked language supplying `Relation::Function` for growth benchmarks.
fn bench_language() -> LinkedLanguage {
    LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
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
            crate::composition::symbols(Off).seeded(ProgramSymbolsView::from(&loaded.programs).0)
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
            let name: &str = crate::graph::relations(Off).name(*relation).into();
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
                dictionary: crate::composition::symbols(Off)
                    .seeded(ProgramSymbolsView::from(&loaded.programs).0),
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
            match BoundReadsView::from((&actual, worker.binding)).0 {
                Ok(rule_reads) => {
                    accepted += 1;
                    let filled = rule_reads
                        .filled
                        .iter()
                        .map(|entry| {
                            let rel: &str =
                                crate::graph::relations(Off).name(entry.relation).into();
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

                    let (Ok(cut), Ok(rule_emit), Ok(crossings)) = (
                        BoundCutView::from((&actual, worker.binding)).0,
                        BoundEmitView::from((&actual, worker.binding)).0,
                        BoundCrossingsView::from((&actual, worker.binding)).0,
                    ) else {
                        rules_found.push(format!("missing bind metadata for {name}"));
                        continue;
                    };
                    rules_found.push(format!(
                        "BIND_RULE\t{index}\t{name}\tcut={}\tfilled={filled}\tdeclared={declared}\ttree={tree}\thosted={}\tcrossings={}\temit_col={}",
                        format_cut(cut),
                        rule_reads.hosted.len(),
                        crossings.len(),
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
            let source = BoundInputView::from((&actual, slot)).0;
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
