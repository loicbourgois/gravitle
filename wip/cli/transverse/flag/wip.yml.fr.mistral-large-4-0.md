````md
# Reasoning

I compared every specification against the others, focusing on hard requirements: log routing/limits, timestamps, status parsing, command output file naming, watch triggers/exclusions, and command registries. Most specs are mutually consistent (batch vs. commands timestamp carve-outs, log-file replacement, `~` path formatting, status parsing, priority ordering). One concrete incompatibility exists between the watch spec's rebuild-exclusion globs and the prompt/response file names defined by the command specs.

# Executive summary

1 confirmed inconsistency: the watch spec requires generated files not to trigger rebuilds and names `*.t.p.md` / `*.t.r.<short model name>.md` as the generated prompt/response files, but the command specs define generated prompts/responses as `*.cp.md` / `*.cr.<model_short>.md` (and fp/fr, rp/rr, rfp/rfr, crp/crr). The globs cannot match the actual generated files, so the "must not trigger rebuilds" requirement cannot hold for them.

# Updates

## watch-rebuild-exclusions-vs-generated-file-names

```sh
# file://./../../../../../gravitle/specifications/cli/scripts/watch/README.md
# section: Auto rebuild
Change to gravitle/cli non generated files should trigger a rebuild.
...
Generated files must not trigger rebuilds.
examples:
- Git internals and Python bytecode caches
- cli/target and cli/logs
- Todo prompts: *.t.p.md
- Todo responses: *.t.r.<short model name>.md

# file://./../../../../../gravitle/specifications/cli/commands/code/README.md
# section: Output
- wip.yml.cp.md: code prompt
- wip.yml.cr.<model_short>.md: code response

# file://./../../../../../gravitle/specifications/cli/commands/flag/README.md
# section: Output
- wip.yml.fp.md:               flag prompt
- wip.yml.fr.<model_short>.md: flag response

# file://./../../../../../gravitle/specifications/cli/commands/review/README.md
# section: Output
- wip.yml.rp.md:               review prompt
- wip.yml.rr.<model_short>.md: review response

# file://./../../../../../gravitle/specifications/cli/commands/refactor/README.md
# section: Output
- wip.yml.rfp.md:               refactor prompt
- wip.yml.rfr.<model_short>.md: refactor response

# file://./../../../../../gravitle/specifications/cli/commands/code_review/README.md
# section: Output
- wip.yml.crp.md:               code review prompt
- wip.yml.crr.<model_short>.md: code review response

# file://./../../../../../gravitle/specifications/cli/commands/status/README.md
# section: Flow
- recursively read `~/github.com/loicbourgois/gravitle/wip/**/wip.yml`
```

# Reason
The watch spec uses the same placeholder convention as the command specs (`<short model name>` vs `<model_short>`) for "prompt/response" generated files, so `*.t.p.md` / `*.t.r.<short model name>.md` are evidently meant to be the generated prompt/response files. But those globs can never match the files the commands actually generate: `wip.yml.cp.md` ends in `.cp.md`, not `.t.p.md`, and `wip.yml.cr.<model>.md` does not match `*.t.r.*.md` (same for fp/fr, rp/rr, rfp/rfr, crp/crr). Therefore any generated prompt/response file that lands under `gravitle/cli` is classified as a "non generated file" and triggers a rebuild, directly violating "Generated files must not trigger rebuilds." Additionally, wip files live under `gravitle/wip/**` (outside `gravitle/cli`), so the todo globs are the only generated-file patterns relevant to the watch scope, and they match nothing defined anywhere in the spec set.

# Clarification
- Are `*.t.p.md` / `*.t.r.<short model name>.md` the real names of the command-generated prompt/response files, or are they a separate "todo" artifact not defined in any other spec?
- Should the rebuild-exclusion globs instead cover the defined output patterns (`*.cp.md`, `*.cr.*.md`, `*.fp.md`, `*.fr.*.md`, `*.rp.md`, `*.rr.*.md`, `*.rfp.md`, `*.rfr.*.md`, `*.crp.md`, `*.crr.*.md`)?
- Where do generated prompt/response files actually live relative to `gravitle/cli` (the watch scope)?

# Status
REVIEW
````