ITEM_PARENTS = [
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
LIST_PARENTS = [
    "source-file",
    "item-list",
    "stmt-list",
    "assoc-item-list",
    "extern-item-list",
    "match-arm-list",
    "record-field",
    "tuple-field",
    "variant",
    "let-stmt",
    "param",
    "match-arm",
    "expr-stmt",
]
EXCLUDED_ATTR_RE = r"(?:^|/)(?:reason|doc|rustc_on_unimplemented)(?:/|=|$)"

def make_parent_arm(parents, needs_comma):
    b = select.ast("attr")
    a = child("attr")
    a_checked = a.has(contains("comma")).no(child(["cfg-meta", "cfg-attr-meta"])) if needs_comma else a.no(child(["cfg-meta", "cfg-attr-meta"]))
    base = b.has(contains("comma"), parent(parents).has(a_checked)) if needs_comma else b.has(parent(parents).has(a_checked))
    return base.no(child(["cfg-meta", "cfg-attr-meta"])).has(
        b.decoration_item.matches(r"^[a-zA-Z_]"),
        a.decoration_item.is_(b.decoration_item),
        a.decoration_item.matches(not_(EXCLUDED_ATTR_RE)),
        a.start.is_(lt(b.start)),
    )

def arm2():
    b = select.ast("attr")
    a = child("attr")
    return b.has(
        parent("stmt-list").has(parent("block-expr").has(parent("fn").has(a.no(child(["cfg-meta", "cfg-attr-meta"]))))),
    ).no(child(["cfg-meta", "cfg-attr-meta"])).has(
        b.decoration_item.matches(r"^[a-zA-Z_]"),
        a.decoration_item.is_(b.decoration_item),
        a.decoration_item.matches(not_(EXCLUDED_ATTR_RE)),
        a.start.is_(lt(b.start)),
    )

def arm3():
    b = select.ast("attr")
    a = child("attr")
    return b.has(
        parent(["item-list", "assoc-item-list", "extern-item-list"]).has(
            parent(["module", "trait", "impl", "extern-block"]).has(a.no(child(["cfg-meta", "cfg-attr-meta"]))),
        ),
    ).no(child(["cfg-meta", "cfg-attr-meta"])).has(
        b.decoration_item.matches(r"^[a-zA-Z_]"),
        a.decoration_item.is_(b.decoration_item),
        a.decoration_item.matches(not_(EXCLUDED_ATTR_RE)),
        a.start.is_(lt(b.start)),
    )

QUERY = query(
    [
        make_parent_arm(ITEM_PARENTS, False),
        make_parent_arm(LIST_PARENTS, False),
        arm2(),
        arm3(),
        make_parent_arm(ITEM_PARENTS, True),
        make_parent_arm(LIST_PARENTS, True),
    ],
    suppress = suppress_scoped("clippy::duplicated_attributes,clippy::suspicious,clippy::all"),
)
