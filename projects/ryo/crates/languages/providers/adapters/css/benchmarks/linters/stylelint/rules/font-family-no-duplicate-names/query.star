load("css/stylelint/font-family-keywords.star", "FONT_FAMILY_KEYWORDS")
load("css/stylelint/font-shorthand-keywords.star", "FONT_SHORTHAND_KEYWORDS")
load("css/stylelint/stylelint-directives.star", "suppress")

def font_decl():
    d = parent("declaration")
    return d.has(d.static_name.matches(r"(?i)^(?:font-family|font)$"))

def arm0(kw):
    t = select.ast("ident-token")
    v_prev = after("ident-token").first()
    return t.has(
        font_decl(),
        t.static_name.matches("(?i)^" + kw + "$"),
        v_prev.has(v_prev.static_name.matches("(?i)^" + kw + "$")),
    )

def arm1():
    return select.ast("string-token").has(
        font_decl(),
        after_same("string_decoded", "string-token").first(),
    )

def arm2():
    t = select.ast("ident-token")
    return t.has(
        font_decl(),
        after_same("static_name", "ident-token").first(),
    ).no(prev("ident-token"), next("ident-token")).has(lower(t.static_name).is_(not_(FONT_SHORTHAND_KEYWORDS)))

def arm3():
    s = select.ast("string-token")
    return s.has(
        font_decl(),
        after("ident-token", static_name = s.string_decoded).first(),
    )

def arm4():
    t = select.ast("ident-token")
    return t.has(
        font_decl(),
        after("string-token", string_decoded = t.static_name).first(),
    )

QUERY = query(
    [arm0(kw) for kw in FONT_FAMILY_KEYWORDS] + [arm1(), arm2(), arm3(), arm4()],
    suppress = suppress(["font-family-no-duplicate-names"]),
)
