load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("test-command").has(contains("binary-expression", static_name = ["-a", "-o"])),
    suppress = suppress(["SC2166"]),
)
