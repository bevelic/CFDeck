# Building and publishing CFDeck

The **CI** workflow checks the frontend on Ubuntu and runs Rust lint and tests on macOS arm64 and Windows x64. Run **CI** manually to build packages for all three targets without access to release signing secrets. These workflow artifacts are for build validation. The Android candidate is unsigned and cannot be installed as is.

The **Release** workflow starts when a stable version tag is pushed. It checks versions, runs CI, builds and verifies signed installers, then uploads them and SHA256SUMS to a draft. It verifies the uploaded file hashes before publishing. It does not replace assets in a published release.

## Repository setup for a signed release

Keep credentials in GitHub Actions secrets. Use signing identities owned by the project, and keep a secure backup of the Android signing key so users can install upgrades.

| Platform | GitHub Actions configuration | Verification |
|---|---|---|
| macOS Apple Silicon | `APPLE_CERTIFICATE` (base64 PKCS#12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID` | Check the Developer ID signature and notarization ticket for the DMG. |
| Windows 11 x64 | `WINDOWS_CERTIFICATE_B64` (base64 PKCS#12 with an exportable signing key), `WINDOWS_CERTIFICATE_PASSWORD` | Check the x64 application and the Authenticode signatures and timestamps of the application and both installers. If the signing key is held by a hardware or cloud signing service, adapt the workflow to that service’s Tauri sign command. |
| Android arm64-v8a | `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`; repository variable `ANDROID_SIGNER_SHA256` (public SHA-256 fingerprint of the release certificate) | Align and sign the APK, compare its signature fingerprint, and verify its only packaged ABI is arm64-v8a. |

See the official [Tauri macOS signing](https://v2.tauri.app/distribute/sign/macos/), [Windows signing](https://v2.tauri.app/distribute/sign/windows/), and [Android apksigner](https://developer.android.com/tools/apksigner) guides. Keep secrets out of shell history, screenshots, issue reports, and version control.

## Release checklist

1. On the candidate commit, verify installation, app launch, upgrade with the same signer, and uninstall on supported devices. Review account isolation, read-only mode, accessibility, native shortcuts, Android sharing and permission failures. Confirm the installer binaries come from that commit.
2. Set the same version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`. Move the release entries in `CHANGELOG.md` under the matching version heading. Check the version with `node scripts/release-version.mjs`.
3. Push the verified commit and its annotated version tag. Use a new version for a correction to packages that are already published.

Maintainers can push an approved release candidate to the exact branch `codex/release-candidate` to exercise unsigned packaging before changing the default branch. Candidates are CI artifacts only.
