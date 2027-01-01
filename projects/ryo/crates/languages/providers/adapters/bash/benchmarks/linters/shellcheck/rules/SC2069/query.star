load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r1 = prior("file-redirect", static_name = ">&")
    return select.ast("file-redirect", static_name = [">", ">>", ">|"]).has(
        parent("redirected-statement"),
        r1.has(
            field("descriptor", "file-descriptor", static_name = "2"),
            field("destination", "number", static_name = "1"),
        ),
    ).emit(r1)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2069"]),
)
