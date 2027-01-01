FMT_RE = r"^(?:format|format_args|println|eprintln|print|eprint|panic|write|writeln)$"

def fmt_macro():
    return ancestor("macro-call").has(
        field("path", "path").has(
            child("path-segment").has(
                child("name-ref").has(child("ident", matches = FMT_RE).first()).first(),
            ).first(),
        ),
    )

def arm0():
    return select.ast(["string", "byte-string", "c-string"], matches = r"^[bc]?\x22", capture = r"(?:\\\\)*(\\0[0-7]{1,2})").no(
        ancestor(["macro-rules", "macro-def"]),
        fmt_macro(),
    )

def arm1():
    return select.ast(["string", "byte-string", "c-string"], matches = r"^[bc]?\x22", capture = r"(\\0[0-7]{1,2})").has(
        fmt_macro(),
        after("string").first(),
    ).no(ancestor(["macro-rules", "macro-def"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        select.ast(["string", "byte-string", "c-string"], matches = r"\\\\0", capture = r"(?:\\\\)*(\\0[0-7]{1,2})"),
        select.ast(["string", "byte-string", "c-string"], matches = r"\\\\0", capture = r"(\\0[0-7]{1,2})"),
    ],
    suppress = suppress_scoped("clippy::octal_escapes,clippy::suspicious,clippy::all"),
)
