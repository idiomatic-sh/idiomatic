//! Real and generated files exercised by the torture suite.
pub(super) struct RealCaseSpec {
    pub(super) label: &'static str,
    pub(super) mode: &'static str,
    pub(super) repo_sub: &'static str,
    pub(super) rel_file: &'static str,
}

pub(super) struct SynthCaseSpec {
    pub(super) label: &'static str,
    pub(super) mode: &'static str,
    pub(super) rel_file: &'static str,
}

pub(super) const REAL_CASES: [RealCaseSpec; 16] = [
    RealCaseSpec {
        label: "real/json-giant-96mb",
        mode: "json-vacuum",
        repo_sub: "github-rest-api-description",
        rel_file: "descriptions-next/ghec/dereferenced/ghec.deref.json",
    },
    RealCaseSpec {
        label: "real/yaml-giant-1.3mb",
        mode: "yaml-vacuum",
        repo_sub: "openapi-directory",
        rel_file: "APIs/azure.com/web-WebApps/2016-08-01/swagger.yaml",
    },
    RealCaseSpec {
        label: "real/html-giant-9.6mb",
        mode: "html",
        repo_sub: "rust",
        rel_file: "src/doc/rustc-dev-guide/src/queries/example-0.html",
    },
    RealCaseSpec {
        label: "real/rs-parser-7.8mb",
        mode: "rust",
        repo_sub: "rust",
        rel_file: "tests/ui/parser/survive-peano-lesson-queue.rs",
    },
    RealCaseSpec {
        label: "real/rs-compiler-620kb",
        mode: "rust",
        repo_sub: "rust",
        rel_file: "compiler/rustc_codegen_gcc/src/intrinsic/archs.rs",
    },
    RealCaseSpec {
        label: "real/go-k8s-4mb",
        mode: "go",
        repo_sub: "kubernetes",
        rel_file: "pkg/generated/openapi/zz_generated.openapi.go",
    },
    RealCaseSpec {
        label: "real/ts-fourslash-3.8mb",
        mode: "typescript",
        repo_sub: "typescript",
        rel_file: "tests/cases/fourslash/codeFixClassImplementInterfaceNoTruncation.ts",
    },
    RealCaseSpec {
        label: "real/ts-checker-3mb",
        mode: "typescript",
        repo_sub: "typescript",
        rel_file: "src/compiler/checker.ts",
    },
    RealCaseSpec {
        label: "real/py-pytorch-1.3mb",
        mode: "python",
        repo_sub: "pytorch",
        rel_file: "torch/testing/_internal/common_methods_invocations.py",
    },
    RealCaseSpec {
        label: "real/sql-regex-70kb",
        mode: "sql",
        repo_sub: "postgres",
        rel_file: "src/test/modules/test_regex/sql/test_regex.sql",
    },
    RealCaseSpec {
        label: "real/css-wp-230kb",
        mode: "css",
        repo_sub: "WordPress",
        rel_file: "wp-includes/css/dist/editor/style.css",
    },
    RealCaseSpec {
        label: "real/md-vale-130kb",
        mode: "vale",
        repo_sub: "mdn-content",
        rel_file: "files/en-us/web/api/ui_events/keyboard_event_key_values/index.md",
    },
    RealCaseSpec {
        label: "real/toml-triagebot-70kb",
        mode: "toml",
        repo_sub: "rust",
        rel_file: "triagebot.toml",
    },
    RealCaseSpec {
        label: "real/bash-git-154kb",
        mode: "bash",
        repo_sub: "git",
        rel_file: "t/t6423-merge-rename-directories.sh",
    },
    RealCaseSpec {
        label: "real/elixir-blockscout-138kb",
        mode: "elixir",
        repo_sub: "blockscout",
        rel_file: "apps/explorer/lib/explorer/chain/transaction.ex",
    },
    RealCaseSpec {
        label: "real/haskell-ghc-580kb",
        mode: "haskell",
        repo_sub: "ghc",
        rel_file: "testsuite/tests/perf/compiler/parsing001.hs",
    },
];

