//! Parse compatible catalogs and rule texts at most once per load.
use super::interface::CatalogParseServicePort;
use super::types::{ParsedLoad, PreRefusedRules, RuleOrderEntry};
use crate::load::constants::MISSING_QUERY_MESSAGE;
use crate::load::errors::RuleRefusal;
use crate::load::types::LoadRequest;
use crate::load::types::ProgramsPoint;
use crate::load::types::RowCounts;
use crate::load::types::RuleSource;
use instrumentation::Instruments;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::errors::PlanLoweringError;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::types::PackPrograms;
use ryo_plan::lower::types::PackRule;
use ryo_plan::lower::types::RuleContext;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RulePrograms;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::parse::types::UnreadFragment;
use ryo_ryoql::parse::types::UnreadQuery;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::Count;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// Whether a rule's source text carries a non-blank query body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleTextState {
    /// Missing or whitespace-only query text.
    Blank,
    /// Non-empty written query text.
    Written,
}

/// Check whether a rule's source text is missing or blank.
fn classify_rule_text(text: &RuleText) -> RuleTextState {
    match text {
        RuleText::Missing => RuleTextState::Blank,
        RuleText::Written(written) => {
            if written.as_ref().trim().is_empty() {
                RuleTextState::Blank
            } else {
                RuleTextState::Written
            }
        }
    }
}

/// Build an unread-query refusal from a parser message.
fn unread_refusal(message: WrittenText) -> RuleRefusal {
    RuleRefusal::Plan(PlanError::Unplanned(PlanLoweringError::Unread(message)))
}

/// Build a [`RuleContext`] carrying one rule's parameters, tables, and observations.
fn rule_context(source: &RuleSource<'_>) -> RuleContext {
    let mut parameters = BTreeMap::new();
    let bound: BTreeMap<ParameterName, PlanConstant> = source
        .parameters
        .iter()
        .map(|parameter| (parameter.name.clone(), parameter.value.clone()))
        .collect();
    // Missing parameters are represented by an empty context. Avoid duplicating the id
    // and allocating a tree node for a rule with no arguments.
    if !bound.is_empty() {
        let _previous = parameters.insert(source.rule.clone(), bound);
    }
    RuleContext {
        parameters,
        tables: source.tables.to_vec(),
        observations: source.observes.to_vec(),
    }
}

/// Build a [`PackRule`] from a rule source and its parsed or unread program.
fn rule_builder() -> impl FnMut(&RuleSource<'_>, RuleProgram) -> PackRule {
    // RuleId provides Display. Reuse the formatting allocation across the pack.
    let mut rule_text = String::new();
    move |source, program| {
        rule_text.clear();
        assert!(
            write!(rule_text, "{}", source.rule).is_ok(),
            "format rule identifier"
        );
        let source_id = QuerySourceId::from(QueryView::from(rule_text.as_str()));
        PackRule {
            rule: source.rule.clone(),
            source: source_id,
            program,
            role: source.role,
            ordinal: source.ordinal,
            context: rule_context(source),
        }
    }
}

/// Lazily index observed sources only after a missing or unread query.
struct ProducerIndex<'a> {
    /// Packs in this load.
    request: &'a LoadRequest<'a>,
    /// Ordinals required by consumers, computed at most once.
    ordinals: OnceCell<HashSet<RuleOrdinal>>,
}

/// Collect ordinals referenced as observation producers anywhere in the load.
fn observed_producers(request: &LoadRequest<'_>) -> HashSet<RuleOrdinal> {
    let mut producers = HashSet::new();
    for pack in request.packs {
        for rule in pack.rules {
            for observation in rule.observes {
                for producer in &observation.producers {
                    let _inserted = producers.insert(producer.rule);
                }
            }
        }
    }
    producers
}

/// Separate blank rules (pre-refused immediately) from non-blank rules requiring parsing.
fn partition_pack_rules<'a>(
    rules: &'a [RuleSource<'a>],
    producers: &ProducerIndex<'_>,
    target: &mut PackPrograms,
    pre_refused: &mut HashMap<RuleOrdinal, RuleRefusal>,
) -> Vec<&'a RuleText> {
    let mut pack_rule = rule_builder();
    let mut to_parse_texts = Vec::new();
    for rule in rules {
        match classify_rule_text(rule.text) {
            RuleTextState::Blank => {
                let refusal = unread_refusal(WrittenText::from(MISSING_QUERY_MESSAGE.to_owned()));
                let _prev = pre_refused.insert(rule.ordinal, refusal);
                if producers
                    .ordinals
                    .get_or_init(|| observed_producers(producers.request))
                    .contains(&rule.ordinal)
                {
                    target.rules.push(pack_rule(
                        rule,
                        RuleProgram::Unread(UnreadQuery::from(MISSING_QUERY_MESSAGE.to_owned())),
                    ));
                }
            }
            RuleTextState::Written => {
                to_parse_texts.push(rule.text);
            }
        }
    }
    to_parse_texts
}

