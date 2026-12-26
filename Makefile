# >>> bootstrap (managed block: rerun /bootstrap to update)
MUTATION_THRESHOLD ?= 80
BASE ?= master
.PHONY: fmt check test build mutate mutate-full verify
fmt:
	cargo fmt
check:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
test:
	cargo test
build:
	cargo build
mutate:
	THRESHOLD=$(MUTATION_THRESHOLD) BASE=$(BASE) scripts/mutate.sh diff
mutate-full:
	THRESHOLD=$(MUTATION_THRESHOLD) scripts/mutate.sh full
verify: check test mutate build
# <<< bootstrap

# Every tool comes from the flake's dev shell: `nix develop --command make verify`.
# These rules only add prerequisites to the managed targets above; bootstrap.sh
# reports them as redefinitions on a rerun, and they are not.
.PHONY: lint plugin-test hook-tests deps package
check: lint
test: plugin-test hook-tests
verify: deps package

tracked = git ls-files -z --

# Every formatter in check mode and every linter cargo does not run. clippy.toml
# caps a function and no clippy lint caps a file, hence the awk; the plugin
# store rejects a thumbnail of any size but 960x540.
lint:
	$(tracked) '*.rs' | xargs -0 awk 'FNR == 201 { print FILENAME ": over 200 lines"; over = 1 } END { exit over }'
	$(tracked) '*.toml' | xargs -0 taplo fmt --check
	$(tracked) '*.nix' | xargs -0 nixfmt --check
	statix check
	deadnix --fail
	cd noctalia-plugin && stylua --check . && selene .
	$(tracked) '*.json' | xargs -0 -n1 jq empty
	$(tracked) '*.svg' | xargs -0 xmllint --noout
	file noctalia-plugin/wallpaper-play/thumbnail.webp | grep -q 960x540
	shellcheck -x .githooks/* .harnesses/hooks/*.sh .claude/hooks/format.sh scripts/*.sh tests/*.sh
	actionlint
	check-jsonschema --schemafile https://json.schemastore.org/claude-code-settings.json .claude/settings.json
	git ls-files -s | awk '$$1 == 120000 { print $$4 }' | xargs -r -n1 test -e # every tracked symlink resolves
	typos

# The plugin's service against a stub of the Noctalia API.
plugin-test:
	lua noctalia-plugin/tests/test_service.lua

# Each harness's wiring of the shared hooks.
hook-tests:
	node --test .pi/hooks.test.ts .claude/hooks.test.ts

# The dependency graph: one wallpaper-bind, no Studio crate, cargo-deny's policy.
deps:
	cargo metadata --format-version 1 --locked --all-features | jq -e '[.packages[].name] as $$names | ([$$names[] | select(. == "wallpaper-bind")] | length == 1) and all($$names[]; startswith("wallpaper-studio-") | not)' >/dev/null
	cargo deny check

# The sandbox build, where the link-order tripwire runs, and both home-manager modules.
package:
	nix flake check
