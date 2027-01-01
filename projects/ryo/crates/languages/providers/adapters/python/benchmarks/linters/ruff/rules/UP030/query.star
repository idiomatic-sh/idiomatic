load("python/ruff/noqa-directives.star", "suppress")

def fmt_func(s):
    return field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format"))

def arm0(branch):
    s = field("value", "constant")
    base = select.ast("call").has(fmt_func(s)).has(
        s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)"),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{(?:[:!}]|\.[a-zA-Z_]|\[)")),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[0-9]+\.(?:[:!}\[]|$)")),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[a-zA-Z_]")),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[0-9]+[^{}]*:[^{}]*\{")),
        s.string_decoded.matches(not_(r"(?:^|[^{])(?:\{\{)*\{[0-9]{4,}")),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)").is_(1),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*1(?:[:!}]|\.[a-zA-Z_]|\[)").is_(le(1)),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*2(?:[:!}]|\.[a-zA-Z_]|\[)").is_(le(1)),
        count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*3(?:[:!}]|\.[a-zA-Z_]|\[)").is_(le(1)),
    )
    if branch == 0:
        return base.has(count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*2(?:[:!}]|\.[a-zA-Z_]|\[)").is_(0), count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*3(?:[:!}]|\.[a-zA-Z_]|\[)").is_(0))
    elif branch == 1:
        return base.has(count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*2(?:[:!}]|\.[a-zA-Z_]|\[)").is_(0), count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*2(?:[:!}]|\.[a-zA-Z_]|\[)").is_(1))
    elif branch == 2:
        return base.has(count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*1(?:[:!}]|\.[a-zA-Z_]|\[)").is_(1), count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*3(?:[:!}]|\.[a-zA-Z_]|\[)").is_(0))
    return base.has(count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*1(?:[:!}]|\.[a-zA-Z_]|\[)").is_(1), count_matches(s.string_decoded, r"(?:^|[^{])(?:\{\{)*\{0*2(?:[:!}]|\.[a-zA-Z_]|\[)").is_(1))

def arm1(branch):
    s = field("value", "constant")
    st = child("starred")
    base = select.ast("call").has(fmt_func(s), child("call-arguments").has(st)).has(st.field_index.is_(le(1)))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[1-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[).*\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)"))
    return base.has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[2-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[).*\{0*1(?:[:!}]|\.[a-zA-Z_]|\[)"))

def arm2(branch):
    s = field("value", "constant")
    base = select.ast("call").has(fmt_func(s), child("call-arguments").has(child("keyword")))
    if branch == 0:
        return base.has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[1-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[).*\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)"))
    return base.has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[2-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[).*\{0*1(?:[:!}]|\.[a-zA-Z_]|\[)"))

def arm3():
    s = field("value", "constant")
    return select.ast("call").has(fmt_func(s)).no(
        child("call-arguments").has(child("starred")),
        child("call-arguments").count(child(not_("keyword")), gt(1)),
    ).has(s.string_decoded.matches(r"(?:^|[^{])(?:\{\{)*\{0*[1-9][0-9]*(?:[:!}]|\.[a-zA-Z_]|\[).*\{0*0(?:[:!}]|\.[a-zA-Z_]|\[)"))

QUERY = query(
    [arm0(b) for b in range(4)],
    unless = [arm1(0), arm1(1), arm2(0), arm2(1), arm3()],
    suppress = suppress(["UP030"]),
)
