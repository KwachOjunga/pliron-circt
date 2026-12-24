# External tools. The Rust crates are built with cargo; see docs/testing.md.
#
#   make tools         download the tools pinned in flow/versions.lock
#   make verify-tools  check their versions, and that they work
#   make benchmarks    download the circuits pinned in flow/benchmarks.lock
#
# The physical-design tools are in a container image, which CI builds:
#
#   make flow-pull     download the image of this checkout
#   make flow-doctor   check the tools in it
#   make flow-shell    open a shell in it, with the repository at /work
#   make flow-build    build it here, which needs about 15 GB

.PHONY: tools verify-tools benchmarks flow-pull flow-doctor flow-shell flow-build

tools:
	flow/fetch-tools.sh

verify-tools:
	flow/verify-tools.sh

benchmarks:
	flow/fetch-benchmarks.sh

flow-pull flow-doctor flow-shell flow-build:
	flow/image.sh $(@:flow-%=%)
