# The checks that verify-tools.sh and doctor.sh are made of. Source this file.
# It makes a temporary directory, $work, and removes it at the end.

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failed=0

pass() { echo "ok    $1"; }
fail() {
    echo "FAIL  $1"
    if [ -s "$work/log" ]; then
        tail -n 15 "$work/log" | sed 's/^/      /'
    fi
    failed=1
}
# check <what> <command...>: the command must succeed.
check() {
    local what="$1"
    shift
    if "$@" > "$work/log" 2>&1; then pass "$what"; else fail "$what"; fi
}
# expect <what> <text> <command...>: the output must contain the text,
# whatever the exit code, because some tools exit with 0 also when they fail.
expect() {
    local what="$1" text="$2"
    shift 2
    "$@" > "$work/log" 2>&1 || true
    if grep -qF -- "$text" "$work/log"; then pass "$what"; else fail "$what"; fi
}
# finish: report, and exit with 1 if a check failed.
finish() {
    if [ "$failed" = 0 ]; then
        echo "all tools work"
    else
        echo "some checks failed" >&2
    fi
    exit "$failed"
}
