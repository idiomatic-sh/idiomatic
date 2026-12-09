//! Pack parsing, module catalog deduplication, and declared shape merging.

use super::types::{ParsedLoad, RuleOrderEntry};
use crate::load::constants::MISSING_QUERY_MESSAGE;
use crate::load::types::{LinkedLanguage, LoadRequest, RuleRefusal, RuleSource};
use ryo_operators::{ParameterName, PlanConstant, RuleOrdinal};
use ryo_plan::{
    DeclaredShape, PackPrograms, PackRule, PlanError, PlanLoweringError, RuleContext, WrittenText,
};
use ryo_relations::RelationName;
use ryo_ryoql::{
    ParsedModules, QueryModuleCatalog, QuerySourceId, QueryView, RuleProgram, RuleText,
    UnreadFragment, UnreadQuery,
};
use ryo_table::Count;
use std::collections::{BTreeMap, HashMap, HashSet};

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
            if <&str>::from(ryo_ryoql::syntax::service::query_text_text(written))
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

/// Parse one pack's rules, bypassing parser calls for blank texts.
fn parse_pack_rules(
    rules: &[RuleSource<'_>],
    producers: &HashSet<RuleOrdinal>,
    target: &mut PackPrograms,
    pre_refused: &mut HashMap<RuleOrdinal, RuleRefusal>,
    parse_rules: &impl Fn(&[&RuleText]) -> Vec<RuleProgram>,
) -> Count {
    let mut parsed_count = 0_usize;
    let mut to_parse_rules: Vec<&RuleSource<'_>> = Vec::new();
    let mut to_parse_texts: Vec<&RuleText> = Vec::new();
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
    if !to_parse_texts.is_empty() {
        let mut programs = parse_rules(&to_parse_texts).into_iter();
        for rule in to_parse_rules {
            let program = programs.next().unwrap_or_else(|| {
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
    }
    Count::from(parsed_count)
}

/// Parse each distinct catalog once and each non-blank rule once, grouping by compatible catalog.
pub(crate) fn parse_packs(
    request: &LoadRequest<'_>,
    read_modules: &impl Fn(&QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment>,
    parse_rules: &impl Fn(&[&RuleText]) -> Vec<RuleProgram>,
) -> ParsedLoad {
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
            let parsed = read_modules(pack.modules);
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
            let added = parse_pack_rules(
                pack.rules,
                &producers,
                target,
                &mut pre_refused,
                parse_rules,
            );
            parsed_count += usize::from(added);
        }
    }
    packs.retain(|pack| !pack.rules.is_empty());
    ParsedLoad {
        packs,
        pre_refused,
        order,
        parsed_count: Count::from(parsed_count),
    }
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
