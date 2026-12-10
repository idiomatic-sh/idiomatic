## 0.3.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# parallel-members 0.3.0

Remove the `concept-roles` and `migration-peers` allowlist parameters. Recognize standard domain concept role directories (`schema`, `service`, `service_test`, `types`, `interface`, `errors`, `constants`) directly under `src/<concept>/` structurally while continuing to reject repeated non-role member directories across parents.

# 0.2.2

Use the exact domain role paths supplied by the product when comparing repeated member directories.

# parallel-members 0.2.1

Compare directory pairs normally except for a registered correspondence between a migration’s source and replacement.
