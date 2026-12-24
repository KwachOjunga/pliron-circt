#!/bin/bash
# image.sh <name|exists|build|pull|push|doctor|shell|run <command...>>: the physical-design image.
#
# Its tag is a checksum of the files that it is made from, so a checkout always
# finds the image that belongs to it. Needs docker or podman; set
# CONTAINER_ENGINE to choose.

set -euo pipefail
source "$(dirname "$0")/tools.sh"

inputs=(Containerfile build-signoff.sh install-pdk.sh
    versions.lock tools.sh checks.sh doctor.sh)
tag="$(cd "$FLOW_DIR" && sha256sum "${inputs[@]}" | sha256sum | cut -c1-16)"
image="${FLOW_IMAGE:-ghcr.io/kwachojunga/pliron-circt-flow}:$tag"

engine="${CONTAINER_ENGINE:-$(command -v podman || command -v docker || true)}"
if [ -z "$engine" ] && [ "${1:-}" != name ]; then
    echo "error: needs docker or podman" >&2
    exit 1
fi

case "${1:-}" in
    name) echo "$image" ;;
    exists) "$engine" image inspect "$image" > /dev/null 2>&1 ;;
    build)
        args=()
        for key in BASE_IMAGE ORFS_IMAGE MAGIC_COMMIT MAGIC_SHA256 NETGEN_COMMIT \
            NETGEN_SHA256 PDK_URL PDK_COMMON_SHA256 SKY130_PR_SHA256 SKY130_HD_SHA256; do
            args+=(--build-arg "$key=${!key}")
        done
        "$engine" build "${args[@]}" --tag "$image" \
            --label org.opencontainers.image.source=https://github.com/KwachOjunga/pliron-circt \
            --file "$FLOW_DIR/Containerfile" "$FLOW_DIR"
        ;;
    pull | push) "$engine" "$1" "$image" ;;
    doctor) "$engine" run --rm "$image" /opt/pliron-circt/doctor.sh ;;
    shell) "$engine" run --rm -it --volume "$FLOW_DIR/..:/work" --workdir /work "$image" bash ;;
    # The command sees the current directory, and nothing else of this machine.
    run)
        user=()
        # With docker, root in the container is root here. With podman it is not.
        if [ "$(basename "$engine")" = docker ]; then
            user=(--user "$(id -u):$(id -g)" --env HOME=/tmp)
        fi
        "$engine" run --rm "${user[@]}" --volume "$PWD:$PWD" --workdir "$PWD" "$image" "${@:2}"
        ;;
    *)
        echo "usage: $0 <name|exists|build|pull|push|doctor|shell|run <command...>>" >&2
        exit 2
        ;;
esac
