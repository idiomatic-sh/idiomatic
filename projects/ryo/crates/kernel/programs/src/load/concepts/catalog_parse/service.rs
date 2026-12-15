//! Parse compatible catalogs and rule texts at most once per load.
use super::types::{ParsedLoad, RuleOrderEntry};
use crate::load::types::{ProgramsCount, ProgramsPoint};
use ryo_ryoql::{Parse, ParsedModules, QueryModuleCatalog, UnreadFragment};

use crate::load::constants::MISSING_QUERY_MESSAGE;
use crate::load::types::{LinkedLanguage, LoadRequest, RuleRefusal, RuleSource};
use ryo_operators::{ParameterName, PlanConstant, RuleOrdinal};
use ryo_plan::{
    lower::errors::PlanError,
    lower::types::{
        DeclaredShape, PackPrograms, PackRule, PlanLoweringError, RuleContext, WrittenText,
    },
};
use ryo_relations::description::types::RelationName;
use ryo_ryoql::{QuerySourceId, QueryView, RuleProgram, RuleText, UnreadQuery};
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Whether a rule's source text carries a non-blank query body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuleTextState {
    /// Missing or whitespace-only query text.
    Blank,
    /// Non-empty written query text.
    Written,
}

/// Non-blank rules extracted from one pack ready for a single batched `Parse::rules` call.
pub(crate) struct RulesToParse<'a> {
    /// Source descriptors in request order.
    pub rules: Vec<&'a RuleSource<'a>>,
    /// Borrowed texts matching `rules` one-for-one.
    pub texts: Vec<&'a RuleText>,
}

/// Check whether a rule's source text is missing or blank.
pub(crate) fn classify_rule_text(text: &RuleText) -> RuleTextState {
    match text {
        RuleText::Missing => RuleTextState::Blank,
        RuleText::Written(written) => {
            if <&str>::from(ryo_ryoql::ryo_ql_syntax::service::query_text_text(written))
                .trim()
                .is_empty()
            {
                RuleTextState::Blank
            } else {
                RuleTextState::Written
            }
        }
    }
}

/// Build an unread-query refusal from a parser message.
pub(crate) fn unread_refusal(message: WrittenText) -> RuleRefusal {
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
pub(crate) fn pack_rule(source: &RuleSource<'_>, program: RuleProgram) -> PackRule {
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
pub(crate) fn observed_producers(request: &LoadRequest<'_>) -> HashSet<RuleOrdinal> {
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
pub(crate) fn partition_pack_rules<'a>(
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

/// Record parsed and unread rule programs returned by `Parse::rules` into `target` and `pre_refused`.
pub(crate) fn record_parsed_rules(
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

/// Merge linked language declarations by name, dropping names whose shapes disagree.
pub(crate) fn merge_declared_shapes(languages: &[LinkedLanguage]) -> Vec<DeclaredShape> {
    let mut merged: Vec<DeclaredShape> = Vec::new();
    let mut by_name: HashMap<&RelationName, Count> = HashMap::new();
    let mut conflicted: HashSet<&RelationName> = HashSet::new();
    for language in languages {
        for declared in &language.declares {
            if conflicted.contains(&declared.name) {
                continue;
            }
            if let Some(&position) = by_name.get(&declared.name) {
                if let Some(existing) = merged.get(usize::from(position))
                    && existing.shape != declared.shape
                {
                    let _inserted = conflicted.insert(&declared.name);
                }
            } else {
                let position = Count::from(merged.len());
                let _prev = by_name.insert(&declared.name, position);
                merged.push(declared.clone());
            }
        }
    }
    if !conflicted.is_empty() {
        merged.retain(|declared| !conflicted.contains(&declared.name));
    }
    merged
}

/// Loads each distinct catalog once and retains rule order across packs.
#[derive(Debug)]
pub(crate) struct CatalogParser<P, I> {
    /// Parser chosen by the application.
    parse: P,
    /// Recorder shared with the load service.
    instruments: I,
}
impl<P: Parse, I: instrumentation::Instruments> CatalogParser<P, I> {
    /// Bind the parser and recorder for this loader.
    pub(crate) const fn new(parse: P, instruments: I) -> Self {
        Self { parse, instruments }
    }

    /// Parse each distinct catalog once and each non-blank rule once, grouping by compatible catalog.
    pub(crate) fn parse_packs(&self, request: &LoadRequest<'_>) -> ParsedLoad {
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
            &ProgramsCount::rows(Count::from(order.len()), Count::from(parsed_count)),
        );
        ParsedLoad {
            packs,
            pre_refused,
            order,
        }
    }
}
