#!/usr/bin/env bash
# Unpacks an archive made by package.sh and runs the self-test of the programs in it, which also
# imports a small Modan2 library.
# Usage: prototypes/smoke.sh ARCHIVE SCREENS_DIR [APP...]
set -euo pipefail

archive=$1 screens=$2
shift 2
apps=("$@")
[ ${#apps[@]} -gt 0 ] || apps=(egui tauri)
mkdir -p "$screens"
work=$(mktemp -d)
library=$(cd "$(dirname "$0")/.." && pwd)/crates/modan3-core/tests/fixtures/modan2_library/Modan2.db

case "$(uname -s)" in
  Linux) tar -xzf "$archive" -C "$work" ;;
  Darwin) ditto -x -k "$archive" "$work" ;;
  *) 7z x "-o$work" "$archive" > /dev/null; screens=$(cygpath -w "$screens")
    library=$(cygpath -w "$library") ;;
esac

failed=0
for app in "${apps[@]}"; do
  case "$(uname -s)" in
    Linux) program=("$work"/*/modan3-"$app") ;;
    Darwin) program=("$work"/*/*"$app"*.app/Contents/MacOS/modan3-"$app") ;;
    *) program=("$work"/*/modan3-"$app".exe) ;;
  esac
  echo "== $app: ${program[0]}"
  # Through a pipe, so that bash also waits for a Windows program without a console.
  "${program[0]}" --self-test "$screens" "$library" 2>&1 | tee "$work/$app.log" || failed=1
  # The exit code alone would pass a program that ignored the option.
  grep -q "^self-test passed" "$work/$app.log" || failed=1
done
exit $failed