/// Record parsed and unread rule programs returned by `ParseServicePort::rules` into `target` and `pre_refused`.
fn record_parsed_rules(
    rules: &[RuleSource<'_>],
    programs: RulePrograms,
    producers: &ProducerIndex<'_>,
    target: &mut PackPrograms,
    pre_refused: &mut HashMap<RuleOrdinal, RuleRefusal>,
) -> Count {
    let mut pack_rule = rule_builder();
    let mut parsed_count = 0_usize;
    let mut iter = programs.0.into_iter();
    for rule in rules
        .iter()
        .filter(|rule| classify_rule_text(rule.text) == RuleTextState::Written)
    {
        let program = iter.next().unwrap_or_else(|| {
            RuleProgram::Unread(UnreadQuery::from(MISSING_QUERY_MESSAGE.to_owned()))
        });
        match program {
            RuleProgram::Parsed(shared) => {
                parsed_count += 1;
                target
                    .rules
                    .push(pack_rule(rule, RuleProgram::Parsed(shared)));
            }
            RuleProgram::Unread(unread) => {
                let message = WrittenText::from(String::from(unread.clone()));
                let _prev = pre_refused.insert(rule.ordinal, unread_refusal(message));
                if producers
                    .ordinals
                    .get_or_init(|| observed_producers(producers.request))
                    .contains(&rule.ordinal)
                {
                    target
                        .rules
                        .push(pack_rule(rule, RuleProgram::Unread(unread)));
                }
            }
        }
    }
    Count::from(parsed_count)
}

/// Loads each distinct catalog once and retains rule order across packs.
#[derive(Debug)]
pub(super) struct CatalogParseService<P, I> {
    /// Parser chosen by the application.
    parse: P,
    /// Recorder shared with the load service.
    instruments: I,
}
impl<P: ParseServicePort, I: Instruments> CatalogParseService<P, I> {
    /// Bind the parser and recorder for this loader.
    pub(super) fn new(parse: P, instruments: I) -> Self {
        Self { parse, instruments }
    }
}
impl<P: ParseServicePort, I: Instruments> CatalogParseServicePort for CatalogParseService<P, I> {
    /// Parse each distinct catalog once and each non-blank rule once, grouping by compatible catalog.
    fn parse_packs(&self, request: &LoadRequest<'_>) -> ParsedLoad {
        let start = self.instruments.enter(ProgramsPoint::LoadParse.into());
        // Only unread rules need to look up observation producers.
        let producers = ProducerIndex {
            request,
            ordinals: OnceCell::new(),
        };
        let mut order = Vec::new();
        let mut pre_refused: HashMap<RuleOrdinal, RuleRefusal> = HashMap::new();
        let mut positions: HashMap<&QueryModuleCatalog, Result<Count, UnreadFragment>> =
            HashMap::new();
        let mut packs: Vec<PackPrograms> = Vec::new();
        let mut parsed_count = 0_usize;

        for pack in request.packs {
            for rule in pack.rules {
                order.push(RuleOrderEntry {
                    ordinal: rule.ordinal,
                    role: rule.role,
                });
            }
            if pack.rules.is_empty() {
                continue;
            }
            // Each parsed catalog lives in its final pack. Subsequent uses need only the
            // position, including when there are no readable rules in the first batch.
            let position = positions.entry(pack.modules).or_insert_with(|| {
                self.parse.modules(pack.modules).map(|fragments| {
                    let index = Count::from(packs.len());
                    packs.push(PackPrograms {
                        rules: Vec::new(),
                        fragments,
                    });
                    index
                })
            });
            let pack_index = match position {
                Ok(index) => *index,
                Err(unread) => {
                    for rule in pack.rules {
                        let _prev =
                            pre_refused.insert(rule.ordinal, RuleRefusal::Module(unread.clone()));
                    }
                    continue;
                }
            };
            if let Some(target) = packs.get_mut(usize::from(pack_index)) {
                let to_parse =
                    partition_pack_rules(pack.rules, &producers, target, &mut pre_refused);
                if !to_parse.is_empty() {
                    let parsed_programs = self.parse.rules(&to_parse);
                    let added = record_parsed_rules(
                        pack.rules,
                        parsed_programs,
                        &producers,
                        target,
                        &mut pre_refused,
                    );
                    parsed_count += usize::from(added);
                }
            }
        }
        packs.retain(|pack| !pack.rules.is_empty());
        self.instruments.leave(
            start,
            &RowCounts::from((Count::from(order.len()), Count::from(parsed_count))).0,
        );
        ParsedLoad {
            packs,
            pre_refused: PreRefusedRules(pre_refused),
            order,
        }
    }
}
