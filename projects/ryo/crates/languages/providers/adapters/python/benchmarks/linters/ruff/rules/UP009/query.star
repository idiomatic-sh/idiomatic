load("python/ruff/noqa-directives.star", "suppress")

UTF8_RE = r"coding[:=][ \t]*utf-?8(?:$|[^-_.a-zA-Z0-9])"
ANY_CODING_RE = r"coding[:=][ \t]*[-_.a-zA-Z0-9]"

def arm0():
    c = child("comment", matches = UTF8_RE)
    return select.ast("module").has(c).emit(c)

def arm1():
    t = contains(not_(["comment", "whitespace", "newline", "nl", "indent", "dedent", "endmarker"]))
    c = child("comment", matches = UTF8_RE)
    return select.ast("module").has(t.first(), c).has(t.start.is_(lt(c.start))).emit(c)

def arm2():
    c1 = child("comment", matches = ANY_CODING_RE)
    c2 = child("comment", matches = UTF8_RE)
    return select.ast("module").has(c1.first(), c2).has(c1.start.is_(lt(c2.start))).emit(c2)

def arm3():
    c1 = child("comment", matches = UTF8_RE)
    c2 = child("comment", matches = ANY_CODING_RE, start = gt(c1.start))
    return select.ast("module").has(
        c1,
        c2.has(c2.text.matches(not_(UTF8_RE))).first(),
    ).has(between(c1, c2).matches(r"^(?:[ \t\r\n]*#[^\r\n]*)?[ \t\r\n]*$")).emit(c1)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        select.ast("comment", matches = UTF8_RE).count(after("nl"), gt(1)),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["UP009"]),
)
