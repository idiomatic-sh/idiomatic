load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    [
        select.ast("command-substitution").has(child("redirected-statement").has(field("redirect", "file-redirect", static_name = [">", ">>", ">|", "&>", "&>>"]).no(field("descriptor")))),
        select.ast("command-substitution").has(child("redirected-statement").has(field("redirect", "file-redirect", static_name = [">", ">>", ">|"]).has(field("descriptor", "file-descriptor", static_name = "1")))),
    ],
    suppress = suppress(["SC2327"]),
)
