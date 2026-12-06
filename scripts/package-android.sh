#!/usr/bin/env bash
set -euo pipefail

release="${CFDECK_RELEASE:-false}"
tools="${ANDROID_HOME:?}/build-tools/36.0.0"
if [[ "$release" == true ]]; then
  for name in ANDROID_KEYSTORE_B64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD ANDROID_SIGNER_SHA256; do
    [[ -n "${!name}" ]] || { echo "::error::Missing $name for signed Android release."; exit 1; }
  done
  tag="$(node scripts/release-version.mjs --tag)"
else
  tag="$(node scripts/release-version.mjs)"
fi

pnpm tauri android build --target aarch64 --apk --ci -- --locked
shopt -s nullglob
packages=(src-tauri/gen/android/app/build/outputs/apk/universal/release/*.apk)
[[ "${#packages[@]}" == 1 ]]
mkdir dist-release
target="dist-release/CFDeck-${tag#v}-android-arm64-v8a.apk"
if [[ "$release" == true ]]; then
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  umask 077
  printf '%s' "$ANDROID_KEYSTORE_B64" | base64 --decode > "$work/keystore"
  "$tools/zipalign" -P 16 -f 4 "${packages[0]}" "$work/aligned.apk"
  "$tools/apksigner" sign --ks "$work/keystore" --ks-key-alias "$ANDROID_KEY_ALIAS" \
    --ks-pass env:ANDROID_KEYSTORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD --out "$target" "$work/aligned.apk"
  verified="$("$tools/apksigner" verify --min-sdk-version 24 --verbose --print-certs "$target")"
  actual="$(printf '%s\n' "$verified" | awk -F ': ' '/^Signer #1 certificate SHA-256 digest:/ {print $2}')"
  expected="$(printf '%s' "$ANDROID_SIGNER_SHA256" | tr -d ':[:space:]' | tr '[:upper:]' '[:lower:]')"
  [[ "$actual" =~ ^[[:xdigit:]]{64}$ && "$actual" == "$expected" ]]
  rm -f "$target.idsig"
else
  cp "${packages[0]}" "$target"
fi

abis="$(unzip -Z1 "$target" | awk -F / '$1 == "lib" && NF > 2 {print $2}' | sort -u)"
[[ "$abis" == 'arm64-v8a' ]]
