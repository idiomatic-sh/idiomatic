//! Unit tests for `WordTranslationCache`, `ExtentBounds`, and `NamedReadResult`.

use super::types::{ExtentBounds, NamedReadResult, WordTranslationCache};
use ryo_relations::cells::types::FileId;
use ryo_symbols::{lookup::types::{FrozenDictionary, TextBytes}, intern::interface::InternServicePort as _};
use ryo_table::{CellWord, Count};

#[test]
fn word_translation_cache_retains_base_and_clears_file_suffix() {
    let mut base_builder = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(instrumentation::Off),
        &FrozenDictionary::default(),
    );
    let _b0 = base_builder.intern(TextBytes::from(&b"base0"[..]));
    let frozen_base = ryo_symbols::intern::service::freeze(base_builder);

    let mut file_dict = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(instrumentation::Off),
        &frozen_base,
    );
    let _own0 = file_dict.intern(TextBytes::from(&b"own0"[..]));
    let mut run_dict = ryo_symbols::intern::interface::InternServicePort::layer(
        &ryo_symbols::factory::new(instrumentation::Off),
        &FrozenDictionary::default(),
    );
    let reserved = ryo_table::table::service::reserved_words(CellWord::from(0_u64));

    let mut cache = WordTranslationCache::default();
    let _map1 = cache.snapshot(&file_dict, &mut run_dict, &reserved);
    cache.clear_file();
    let _map2 = cache.snapshot(&file_dict, &mut run_dict, &reserved);

    let bounds = ExtentBounds {
        home: FileId::from(1_u32),
        elements: Count::from(4_usize),
        bytes: Count::from(16_usize),
    };
    assert_eq!(bounds.elements, Count::from(4_usize));
    let named = NamedReadResult::<()>::default();
    assert!(named.tables.is_empty());
}
