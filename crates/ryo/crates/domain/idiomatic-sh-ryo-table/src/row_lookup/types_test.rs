use super::types::IndexKey;

#[test]
fn posting_keys_preserve_the_full_word() {
    for word in [0, 1, 1_u64 << 32_u32, u64::MAX] {
        assert_eq!(
            u64::from(IndexKey::from(word)),
            word,
            "posting key round trip"
        );
    }
}
