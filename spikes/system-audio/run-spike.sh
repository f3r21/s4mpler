#!/bin/bash
# PROTOTYPE for ticket #6 (M0-05). Builds an ad-hoc signed app bundle that
# records system audio through cpal, runs it, rebuilds it with a different
# cdhash and runs it again, then writes results/<timestamp>/summary.md.
#
# Run it yourself, in Terminal, on the Mac under test:
#   spikes/system-audio/run-spike.sh
# It asks three yes/no questions; answer them, then paste summary.md back.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
RESULTS="$HERE/results/$(date +%Y%m%d-%H%M%S)"
APP="$HERE/target/SystemAudioSpike.app"
BUNDLE_ID="io.github.f3r21.s4mpler.spike.systemaudio"
RECORD_SECONDS=8
SUMMARY="$RESULTS/summary.md"
mkdir -p "$RESULTS"

say() { echo "$*" | tee -a "$SUMMARY"; }
block() { echo '```' >>"$SUMMARY"; cat >>"$SUMMARY"; echo '```' >>"$SUMMARY"; }

build_app() {
  local nonce="$1"
  SPIKE_BUILD_NONCE="$nonce" cargo build --release --manifest-path "$HERE/Cargo.toml"
  mkdir -p "$APP/Contents/MacOS"
  cp "$HERE/target/release/system-audio-spike" "$APP/Contents/MacOS/system-audio-spike"
  cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleName</key><string>SystemAudioSpike</string>
  <key>CFBundleExecutable</key><string>system-audio-spike</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$nonce</string>
  <key>CFBundleShortVersionString</key><string>0.0.0</string>
  <key>LSMinimumSystemVersion</key><string>14.6</string>
  <key>NSAudioCaptureUsageDescription</key><string>s4mpler spike: records system audio to test cpal loopback capture.</string>
</dict>
</plist>
EOF
  codesign --force --sign - "$APP"
  say ""
  say "### Build $nonce"
  { codesign -dvvv "$APP" 2>&1 | grep -E '^(Identifier|Format|CodeDirectory|Signature|CDHash)'
    codesign -d -r- "$APP" 2>&1 | grep -i designated; } | block
}

run_app() {
  local name="$1"
  say ""
  say "### Run $name"
  # Something must be playing, or a granted tap and a denied one both record silence.
  ( while :; do afplay /System/Library/Sounds/Submarine.aiff; done ) &
  local player=$!
  # `open` makes the app its own responsible process for TCC; running the
  # binary directly from Terminal would ask for Terminal's permission instead.
  open -W -n "$APP" --args --out "$RESULTS/$name" --seconds "$RECORD_SECONDS" || true
  kill "$player" 2>/dev/null || true
  wait "$player" 2>/dev/null || true
  if [ -f "$RESULTS/$name.log" ]; then block <"$RESULTS/$name.log"; else say "(no log written)"; fi
}

ask() {
  local question="$1" answer
  read -r -p "$question " answer
  say "- $question **$answer**"
}

say "# System-audio spike results"
say ""
{ sw_vers; uname -m; date -u; } | block
say "tccutil reset (clean state for this bundle id):"
tccutil reset AudioCapture "$BUNDLE_ID" 2>&1 | block || true

echo
echo ">>> Run 1: a permission prompt should appear. Read it, note its exact wording, and click Allow."
build_app A
run_app run1-buildA-first
ask "Run 1: did a permission prompt appear? Paste its title and text (or 'none'):"
ask "Run 1: did you allow it? (yes/no)"

echo
echo ">>> Run 2: same build, no prompt expected."
run_app run2-buildA-again

echo
echo ">>> Run 3: rebuilt binary (new cdhash). Watch for a prompt; click Allow if one appears."
build_app B
run_app run3-buildB-after-rebuild
ask "Run 3 (after rebuild): did a permission prompt appear again? (yes/no, plus its wording if different)"
ask "Where does SystemAudioSpike appear in System Settings > Privacy & Security (pane name), and is it on?"

echo
echo "Done. Paste the contents of this file back:"
echo "  $SUMMARY"
