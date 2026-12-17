//! Parse compatible catalogs and rule texts at most once per load.
use super::interface::CatalogParseServicePort;
use super::types::{ParsedLoad, RuleOrderEntry};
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
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::parse::types::UnreadFragment;
use ryo_ryoql::parse::types::UnreadQuery;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Whether a rule's source text carries a non-blank query body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleTextState {
    /// Missing or whitespace-only query text.
    Blank,
    /// Non-empty written query text.
    Written,
}

/// Non-blank rules extracted from one pack ready for a single batched `ParseServicePort::rules` call.
struct RulesToParse<'a> {
    /// Source descriptors in request order.
    rules: Vec<&'a RuleSource<'a>>,
    /// Borrowed texts matching `rules` one-for-one.
    texts: Vec<&'a RuleText>,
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
    let _previous = parameters.insert(source.rule.clone(), bound);
    RuleContext {
        parameters,
        tables: source.tables.to_vec(),
        observations: source.observes.to_vec(),
    }
}

/// Build a [`PackRule`] from a rule source and its parsed or unread program.
fn pack_rule(source: &RuleSource<'_>, program: RuleProgram) -> PackRule {
    let rule_text = source.rule.to_string();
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
    producers: &HashSet<RuleOrdinal>,
    target: &mut PackPrograms,
    pre_refused: &mut HashMap<RuleOrdinal, RuleRefusal>,
) -> RulesToParse<'a> {
    let mut to_parse_rules = Vec::new();
    let mut to_parse_texts = Vec::new();
    for rule in rules {
        match classify_rule_text(rule.text) {
            RuleTextState::Blank => {
                let refusal = unread_refusal(WrittenText::from(MISSING_QUERY_MESSAGE.to_owned()));
                let _prev = pre_refused.insert(rule.ordinal, refusal);
                if producers.contains(&rule.ordinal) {
                    target.rules.push(pack_rule(
                        rule,
                        RuleProgram::Unread(UnreadQuery::from(MISSING_QUERY_MESSAGE.to_owned())),
                    ));
                }
            }
            RuleTextState::Written => {
                to_parse_rules.push(rule);
                to_parse_texts.push(rule.text);
            }
        }
    }
    RulesToParse {
        rules: to_parse_rules,
        texts: to_parse_texts,
    }
}

/// Record parsed and unread rule programs returned by `ParseServicePort::rules` into `target` and `pre_refused`.
fn record_parsed_rules(
    rules: &[&RuleSource<'_>],
    programs: Vec<RuleProgram>,
    producers: &HashSet<RuleOrdinal>,
    target: &mut PackPrograms,
    pre_refused: &mut HashMap<RuleOrdinal, RuleRefusal>,
) -> Count {
    let mut parsed_count = 0_usize;
    let mut iter = programs.into_iter();
    for &rule in rules {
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
                if producers.contains(&rule.ordinal) {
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
        let producers = observed_producers(request);
        let mut order = Vec::new();
        let mut pre_refused: HashMap<RuleOrdinal, RuleRefusal> = HashMap::new();
        let mut catalog_cache: HashMap<&QueryModuleCatalog, Result<ParsedModules, UnreadFragment>> =
            HashMap::new();
        let mut catalog_positions: HashMap<&QueryModuleCatalog, Count> = HashMap::new();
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
            let fragments = if let Some(cached) = catalog_cache.get(pack.modules) {
                cached.clone()
            } else {
                let parsed = self.parse.modules(pack.modules);
                let _prev = catalog_cache.insert(pack.modules, parsed.clone());
                parsed
            };
            let parsed_modules = match fragments {
                Ok(modules) => modules,
                Err(unread) => {
                    for rule in pack.rules {
                        let _prev =
                            pre_refused.insert(rule.ordinal, RuleRefusal::Module(unread.clone()));
                    }
                    continue;
                }
            };
            let pack_index = if let Some(existing) = catalog_positions.get(pack.modules).copied() {
                existing
            } else {
                let index = Count::from(packs.len());
                packs.push(PackPrograms {
                    rules: Vec::new(),
                    fragments: parsed_modules,
                });
                let _prev = catalog_positions.insert(pack.modules, index);
                index
            };
            if let Some(target) = packs.get_mut(usize::from(pack_index)) {
                let to_parse =
                    partition_pack_rules(pack.rules, &producers, target, &mut pre_refused);
                if !to_parse.texts.is_empty() {
                    let parsed_programs = self.parse.rules(&to_parse.texts);
                    let added = record_parsed_rules(
                        &to_parse.rules,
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
            pre_refused,
            order,
        }
    }
}
