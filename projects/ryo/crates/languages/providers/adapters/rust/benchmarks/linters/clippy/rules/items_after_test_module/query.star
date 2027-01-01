ALL_ITEMS = [
    "fn",
    "struct",
    "module",
    "impl",
    "trait",
    "enum",
    "union",
    "extern-block",
    "extern-crate",
    "macro-rules",
    "macro-def",
    "use",
    "const",
    "static",
    "type-alias",
    "macro-call",
]

def cfg_test_attr():
    return child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test")))

def exempt_item_attr():
    return child("attr").has(
        child(["path-meta", "token-tree-meta"]).has(
            child("path").has(
                child("path-segment").has(
                    child("name-ref").has(child("ident", matches = r"^(test|derive|allow)$")),
                ),
            ),
        ),
    )

def arm0():
    h = child(["visibility", "mod-kw"])
    n = field("name", "name")
    later = before(["fn", "struct", "enum", "use", "trait", "impl", "const", "static", "type-alias"])
    return select.ast("module").has(
        cfg_test_attr(),
        h.first(),
        n,
        child("item-list").no(
            child("attr").has(
                child("token-tree-meta").has(
                    child("path").has(child("path-segment").has(child("name-ref", text = "allow"))).no(child("path")),
                ),
            ),
        ),
        later.first(),
    ).no(
        child("attr").has(
            child("token-tree-meta").has(
                child("path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = r"^(allow|expect)$")))),
                child("token-tree").has(child("ident", matches = r"^(warnings|all|style|items_after_test_module)$")),
            ),
        ),
        before(["module", "macro-call"]),
    ).emit(h).span(h, n).suppress(suppress_scoped("clippy::items_after_test_module,clippy::style,clippy::all", scope = later))

def unless_earlier_test_mod():
    m1 = child("module").has(cfg_test_attr()).first()
    h = child(["visibility", "mod-kw"])
    n = field("name", "name")
    m2 = child("module").has(cfg_test_attr(), h.first(), n)
    return select.ast(["source-file", "item-list"]).has(
        m1,
        m2,
        m2.start.is_(gt(m1.start)),
    ).emit(h).span(h, n)

def unless_later_exempt_item():
    item = child(ALL_ITEMS).has(exempt_item_attr()).last()
    h = child(["visibility", "mod-kw"])
    n = field("name", "name")
    m = child("module").has(cfg_test_attr(), h.first(), n)
    return select.ast(["source-file", "item-list"]).has(
        item,
        m,
        item.start.is_(gt(m.start)),
    ).emit(h).span(h, n)

QUERY = query(
    arm0(),
    unless = [unless_earlier_test_mod(), unless_later_exempt_item()],
)
