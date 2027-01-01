load("python/ruff/noqa-directives.star", "suppress")

def fmt_func(s):
    return field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format"))

def arm0():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").has(child(not_("keyword")))).has(
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{(?:[0-9]+)?(?:[:!}]|\.[a-zA-Z_]|\[)").is_(gt(0)),
    )

def arm1():
    s = field("value", "constant")
    last = child(not_("keyword"))
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(last.no(before(not_("keyword")))).no(child("starred")),
    ).has(
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[0-9]")),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{(?:[:!}]|\.[a-zA-Z_]|\[)").is_(gt((last.field_index + 1))),
    )

def arm_pos(idx, pat):
    s = field("value", "constant")
    last = child(not_("keyword"))
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(last.no(before(not_("keyword")))).no(child("starred")),
    ).has(last.field_index.is_(idx), s.string_decoded.matches(pat))

def arm4():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(child("call-arguments").has(child("keyword"))).has(
        s.string_decoded.matches(not_(r"\.\.")),
        count_matches(s.string_decoded, r"\{[a-zA-Z_][a-zA-Z0-9_]*(?:[:!}.\[]|\})").is_(gt(0)),
    )

def arm5():
    s = field("value", "constant")
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier")).no(after("keyword"), before("keyword"))).no(child("keyword").no(field("arg"))),
    ).has(
        s.string_decoded.matches(not_(r"\.\.")),
        count_matches(s.string_decoded, r"\{[a-zA-Z_][a-zA-Z0-9_]*(?:[:!}.\[]|\})").is_(gt(1)),
    )

QUERY = query(
    [
        arm0(),
        arm1(),
        arm_pos(0, r"(?:^|[^{])(?:\{\{)*\{[1-9][0-9]*(?:[:!}.\[]|\})"),
        arm_pos(1, r"(?:^|[^{])(?:\{\{)*\{(?:[2-9]|[1-9][0-9]+)(?:[:!}.\[]|\})"),
        arm4(),
        arm5(),
        arm_pos(2, r"(?:^|[^{])(?:\{\{)*\{(?:[3-9]|[1-9][0-9]+)(?:[:!}.\[]|\})"),
    ],
    suppress = suppress(["F524"]),
)
