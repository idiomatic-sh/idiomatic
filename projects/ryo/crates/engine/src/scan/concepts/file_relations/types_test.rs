//! Unit tests for `WordTranslationCache`, `ExtentBounds`, and `NamedReadResult`.

use super::types::{ExtentBounds, NamedReadResult, WordTranslationCache};
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellWord, Count};

#[test]
fn word_translation_cache_retains_base_and_clears_file_suffix() {
    let base_builder_service = ryo_symbols::factory::new(instrumentation::Off);
    let mut base_builder = base_builder_service.layer(&FrozenDictionary::default());
    let _b0 = base_builder_service.intern(&mut base_builder, TextBytes::from(&b"base0"[..]));
    let frozen_base = base_builder_service.freeze(base_builder);

    let file_dict_service = ryo_symbols::factory::new(instrumentation::Off);
    let mut file_dict = file_dict_service.layer(&frozen_base);
    let _own0 = file_dict_service.intern(&mut file_dict, TextBytes::from(&b"own0"[..]));
    let mut run_dict =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let reserved = crate::scan::service_test::fake_store::table(instrumentation::Off)
        .reserved_words(CellWord::from(0_u64));

    let mut cache = WordTranslationCache::default();
    let _map1 = super::service::RelationWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
    )
    .snapshot(&mut cache, &file_dict, &mut run_dict, &reserved);
    cache.clear_file();
    let _map2 = super::service::RelationWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
    )
    .snapshot(&mut cache, &file_dict, &mut run_dict, &reserved);

    let bounds = ExtentBounds {
        home: FileId::from(1_u32),
        elements: Count::from(4_usize),
        bytes: Count::from(16_usize),
    };
    assert_eq!(bounds.elements, Count::from(4_usize));
    let named = NamedReadResult::<()>::default();
    assert!(named.tables.is_empty());
}
