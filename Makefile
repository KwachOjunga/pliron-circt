# External tools. The Rust crates are built with cargo; see docs/testing.md.
#
#   make tools         download the tools pinned in flow/versions.lock
#   make verify-tools  check their versions, and that they work

.PHONY: tools verify-tools

tools:
	flow/fetch-tools.sh

verify-tools:
	flow/verify-tools.sh
