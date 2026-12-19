#!/usr/bin/env bash
# Run a command while printing memory, swap and disk use every few seconds.
#
# Why (2026-12-19): "Tests (Linux)" died with exit code 143 ("runner has
# received a shutdown signal") or hung until the job timeout, always while
# rustc was compiling udm-gui, and the log never said why. These lines put
# the machine's state in the job log right up to the moment it dies, so the
# next red run shows whether memory or disk ran out.
#
# Usage: tools/ci-resource-watch.sh COMMAND [ARGS...]
# Env:   CI_WATCH_INTERVAL  seconds between samples (default 10)
set -uo pipefail

interval="${CI_WATCH_INTERVAL:-10}"
where="${GITHUB_WORKSPACE:-$PWD}"

sample() {
  awk '/^MemTotal:/{t=$2} /^MemAvailable:/{a=$2} /^SwapTotal:/{st=$2} /^SwapFree:/{sf=$2}
       END{printf "mem used %d/%d MB, swap used %d/%d MB", (t-a)/1024, t/1024, (st-sf)/1024, st/1024}' /proc/meminfo
  printf ', disk free %s MB' "$(df -Pm "$where" | awk 'NR==2{print $4}')"
  printf ', top: %s\n' "$(ps -eo rss=,comm= --sort=-rss | head -n 4 | awk '{printf "%s %dM; ", $2, $1/1024}')"
}

echo "[watch] start: $(nproc) CPUs, $(sample)"
(
  while sleep "$interval"; do
    echo "[watch] $(date -u +%H:%M:%S) $(sample)"
  done
) &
watcher=$!

"$@"
rc=$?

kill "$watcher" 2>/dev/null
wait "$watcher" 2>/dev/null
echo "[watch] end (exit $rc): $(sample)"
exit "$rc"
