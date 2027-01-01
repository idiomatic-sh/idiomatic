load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("regular-expression", capture = r"\x5c[bcdfknprstuvwxBDPSW0-9/\x5c.$*+?()\[\]{}|^-]|(\x5c[^bcdfknprstuvwxBDPSW0-9/\x5c.$*+?()\[\]{}|^-])")
    return select.ast("literal", starts_with = "/").has(n).emit(n)

def arm1():
    n = child("regular-expression", capture = r"\x5c[bcdfnprstuvwxDPSW0-9\x5c\]]|(\x5c[^bcdfnprstuvwxDPSW0-9\x5c\]])")
    c = child("regular-expression")
    return select.ast("literal", starts_with = "/").has(n, c.first()).has(c.pattern_class.is_(not_("empty")), c.start.is_(lt(n.start)), c.end.is_(gt(n.end)), n.text.matches(r"^\x5c[^bcdfnprstuvwxDPSW0-9\x5c\]\^-]$")).emit(n)

def arm2():
    n = child("regular-expression", capture = r"\x5c[bcdfnprstuvwxDPSW0-9\x5c\]]|(\x5c[^bcdfnprstuvwxDPSW0-9\x5c\]])")
    c = child("regular-expression")
    return select.ast("literal", starts_with = "/").has(n, c.first()).has(c.pattern_class.is_(not_("empty")), (c.start + 1).is_(lt(n.start)), c.end.is_(gt(n.end)), n.text.matches(r"^\x5c\^$")).emit(n)

def arm3():
    n = child("regular-expression", capture = r"\x5c[^-]|(\x5c-)")
    return select.ast("literal", starts_with = "/").has(n).emit(n)

def arm4():
    n = child("regular-expression", capture = r"\x5c[bcdfnprstuvwxDPSW0-9\x5c\]]|(\x5c[^bcdfnprstuvwxDPSW0-9\x5c\]])")
    c = child("regular-expression")
    return select.ast("literal", starts_with = "/").has(n, c.first()).has(c.pattern_class.is_(not_("empty")), (c.start + 1).is_(lt(n.start)), c.end.is_(gt((n.end + 1))), n.text.matches(r"^\x5c-$")).emit(n)

def arm5():
    n = child("string", matches = "\\\\", capture = r"\x5c[bfnrtv0-9ux\x5c'\r\n\x{2028}\x{2029}]|(\x5c[^bfnrtv0-9ux\x5c'\r\n\x{2028}\x{2029}])")
    return select.ast("literal", starts_with = "'").has(n).emit(n)

def arm6():
    n = child("string", matches = r"^\x22", capture = r"\x5c[bfnrtv0-9ux\x5c\x22\r\n\x{2028}\x{2029}]|(\x5c[^bfnrtv0-9ux\x5c\x22\r\n\x{2028}\x{2029}])")
    return select.ast("literal").has(n.has(n.text.matches("\\\\"))).emit(n)

def arm7():
    n = child("template", capture = r"\x5c[bfnrtv0ux\x5c\x60$\r\n\x{2028}\x{2029}]|(\x5c[^bfnrtv0ux\x5c\x60$\r\n\x{2028}\x{2029}])")
    return select.ast("template-element").has(n).no(ancestor(["tagged-template-expression", "ts-template-literal-type"])).emit(n)

def arm8():
    n = child("template", capture = r"\$(\x5c\{)")
    return select.ast("template-element").has(n).no(ancestor(["tagged-template-expression", "ts-template-literal-type"])).emit(n)

def arm9():
    n = child("template", capture = r"(?:^|[^\x5c])(?:\x5c\x5c)*(\x5c\$)[^{\x60]")
    return select.ast("template-element").has(n).no(ancestor(["tagged-template-expression", "ts-template-literal-type"])).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm5(),
        arm6(),
        arm7(),
        arm9(),
    ],
    unless = [
        arm4(),
        arm8(),
    ],
    suppress = suppress(["no-useless-escape"]),
)
