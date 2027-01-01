TOP_ITEMS = [
    "fn",
    "impl",
    "module",
    "type-alias",
    "struct",
    "enum",
    "trait",
    "const",
    "static",
]
SORT_METHODS = [
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "sort_by_cached_key",
]

def arm0():
    s = contains("ident", text = SORT_METHODS)
    return select.glob(["src/**", "**/src/**"]).ast("source-file").has(
        contains("ident", text = "FactRequest"),
        child(TOP_ITEMS).has(s),
    ).emit(s)

def arm1():
    m = child("ident", ends_with = "Map")
    byte_span_arg = child("type-arg").has(
        child("path-type").has(
            child("path").has(
                child("path-segment").has(child("name-ref", text = "ByteSpan")),
            ),
        ),
    )
    return select.glob(["src/**", "**/src/**"]).ast("source-file").has(
        contains("ident", text = "FactRequest"),
        child(TOP_ITEMS).has(
            contains("path-segment").has(
                child("name-ref").has(m),
                child("generic-arg-list").has(byte_span_arg),
            ),
        ),
    ).emit(m)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
