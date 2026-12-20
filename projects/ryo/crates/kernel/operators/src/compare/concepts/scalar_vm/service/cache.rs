//! Cache maintenance helpers for worker-scoped scalar answer banks.
use crate::compare::constants::{
    DYNAMIC_PATTERN_CACHE_CAP, SOFT_CAP_PAGE_EXCEPTIONS, SOFT_CAP_PAGE_SLOTS, SOFT_CAP_TESTED_PAGES,
};
use crate::compare::schema::DynamicPatternScope;
use crate::compare::types::{
    AnswerBank, BaseSymbolCount, BoundComparison, CachedDynamicPattern, DynamicPatternKey,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextCount};

/// Store a freshly compiled dynamic pattern into `answers` under its bounded base/local map.
pub(super) fn store_dynamic_pattern(
    answers: &mut AnswerBank,
    key: DynamicPatternKey,
    scope: DynamicPatternScope,
    compiled: BoundComparison,
) {
    #[cfg(test)]
    {
        answers.dynamic_compilations.0 += 1;
    }
    let cache = match scope {
        DynamicPatternScope::Base => &mut answers.dynamic_base,
        DynamicPatternScope::Local => &mut answers.dynamic_local,
    };
    if cache.len() >= DYNAMIC_PATTERN_CACHE_CAP {
        cache.clear();
        if scope == DynamicPatternScope::Base {
            answers.dirty_dynamic_base.clear();
        }
    }
    let _previous = cache.insert(
        key,
        CachedDynamicPattern {
            compiled,
            last_file: None,
        },
    );
}

/// Ensure the worker's cached base verdicts belong to `dictionary`'s immutable frozen base.
pub(super) fn sync_base(bank: &mut AnswerBank, dictionary: &Dictionary) {
    let current = dictionary.as_ref();
    if bank
        .base
        .as_ref()
        .is_some_and(|prev| BodyMatch::from((prev, current)) == BodyMatch::Shared)
    {
        return;
    }
    for pages in &mut bank.matchers {
        for slab in [&mut pages.base, &mut pages.local] {
            slab.slots.clear();
            slab.tested.clear();
            slab.exceptions.clear();
            slab.slots.shrink_to(SOFT_CAP_PAGE_SLOTS);
            slab.tested.shrink_to(SOFT_CAP_TESTED_PAGES);
            slab.exceptions.shrink_to(SOFT_CAP_PAGE_EXCEPTIONS);
        }
        pages.last_file = None;
    }
    bank.dirty_local.clear();
    bank.dynamic_base.clear();
    bank.dynamic_local.clear();
    bank.dirty_dynamic_base.clear();
    bank.base_count =
        BaseSymbolCount(u32::try_from(u64::from(TextCount::from(current))).unwrap_or(u32::MAX));
    bank.base = Some(current.clone());
}
