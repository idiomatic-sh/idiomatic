load("css/stylelint/font-family-keywords.star", "FONT_FAMILY_KEYWORDS")
load("css/stylelint/prefixed-system-fonts.star", "PREFIXED_SYSTEM_FONTS")
load("css/stylelint/stylelint-directives.star", "suppress")

def arm0(branch):
    d = select.ast("declaration")
    s = field("value", "string-token")
    base = d.has(s).has(lower(d.static_name).is_(["font-family", "font"]))
    if branch == 0:
        return base.has(lower(s.string_decoded).is_(FONT_FAMILY_KEYWORDS)).emit(s)
    elif branch == 1:
        return base.has(s.string_decoded.is_(PREFIXED_SYSTEM_FONTS)).emit(s)
    elif branch == 2:
        return base.has(s.string_decoded.is_("BlinkMacSystemFont")).emit(s)
    else:
        return base.has(s.string_decoded.matches(r"^[-a-zA-Z]+$")).emit(s)

def arm1():
    d = select.ast("declaration")
    t = field("value", "ident-token")
    return d.has(t).has(lower(d.static_name).is_("font-family"), lower(t.static_name).is_(not_(FONT_FAMILY_KEYWORDS)), t.static_name.is_(not_(PREFIXED_SYSTEM_FONTS)), t.static_name.is_(not_("BlinkMacSystemFont")), t.static_name.matches(not_(r"^[-a-zA-Z]+$"))).emit(t)

def arm2():
    d = select.ast("declaration")
    t1 = field("value", "ident-token")
    t2 = next("ident-token")
    return d.has(t1.has(next("whitespace-token").has(t2)).no(prev("whitespace-token").has(prev("ident-token")))).has(lower(d.static_name).is_("font-family"), lower(t1.static_name).is_(not_(FONT_FAMILY_KEYWORDS)), lower(t2.static_name).is_(not_(FONT_FAMILY_KEYWORDS))).emit(t1)

QUERY = query(
    [arm0(branch) for branch in range(4)] + [arm1(), arm2()],
    suppress = suppress(["font-family-name-quotes"]),
)