pub(super) const SYNTH_CASES: [SynthCaseSpec; 41] = [
    SynthCaseSpec {
        label: "synth/json-wide-50k",
        mode: "json-vacuum",
        rel_file: "json/wide_50k_members.json",
    },
    SynthCaseSpec {
        label: "synth/json-deep-100",
        mode: "json-vacuum",
        rel_file: "json/deep_100_nest.json",
    },
    SynthCaseSpec {
        label: "synth/json-mini-1line",
        mode: "json-vacuum",
        rel_file: "json/minified_1line.json",
    },
    SynthCaseSpec {
        label: "synth/yaml-deep-180",
        mode: "yaml-vacuum",
        rel_file: "yaml/deep_180_nest.yaml",
    },
    SynthCaseSpec {
        label: "synth/yaml-wide-5k",
        mode: "yaml-vacuum",
        rel_file: "yaml/wide_5k_schemas.yaml",
    },
    SynthCaseSpec {
        label: "synth/yaml-swagger2-5k",
        mode: "yaml-vacuum",
        rel_file: "yaml/swagger2_5k_schemas.yaml",
    },
    SynthCaseSpec {
        label: "synth/py-wide-20k-dict",
        mode: "python",
        rel_file: "python/wide_20k_dict.py",
    },
    SynthCaseSpec {
        label: "synth/py-wide-15k-tuple-dict",
        mode: "python",
        rel_file: "python/wide_15k_tuple_dict.py",
    },
    SynthCaseSpec {
        label: "synth/py-miss-30k-calls",
        mode: "python",
        rel_file: "python/near_miss_30k_calls.py",
    },
    SynthCaseSpec {
        label: "synth/py-chain-5k",
        mode: "python",
        rel_file: "python/long_5k_chain.py",
    },
    SynthCaseSpec {
        label: "synth/py-cfg-500-diam",
        mode: "python",
        rel_file: "python/cfg_500_diamonds.py",
    },
    SynthCaseSpec {
        label: "synth/py-hits-15k",
        mode: "python",
        rel_file: "python/hit_storm_15k_unused.py",
    },
    SynthCaseSpec {
        label: "synth/py-noqa-10k",
        mode: "python",
        rel_file: "python/noqa_storm_10k.py",
    },
    SynthCaseSpec {
        label: "synth/py-unicode-5mb",
        mode: "python",
        rel_file: "python/unicode_and_5mb_literal.py",
    },
    SynthCaseSpec {
        label: "synth/py-synerr-2mb",
        mode: "python",
        rel_file: "python/syntax_err_at_end_2mb.py",
    },
    SynthCaseSpec {
        label: "synth/ts-chain-5k",
        mode: "typescript",
        rel_file: "ts/long_5k_init_chain.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-cfg-500-diam",
        mode: "typescript",
        rel_file: "ts/cfg_500_diamonds.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-mini-40k-1line",
        mode: "typescript",
        rel_file: "ts/minified_40k_1line.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-wide-25k-obj",
        mode: "typescript",
        rel_file: "ts/wide_25k_obj.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-disable-10k",
        mode: "typescript",
        rel_file: "ts/eslint_disable_10k.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-unicode-jsx",
        mode: "typescript",
        rel_file: "ts/unicode_jsx_storm.tsx",
    },
    SynthCaseSpec {
        label: "synth/go-wide-15k-var",
        mode: "go",
        rel_file: "go/wide_15k_var_block.go",
    },
    SynthCaseSpec {
        label: "synth/go-deep-100-scope",
        mode: "go",
        rel_file: "go/deep_100_scopes.go",
    },
    SynthCaseSpec {
        label: "synth/html-wide-60k",
        mode: "html",
        rel_file: "html/wide_60k_elements.html",
    },
    SynthCaseSpec {
        label: "synth/html-mini-1line",
        mode: "html",
        rel_file: "html/minified_1line.html",
    },
    SynthCaseSpec {
        label: "synth/css-wide-40k",
        mode: "css",
        rel_file: "css/wide_40k_decls.css",
    },
    SynthCaseSpec {
        label: "synth/css-mini-1line",
        mode: "css",
        rel_file: "css/minified_1line.css",
    },
    SynthCaseSpec {
        label: "synth/md-prose-2mb",
        mode: "vale",
        rel_file: "md/prose_2mb_vale.md",
    },
    SynthCaseSpec {
        label: "synth/md-entities-10k",
        mode: "markdown",
        rel_file: "md/entities_links_10k.md",
    },
    SynthCaseSpec {
        label: "synth/rs-wide-15k-match",
        mode: "rust",
        rel_file: "rust/wide_15k_match.rs",
    },
    SynthCaseSpec {
        label: "synth/sql-wide-5k",
        mode: "sql",
        rel_file: "sql/wide_5k_queries.sql",
    },
    SynthCaseSpec {
        label: "synth/toml-wide-10k",
        mode: "toml",
        rel_file: "toml/wide_10k_keys.toml",
    },
    SynthCaseSpec {
        label: "synth/bash-wide-10k",
        mode: "bash",
        rel_file: "bash/wide_10k_cmds.sh",
    },
    SynthCaseSpec {
        label: "synth/bash-deep-250",
        mode: "bash",
        rel_file: "bash/deep_250_nest.sh",
    },
    SynthCaseSpec {
        label: "synth/elixir-wide-5k",
        mode: "elixir",
        rel_file: "elixir/wide_5k_defs.ex",
    },
    SynthCaseSpec {
        label: "synth/elixir-deep-250",
        mode: "elixir",
        rel_file: "elixir/deep_250_nest.ex",
    },
    SynthCaseSpec {
        label: "synth/haskell-wide-5k",
        mode: "haskell",
        rel_file: "haskell/wide_5k_defs.hs",
    },
    SynthCaseSpec {
        label: "synth/haskell-deep-250",
        mode: "haskell",
        rel_file: "haskell/deep_250_nest.hs",
    },
    SynthCaseSpec {
        label: "synth/json-eslint-wide-50k",
        mode: "json",
        rel_file: "json/wide_50k_members.json",
    },
    SynthCaseSpec {
        label: "synth/yaml-lint-wide-5k",
        mode: "yaml",
        rel_file: "yaml/wide_5k_schemas.yaml",
    },
    SynthCaseSpec {
        label: "synth/tastemaker-wide-15k-match",
        mode: "tastemaker",
        rel_file: "rust/wide_15k_match.rs",
    },
];
