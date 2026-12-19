//! Shared minimal loader double used by integration tests and replay benchmarks.
use super::{catalog, plan};
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::{PreparedProgram, RuleOrdinal, StepScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, ProgramParts, Programs, RefusedRule, RuleCoverage,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::parse::types::RuleText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Self-contained [`LoadServicePort`] lowering `line_count` / `cross_file` rules and refusing `???`.
#[derive(Clone, Debug, Default)]
pub(crate) struct IntegrationProgramsLoad {
    /// Total `load` calls observed.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl IntegrationProgramsLoad {
    /// Builds a loader with zero recorded calls.
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

/// Wraps a prepared rule program into an admitted [`LoadEntry`].
fn admitted_entry(rule: RuleOrdinal, plan: PreparedProgram, is_cross: bool) -> LoadEntry {
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan,
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: vec![(
                BindingSlice::Ordinary,
                RuleCoverage {
                    emit: if is_cross {
                        StepScope::CrossFile
                    } else {
                        StepScope::PerFile
                    },
                    frontiers: Box::new([]),
                    reads: Box::new([]),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    }
}

/// Classifies requested pack rules into planned rules and immediate refusals.
fn partition_requested_rules(
    request: &LoadRequest<'_>,
) -> (Vec<PlannedRule>, Vec<LoadEntry>, Vec<RefusedRule>) {
    let mut planned_rules = Vec::new();
    let mut entries = Vec::new();
    let mut refused = Vec::new();
    for pack in request.packs {
        for rule in pack.rules {
            let text = match rule.text {
                RuleText::Written(src) => format!("{src:?}"),
                RuleText::Missing => "???".to_owned(),
            };
            if text.contains("???") {
                let refusal = RuleRefusal::UnknownRelation {
                    name: RelationName::from("broken".to_owned()),
                };
                refused.push(RefusedRule {
                    rule: rule.ordinal,
                    refusal: refusal.clone(),
                });
                entries.push(LoadEntry {
                    rule: rule.ordinal,
                    result: Err(refusal),
                });
                continue;
            }
            let is_cross = text.contains("cross_file");
            planned_rules.push(PlannedRule {
                rule: rule.ordinal,
                steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
                emit: RuleEmit::Written(PlanEmit {
                    step: StepNumber::from(0_usize),
                    subject: EmitSubject::from("lines".to_owned()),
                    key: vec![ColumnName::from("lines".to_owned())],
                    subject_column: ColumnNumber::from(0_u32),
                }),
                cut: if is_cross {
                    RuleCut::ProjectOnly
                } else {
                    RuleCut::FileLocal
                },
                slice: RuleSlice::Unsliced,
                scopes: vec![if is_cross {
                    StepScope::CrossFile
                } else {
                    StepScope::PerFile
                }],
            });
        }
    }
    (planned_rules, entries, refused)
}

impl LoadServicePort for IntegrationProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let words = catalog::dictionaries(Off);
        let lower = plan::lower(Off);
        let prepare = plan::prepare(words.clone(), Off);
        let mut dict = words.layer(&FrozenDictionary::default());
        let _empty = words.intern(&mut dict, TextBytes::from(&[][..]));
        let absent = words.reserve(&mut dict, TextBytes::from(&[][..]));

        let base_shape = Shape::from(vec![ShapeColumn {
            name: ColumnName::from("lines".to_owned()),
            kind: CellKind::Number,
        }]);
        let relations = vec![PlanRelation {
            name: RelationName::from("filesystem.line-count".to_owned()),
            source: RelationSource::Catalog(Relation::FilesystemLineCount),
            shape: base_shape,
        }];

        let (planned_rules, mut entries, refused) = partition_requested_rules(&request);

        let indices = planned_rules
            .iter()
            .enumerate()
            .map(|(ix, planned)| (planned.rule, Count::from(ix)))
            .collect();
        let plan_obj = Plan {
            indices,
            relations,
            rules: planned_rules,
            unplanned: Vec::new(),
        };

        for planned in &plan_obj.rules {
            let worker = [WorkerRule {
                rule: planned.rule,
                given: Vec::new(),
                binding: BindingNumber(Count::from(0_usize)),
                slice: BindingSlice::Ordinary,
            }];
            let graph = lower.logical(&plan_obj, &worker);
            let inputs = LogicalInputs::from(&graph);
            let logical = lower.program(&inputs);
            let Ok(prepared) = prepare.prepare(&logical, &[], &mut dict) else {
                entries.push(LoadEntry {
                    rule: planned.rule,
                    result: Err(RuleRefusal::UnknownRelation {
                        name: RelationName::from("prepare_failed".to_owned()),
                    }),
                });
                continue;
            };
            let is_cross = matches!(planned.cut, RuleCut::ProjectOnly);
            entries.push(admitted_entry(planned.rule, prepared, is_cross));
        }

        let frozen = words.freeze(dict);
        LoadedRules {
            programs: Programs::from(ProgramParts {
                symbols: frozen,
                absent,
                catalogs: vec![plan_obj],
                rules: entries,
            }),
            refused,
        }
    }
}
