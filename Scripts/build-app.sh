#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CONFIG="${1:-debug}"
APP="$ROOT/Bartrim.app"

cd "$ROOT"
if [[ "$CONFIG" == "release" ]]; then
  cargo build --release
  BIN="$ROOT/target/release/bartrim"
else
  cargo build
  BIN="$ROOT/target/debug/bartrim"
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Bartrim"
cp "$ROOT/Resources/Info.plist" "$APP/Contents/Info.plist"
echo -n "APPL????" > "$APP/Contents/PkgInfo"
codesign --force --sign - --timestamp=none "$APP" >/dev/null
echo "Built $APP"
