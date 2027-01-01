load("python/ruff/noqa-directives.star", "suppress")

FIXTURE_QNS = ["pytest.fixture", "pytest.yield_fixture"]

def make_arm(uf_call, fix_call):
    d = field("decorator-list", "decorator")
    uf = child("call").has(field("func", ["name", "attribute"], qualified_name = "pytest.mark.usefixtures")) if uf_call else child(["name", "attribute"], qualified_name = "pytest.mark.usefixtures")
    fix = child("call").has(field("func", ["name", "attribute"], qualified_name = FIXTURE_QNS)) if fix_call else child(["name", "attribute"], qualified_name = FIXTURE_QNS)
    return select.ast(["function-def", "async-function-def"]).has(
        d.has(uf),
        field("decorator-list", "decorator").has(fix).first(),
    ).emit(d)

QUERY = query(
    [make_arm(u, f) for u in [False, True] for f in [False, True]],
    suppress = suppress(["PT025"]),
)
