load("python/ruff/noqa-directives.star", "suppress")

def fmt_func(s):
    return field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format"))

def arm0():
    s = field("value", "constant")
    last = child(not_("keyword"))
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(last.no(before(not_("keyword")))).no(child("starred")),
    ).has(
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[0-9]")),
        s.string_decoded.matches(not_(r"\.\.")),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{(?:[:!}]|\.[a-zA-Z_]|\[)").is_(lt((last.field_index + 1))),
    )

def arm_idx(idx, pat):
    s = field("value", "constant")
    arg = child(not_("keyword"))
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(arg).no(child("starred")),
    ).has(
        arg.field_index.is_(idx),
        s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{[0-9]"),
        s.string_decoded.matches(not_(pat)),
    )

def arm5():
    s = field("value", "constant")
    st = child("starred")
    last = child(not_(["keyword", "starred"]))
    return select.ast("call").has(
        fmt_func(s),
        child("call-arguments").has(st.first(), last.no(before(not_("keyword"))).last()).first(),
    ).has(
        st.field_index.is_(0),
        last.field_index.is_(ge(2)),
        s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{[0-9]"),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{2(?:[:!}.\[]|\})")),
    )

QUERY = query(
    [
        arm0(),
        arm_idx(0, r"(?:^|[^{])(?:\{\{)*\{0(?:[:!}.\[]|\})"),
        arm_idx(1, r"(?:^|[^{])(?:\{\{)*\{1(?:[:!}.\[]|\})"),
        arm_idx(2, r"(?:^|[^{])(?:\{\{)*\{2(?:[:!}.\[]|\})"),
        arm_idx(3, r"(?:^|[^{])(?:\{\{)*\{3(?:[:!}.\[]|\})"),
        arm5(),
    ],
    suppress = suppress(["F523"]),
)
