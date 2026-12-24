#!/usr/bin/env bash
# One process per case keeps RSS and peak measurements independent.
set -euo pipefail
export LC_ALL=C
out=${1:-target/allocator-probe}
mkdir -p "$out"
export MI_PROBE_ROUNDS="${MI_PROBE_ROUNDS:-12}"
export MI_PROBE_BATCH=1
bin=$(cargo test --locked --release -p rustfs-mimalloc --test allocator_stress \
    --no-run --message-format=json-render-diagnostics |
    jq -er 'select(.reason == "compiler-artifact" and .target.name == "allocator_stress" and .executable != null) | .executable')
test -x "$bin"

probe() {
    local size=$1 workers=$2 contiguous=$3 mode=$4
    local log="$out/size-$size-workers-$workers-range-$contiguous-$mode.log"
    MI_PROBE_SIZE=$size MI_PROBE_WORKERS=$workers MI_PROBE_CONTIGUOUS=$contiguous \
        MI_PROBE_COLLECT=$mode "$bin" --ignored --exact page_refill_and_remote_free_probe \
        --nocapture >"$log" 2>&1 || { cat "$log" >&2; return 1; }
    # An obsolete test name can exit successfully with zero tests.
    grep -q '^test result: ok. 1 passed;' "$log"
    test "$(grep -c '^size=' "$log")" -eq "$MI_PROBE_ROUNDS"
    grep -E '^(size=.* round=0 |idle=)' "$log"
}

for size in 16 73 128 512; do
    probe "$size" 0 1 force
    probe "$size" 1 1 force
    probe "$size" 4 0 force
    probe "$size" 4 1 force
done
probe 512 4 1 none
probe 512 4 1 normal
