load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    lp2 = select.ast("lpar", text = "(")
    rp1 = prior("rpar")
    return lp2.has(prior("lpar").no(prior("lpar")), parent(not_("tuple")).has(child("rpar").has(rp1).last()).no(child("comma"), child(["yield", "yield-from"]))).has(lp2.end.is_(le(rp1.start))).span(lp2, rp1)

def arm1():
    lp2 = select.ast("lpar", text = "(")
    rp1 = prior("rpar")
    return lp2.has(prior("lpar").no(prior("lpar")), parent(not_("tuple")).has(child(["yield", "yield-from"]).has(child("name-token", text = "yield")), child("rpar").has(rp1).last()).no(child("comma")).count(child("lpar"), gt(2))).has(lp2.end.is_(le(rp1.start))).span(lp2, rp1)

def arm2():
    lp2 = select.ast("lpar", text = "(")
    rp1 = prior("rpar")
    return lp2.has(prior("lpar", text = "(").no(prior("lpar")), parent("call-arguments").has(parent("call"), child("rpar").has(rp1).last()).no(child("comma"), child(["yield", "yield-from"]))).has(lp2.end.is_(le(rp1.start))).span(lp2, rp1)

def arm3():
    lp2 = select.ast("lpar", text = "(")
    rp1 = prior("rpar")
    return lp2.has(prior("lpar", text = "(").no(prior("lpar")), parent("call-arguments").has(parent("call"), child(["yield", "yield-from"]).has(child("name-token", text = "yield")), child("rpar").has(rp1).last()).no(child("comma")).count(child("lpar"), gt(2))).has(lp2.end.is_(le(rp1.start))).span(lp2, rp1)

QUERY = query(
    [
        select.ast("generator-exp").has(child("lpar"), child("rpar"), parent("call-arguments").has(parent("call"))).no(after(), before()),
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["UP034"]),
)
