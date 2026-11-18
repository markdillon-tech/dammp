#!/bin/zsh
# Build a personal macOS bundle. No runtime-service installation or runtime-data edits.
set -euo pipefail
task_root="$(cd "$(dirname "$0")/.." && pwd)"
task_mode="${1:-}"
if [[ -n "$task_mode" && "$task_mode" != --install ]]; then
  print -u2 'Usage: scripts/package.sh [--install]'
  exit 2
fi
task_install="/Applications/DAMMP.app"
if [[ "$task_mode" == --install ]]; then
  while read -r task_pid task_command; do
    if [[ "$task_command" == "$task_install/Contents/MacOS/dammp" ]]; then
      print -u2 'Close DAMMP before installing a replacement bundle.'
      exit 1
    fi
  done < <(/bin/ps ax -o pid=,command=)
fi
task_scratch="$(/usr/bin/mktemp -d /private/tmp/dammp-package.XXXXXX)"
task_target="${CARGO_TARGET_DIR:-$task_root/manager/target}"
if [[ "$task_target" != /* ]]; then task_target="$PWD/$task_target"; fi
cargo build --manifest-path "$task_root/manager/Cargo.toml" --release --locked --target-dir "$task_target"
/usr/bin/swift "$task_root/manager/icon.swift" "$task_scratch/icon.png"
mkdir -p "$task_scratch/DAMMP.iconset"
for task_size in 16 32 128 256 512; do
  /usr/bin/sips -z "$task_size" "$task_size" "$task_scratch/icon.png" --out "$task_scratch/DAMMP.iconset/icon_${task_size}x${task_size}.png" >/dev/null
  task_double=$((task_size * 2))
  /usr/bin/sips -z "$task_double" "$task_double" "$task_scratch/icon.png" --out "$task_scratch/DAMMP.iconset/icon_${task_size}x${task_size}@2x.png" >/dev/null
done
/usr/bin/iconutil -c icns "$task_scratch/DAMMP.iconset" -o "$task_scratch/DillonStack.icns"
task_stage="$task_scratch/DAMMP.app"
mkdir -p "$task_stage/Contents/MacOS" "$task_stage/Contents/Resources"
python3 "$task_root/scripts/prepare-phpmyadmin.py"
cp "$task_root/work/phpmyadmin-vendor.tar.gz" "$task_stage/Contents/Resources/"
cp "$task_target/release/dammp" "$task_stage/Contents/MacOS/"
cp "$task_root/manager/Info.plist" "$task_stage/Contents/"
cp "$task_scratch/DillonStack.icns" "$task_stage/Contents/Resources/"
cp "$task_root/README.md" "$task_stage/Contents/Resources/"
/usr/bin/plutil -lint "$task_stage/Contents/Info.plist"
/usr/bin/codesign --force --sign - "$task_stage"
/usr/bin/codesign --verify --strict "$task_stage"
task_stamp="$(TZ=Asia/Kuala_Lumpur /bin/date +%Y%m%d-%H%M%S)"
mkdir -p "$task_root/outputs" "$task_root/work/package-history"
task_output="$task_root/outputs/DAMMP.app"
if [[ -e "$task_output" ]]; then
  mv "$task_output" "$task_root/work/package-history/DAMMP-output-$task_stamp.app"
fi
/usr/bin/ditto "$task_stage" "$task_output"
if [[ "$task_mode" == --install ]]; then
  mkdir -p /Applications
  if [[ -e "$task_install" ]]; then
    mv "$task_install" "$task_root/work/package-history/DAMMP-installed-$task_stamp.app"
  fi
  /usr/bin/ditto "$task_stage" "$task_install"
  /usr/bin/codesign --verify --strict "$task_install"
  print "Installed: $task_install"
fi
print "Packaged: $task_output"
