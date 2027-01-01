load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    imm = before().first()
    n1 = field("name", "identifier")
    i1 = field("body", "import").has(
        field("names", "alias").has(n1).first(),
        imm,
    )
    n2 = field("name", "identifier")
    i2 = field("body", "import", start = imm.start).has(
        field("names", "alias").has(n2).first(),
    )
    return select.ast("module").has(i1, i2.first()).has(
        n1.text.is_(gt(n2.text)),
    ).span(i1, i2)

def arm1():
    imm = before().first()
    m1 = field("module", "identifier", text = not_("__future__"))
    i1 = field("body", "import-from").has(m1, imm)
    m2 = field("module", "identifier", text = not_("__future__"))
    i2 = field("body", "import-from", start = imm.start).has(m2)
    return select.ast("module").has(i1, i2.first()).has(
        m1.text.is_(gt(m2.text)),
    ).span(i1, i2)

def arm2():
    imm = before().first()
    n1 = field("name", "identifier")
    a1 = field("names", "alias").has(n1, imm)
    n2 = field("name", "identifier")
    a2 = field("names", "alias", start = imm.start).has(n2)
    return select.ast("import-from").has(
        parent("module"),
        a1,
        a2.first(),
    ).has(
        n1.text.is_(gt(n2.text)),
    )

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["I001"]),
)
