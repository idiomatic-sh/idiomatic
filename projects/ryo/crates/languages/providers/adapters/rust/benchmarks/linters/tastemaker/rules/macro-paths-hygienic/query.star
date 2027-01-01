def arm0():
    h = contains(["ident", "crate-kw", "self-kw", "super-kw"], text = not_(["clippy", "rustfmt", "rustdoc", "bool", "char", "str", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64"]))
    return select.ast("macro-rules").has(child("attr", decoration_target = "macro_export"), h.has(next("colon").has(next("colon"))).no(prev(["colon", "dollar"]))).emit(h)

QUERY = query(arm0())
