load("python/ruff/noqa-directives.star", "suppress")

OPEN_FNS = [
    "builtins.open", "bz2.open", "codecs.open", "dbm.open", "gzip.open", "tarfile.open",
    "shelve.open", "tokenize.open", "wave.open", "dbm.gnu.open", "dbm.ndbm.open",
    "dbm.dumb.open", "dbm.sqlite3.open", "io.open", "lzma.open", "fileinput.FileInput",
    "fileinput.input", "io.open_code", "lzma.LZMAFile", "tarfile.TarFile.taropen",
    "tempfile.TemporaryFile", "tempfile.NamedTemporaryFile", "tempfile.SpooledTemporaryFile",
]
STMT_OUTSIDE = [
    "function-def", "async-function-def", "class-def", "delete", "assign", "type-alias",
    "aug-assign", "ann-assign", "for", "async-for", "while", "if", "match", "raise",
    "try", "try-star", "assert", "import", "import-from", "global", "nonlocal", "expr",
    "pass", "break", "continue",
]

def arm0():
    f = field("func", ["name", "attribute"], qualified_name = OPEN_FNS)
    return select.ast("call").has(f).no(ancestor(["return", "with", "async-with"], outside = STMT_OUTSIDE)).emit(f)

def arm1(branch):
    f = field("func", "attribute", static_name = "open" if branch == 0 else ["open", "taropen", "gzopen", "bz2open", "xzopen"])
    cf = field("func", ["name", "attribute"], qualified_name = ["pathlib.Path", "zipfile.ZipFile", "lzma.LZMAFile"] if branch == 0 else "tarfile.TarFile")
    return select.ast("call").has(
        f.has(field("value", "call").has(cf).first()),
    ).no(ancestor(["return", "with", "async-with"], outside = STMT_OUTSIDE)).emit(f)

def arm2():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(
        field("func", "attribute", static_name = "close").has(field("value", "call").has(f).first()),
    ).no(child("call-arguments").has(child())).emit(f)

def arm3(branch, is_kw):
    f = field("func", ["name", "attribute"])
    m = field("func", "attribute", static_name = "enterClassContext" if branch == 0 else ["enterContext", "enterAsyncContext"])
    recv = field("value", "name", static_name = "cls" if branch == 0 else "self")
    arg = child("keyword").has(field("value", "call").has(f)) if is_kw else child("call").has(f)
    return select.ast("call").has(
        m.has(recv.first()),
        child("call-arguments").has(arg),
    ).emit(f)

def arm5():
    f = field("func", ["name", "attribute"])
    return select.ast(["with", "async-with"]).has(
        field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "contextlib.ExitStack"))),
        field("body").has(
            contains("call").has(
                field("func", "attribute", static_name = "enter_context"),
                child("call-arguments").has(child("call").has(f)),
            ),
        ),
    ).emit(f)

def arm6():
    f = field("func", ["name", "attribute"])
    return select.ast(["with", "async-with"]).has(
        field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = "contextlib.AsyncExitStack"))),
        field("body").has(
            contains("await").has(
                field("value", "call").has(
                    field("func", "attribute", static_name = "enter_async_context"),
                    child("call-arguments").has(child("call").has(f)),
                ),
            ),
        ),
    ).emit(f)

def arm7():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, nearest(["function-def", "async-function-def", "class-def", "lambda"]).has(field("name", "identifier", text = "__enter__"))).emit(f)

QUERY = query(
    [arm0(), arm1(0), arm1(1)],
    unless = [arm2(), arm3(0, False), arm3(1, False), arm3(0, True), arm3(1, True), arm5(), arm6(), arm7()],
    suppress = suppress(["SIM115"]),
)
