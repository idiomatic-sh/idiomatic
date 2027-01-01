load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    m = field("name", "identifier")
    return select.ast("import").has(a.has(m)).has(a.file_module.is_(not_("")), m.text.is_(a.file_module)).emit(a)

def arm1():
    m = field("module", "identifier")
    a = field("names", "alias")
    n = field("name", "identifier")
    return select.ast("import-from").has(m, a.has(n)).no(child("dot"), child("ellipsis")).has(a.file_module.is_(not_("")), concat(m.text, ".", n.text).is_(a.file_module)).emit(a)

def arm2():
    fk = child("name-token", text = "from")
    ik = child("name-token", text = "import")
    a = field("names", "alias")
    n = field("name", "identifier")
    return select.ast("import-from").has(fk.first(), ik.first(), a.has(n)).no(field("module")).has(a.file_module.is_(not_("")), count_matches(between(fk, ik), r"\.").is_(1), a.file_module.ends_with(concat(".", n.text))).emit(a)

def arm3():
    fk = child("name-token", text = "from")
    m = field("module", "identifier")
    a = field("names", "alias")
    n = field("name", "identifier")
    return select.ast("import-from").has(child("dot").has(prior("dot")), fk.first(), m, a.has(n)).has(a.file_module.is_(not_("")), count_matches(between(fk, m), r"\.").is_((count_matches(m.static_name, r"\.") + 2)), count_matches(between(fk, m), r"\.").is_(le(count_matches(a.file_module, r"\."))), a.file_module.ends_with(concat(".", m.text, ".", n.text))).emit(a)

def arm4():
    a = field("names", "alias")
    n = field("name", "identifier")
    pn = field("name", "identifier")
    return select.ast("import-from").has(a.has(n, after("alias").has(pn))).has(a.file_module.is_(not_("")), pn.text.is_(n.text)).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = arm4(),
    suppress = suppress(["PLW0406"]),
)
