load("css/stylelint/animation-shorthand-keywords.star", "ANIMATION_SHORTHAND_KEYWORDS")
load("css/stylelint/font-family-keywords.star", "FONT_FAMILY_KEYWORDS")
load("css/stylelint/font-shorthand-keywords.star", "FONT_SHORTHAND_KEYWORDS")
load("css/stylelint/list-style-type-keywords.star", "LIST_STYLE_TYPE_KEYWORDS")
load("css/stylelint/stylelint-directives.star", "suppress")
load("css/stylelint/system-colors.star", "SYSTEM_COLORS")

GRID_KEYWORDS = ["auto", "inherit", "initial", "revert", "revert-layer", "span", "unset"]
GLOBAL_NONE = ["inherit", "initial", "none", "revert", "revert-layer", "unset"]
GRID_PROPS = [
    "grid-row",
    "grid-row-start",
    "grid-row-end",
    "grid-column",
    "grid-column-start",
    "grid-column-end",
    "grid-area",
]
SPECIAL_PROPS = [
    "font-family",
    "font",
    "animation-name",
    "animation",
    "list-style-type",
    "list-style",
    "counter-increment",
    "counter-reset",
] + GRID_PROPS

SPECIAL_CASES = [
    ("font-family", FONT_FAMILY_KEYWORDS),
    ("font", FONT_SHORTHAND_KEYWORDS),
    ("animation-name", GLOBAL_NONE),
    ("animation", ANIMATION_SHORTHAND_KEYWORDS),
    (GRID_PROPS, GRID_KEYWORDS),
    ("list-style-type", LIST_STYLE_TYPE_KEYWORDS),
    ("list-style", LIST_STYLE_TYPE_KEYWORDS + ["inside", "outside"]),
    (["counter-increment", "counter-reset"], GLOBAL_NONE),
]

def make_arm(prop, allowed_keywords):
    tok = select.ast("ident-token", matches = r"[A-Z]")
    d = ancestor("declaration")
    f = ancestor("function")
    base = tok.has(d).no(
        f.has(f.static_name.matches(r"(?i)^(?:url|var|counter|counters|attr)$"))
    ).has(
        tok.start.is_(gt(d.start)),
        tok.static_name.matches(r"[A-Z]"),
        tok.static_name.is_(not_(lower(tok.static_name))),
        tok.static_name.matches(not_(r"^--")),
        lower(tok.static_name).is_(not_(SYSTEM_COLORS)),
    )
    if prop == None:
        return base.has(lower(d.static_name).is_(not_(SPECIAL_PROPS)))
    return base.has(
        lower(d.static_name).is_(prop),
        lower(tok.static_name).is_(allowed_keywords),
    )

QUERY = query(
    [make_arm(None, None)] + [make_arm(p, kw) for (p, kw) in SPECIAL_CASES],
    suppress = suppress(["value-keyword-case"]),
)
