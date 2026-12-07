#!/usr/bin/env bash
# The M0 end-to-end scenario (#8), written from spec #1 alone. Run from a clean checkout:
#   clean checkout -> cargo xtask ci -> cargo xtask bundle
#   -> app on the simulated audio device -> key 1 -> test sound captured.
#   scripts/m0-scenario.sh
set -euo pipefail

step() { echo "== $1"; }
fail() { echo "m0-scenario: $1" >&2; exit 1; }

step "S1 clean checkout"
[ -z "$(git status --porcelain)" ] || fail "the working tree is not clean"
[ ! -e target ] || fail "target/ exists; start from a fresh checkout"

step "S2 cargo xtask ci"
cargo xtask ci

step "S3 cargo xtask bundle"
cargo xtask bundle
app=target/bundle/s4mpler.app
plist="$app/Contents/Info.plist"
key() { plutil -extract "$1" raw -o - "$plist"; }
[ "$(key CFBundleIdentifier)" = io.github.f3r21.s4mpler ] || fail "wrong CFBundleIdentifier"
[ "$(key LSMinimumSystemVersion)" = 14.6 ] || fail "wrong LSMinimumSystemVersion"
[ -n "$(key NSMicrophoneUsageDescription)" ] || fail "empty NSMicrophoneUsageDescription"
pkgid="$(cargo pkgid --package s4mpler-app)"
version="${pkgid##*[#@]}"
[ "$(key CFBundleShortVersionString)" = "$version" ] || fail "bundle version is not $version"
executable="$app/Contents/MacOS/$(key CFBundleExecutable)"
[ -x "$executable" ] || fail "no executable at $executable"
lipo -archs "$executable" | grep -qw arm64 || fail "the executable is not arm64"
codesign --verify --deep --strict --verbose=2 "$app"

step "S4-S5 app on the simulated device, key 1, test sound captured"
cargo test --locked --package s4mpler-app --test app -- --exact \
  m0_ac_07_scenario_key_1_plays_the_golden_test_sound

step "S6 nothing in the checkout changed"
[ -z "$(git status --porcelain)" ] || { git status --porcelain; fail "the scenario changed tracked files"; }

echo "m0-scenario: passed"
