#!/usr/bin/env bash
# Builds the image, starts orch with Postgres (compose.yaml), and runs a chain end to end with the
# demo tool: a file dropped in a watched folder is fingerprinted, the fingerprint turned into a
# note, both committed to the store with their provenance.
# Usage: deploy/smoke-test.sh [podman|docker]
set -euo pipefail
engine="${1:-podman}"
root="$(cd "$(dirname "$0")/.." && pwd)"
data="$(mktemp -d)"
export ORCH_DATA="$data" POSTGRES_PASSWORD="smoke-$$"
compose=("$engine" compose -p orch-smoke -f "$root/deploy/compose.yaml")
trap '"${compose[@]}" down -v > /dev/null 2>&1 || true; rm -rf "$data"' EXIT

"$engine" build -f "$root/deploy/Containerfile" -t localhost/orch:latest "$root"
mkdir -p "$data/incoming"
chmod -R a+rwX "$data"
"${compose[@]}" up -d
orch() { "${compose[@]}" exec -T conductor orch "$@"; }

for _ in $(seq 60); do orch project list > /dev/null 2>&1 && break; sleep 1; done
orch project new smoke --description "deploy/smoke-test.sh"
orch tool add -- orch demo-tool
cat > "$data/demo.toml" <<'SPEC'
schema_version = 1

[trigger]
kind = "raw/bin"
watch = { folder = "/data/incoming", pattern = "*.bin", stable_secs = 2 }

[[steps]]
id = "fingerprint"
tool = "orch-demo"
operation = "fingerprint"
inputs = { data = "trigger" }

[[steps]]
id = "note"
tool = "orch-demo"
operation = "note"
inputs = { summary = "fingerprint.summary" }
recipe = { title = "Smoke test" }
SPEC
orch pipeline add smoke /data/demo.toml

head -c 4096 /dev/urandom > "$data/incoming/recording.bin"
for _ in $(seq 120); do
    succeeded=$(orch runs list --project smoke --state succeeded | wc -l)
    [ "$succeeded" -ge 2 ] && break
    sleep 1
done
orch runs list --project smoke
[ "$succeeded" -ge 2 ] || { echo "smoke test failed: $succeeded of 2 runs succeeded"; "${compose[@]}" logs; exit 1; }
orch chains smoke | grep -q '"state":"done"' || { echo "smoke test failed: the chain is not done"; exit 1; }
orch artifacts smoke --kind file/markdown | grep -q '"file/markdown"'
echo "smoke test passed"
