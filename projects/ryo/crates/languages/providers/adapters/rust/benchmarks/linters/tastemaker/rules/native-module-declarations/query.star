DISALLOWED_ROOT_ITEMS = [
    "fn",
    "struct",
    "enum",
    "trait",
    "impl",
    "use",
    "const",
    "static",
    "type-alias",
    "macro-rules",
    "macro-call",
    "extern-crate",
    "extern-block",
    "union",
]

QUERY = query(
    [
        select.ast(DISALLOWED_ROOT_ITEMS).has(parent("source-file")),
        select.ast("item-list").has(parent("module").has(parent("source-file"))),
    ],
)
