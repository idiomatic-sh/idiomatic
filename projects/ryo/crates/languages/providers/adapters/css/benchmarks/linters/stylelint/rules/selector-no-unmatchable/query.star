load("css/stylelint/stylelint-directives.star", "suppress")

STRUCTURAL_PSEUDOS = [
    "empty",
    "first-child",
    "first-of-type",
    "last-child",
    "last-of-type",
    "nth-child",
    "nth-last-child",
    "nth-last-of-type",
    "nth-of-type",
    "only-child",
    "only-of-type",
    "root",
]
ELEM_PSEUDO_ELEMENTS = ["details-content", "file-selector-button", "part", "slotted"]

TAG_PSEUDO_RULES = [
    ("checked", ["input", "option"]),
    ("placeholder-shown", ["input", "textarea"]),
    (["link", "visited", "any-link"], ["a", "area"]),
    (["required", "optional"], ["input", "select", "textarea"]),
    (["disabled", "enabled"], ["button", "fieldset", "input", "optgroup", "option", "select", "textarea"]),
]

def is_where_arm(target_kind):
    f = select.ast("function")
    p = ancestor("prelude").has(parent("qualified-rule"))
    neg = ancestor("function")
    return f.has(
        f.static_name.matches(r"(?i)^(?:is|where)$"),
        p,
        contains("colon-token").has(next("colon-token").has(next(target_kind))),
    ).no(neg.has(neg.static_name.matches(r"(?i)^(?:not|has)$"))).emit(p)

def arm2():
    pe = next("ident-token")
    pc = next("ident-token")
    return select.ast("prelude").has(
        parent("qualified-rule"),
        contains("colon-token").has(next("colon-token").has(pe.has(next("colon-token").has(pc)))),
    ).has(lower(pe.static_name).is_(not_(ELEM_PSEUDO_ELEMENTS)), lower(pc.static_name).is_(STRUCTURAL_PSEUDOS))

def arm3():
    pe = next("ident-token")
    pc = next("function")
    return select.ast("prelude").has(
        parent("qualified-rule"),
        contains("colon-token").has(next("colon-token").has(pe.has(next("colon-token").has(pc)))),
    ).has(lower(pe.static_name).is_(not_(ELEM_PSEUDO_ELEMENTS)), lower(pc.static_name).is_(STRUCTURAL_PSEUDOS))

def arm4():
    h = next("ident-token")
    return select.ast("prelude").has(
        parent("qualified-rule"),
        contains("colon-token").has(h, prev("whitespace-token").no(prev("comma-token"))).no(prev("colon-token")),
    ).has(lower(h.static_name).is_("host"))

def arm5():
    h = next("function")
    return select.ast("prelude").has(
        parent("qualified-rule"),
        contains("colon-token").has(h, prev("whitespace-token").no(prev("comma-token"))).no(prev("colon-token")),
    ).has(lower(h.static_name).is_("host"))

def tag_pseudo_arm(pseudos, allowed_tags):
    tag = contains("ident-token")
    pc = next("ident-token")
    return select.ast("prelude").has(
        parent("qualified-rule"),
        tag.has(next("colon-token").has(pc)).no(
            prev("delim-token", text = [".", "|"]),
            prev("colon-token"),
        ),
    ).has(
        lower(pc.static_name).is_(pseudos),
        lower(tag.static_name).is_(not_(allowed_tags)),
    )

QUERY = query(
    [is_where_arm("ident-token"), is_where_arm("function"), arm2(), arm3(), arm4(), arm5()] +
    [tag_pseudo_arm(ps, tags) for (ps, tags) in TAG_PSEUDO_RULES],
    suppress = suppress(["selector-no-unmatchable"]),
)
