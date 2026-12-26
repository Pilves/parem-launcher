#!/usr/bin/env bash
# Push this branch, wait for its run, download everything and print the results.
# Usage: lab/go.sh "what changed". Waits up to 9 minutes; then run lab/go.sh --wait.
set -uo pipefail
cd "$(dirname "$0")/.."; repo=Pilves/parem-launcher; branch=$(git branch --show-current)
python3 -m py_compile lab/run.py lab/lab.py lab/base.py lab/touch.py && rm -rf lab/__pycache__ && jq -e . lab/legs.json >/dev/null || exit 1
if [ "${1:-}" != --wait ]; then git add -A && git commit -qm "$1" && git push -q origin "HEAD:refs/heads/$branch" || exit 1; fi
sha=$(git rev-parse HEAD); run=
for _ in $(seq 20); do run=$(gh api "repos/$repo/actions/runs?head_sha=$sha" --jq '.workflow_runs[0].id // empty'); [ -n "$run" ] && break; sleep 3; done
[ -n "$run" ] || { echo "no run for $sha"; exit 1; }
for _ in $(seq 11); do case $(gh api "repos/$repo/actions/runs/$run" --jq .status 2>/dev/null) in completed) break;; esac; sleep 45; done
state=$(gh api "repos/$repo/actions/runs/$run" --jq '.status+" "+(.conclusion//"")'); echo "run $run: $state"
case $state in completed*) ;; *) echo "still running: lab/go.sh --wait"; exit 3;; esac
out=/home/pi/projects/.worktrees/lab-out/${branch#lab/}/$run; mkdir -p "$out"; gh run download "$run" --repo $repo --dir "$out"
echo "files: $out"
python3 -I - "$out" <<'P'
import json, pathlib, sys
for f in sorted(pathlib.Path(sys.argv[1]).glob('*/results.json')):
    print('==', f.parent.name)
    for r in json.loads(f.read_text()):
        print({True: 'PASS', False: 'FAIL', None: 'NOTE'}[r['ok']], r['name'], '|', r['detail'][:400])
P
