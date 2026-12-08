# Building and publishing CFDeck

The **CI** workflow checks the frontend on Ubuntu and runs Rust lint and tests on the standard macOS runner and Windows x64, with an additional Apple Silicon compile check. It runs on pull requests and candidate builds. Run **CI** manually to build packages for all three targets without access to release signing secrets. These workflow artifacts are for build validation. The Android candidate is unsigned and cannot be installed as is.

The **Release** workflow starts when a stable version tag is pushed. It runs CI and builds the installers in parallel. Only after both pass does it upload the installers and SHA256SUMS to a draft. It verifies the uploaded file hashes before publishing. It does not replace assets in a published release.

## Signing policy

The macOS build uses ad hoc signing without notarization. The Windows installers are unsigned. Neither needs paid credentials. The Android APK requires a project-owned signing key; keep a secure backup of the keystore and password so users can install upgrades. Never use a debug key for a public release.

Set GitHub Actions secrets `ANDROID_KEYSTORE_B64` (base64-encoded keystore), `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, and `ANDROID_KEY_PASSWORD`. Set `ANDROID_SIGNER_SHA256` as a repository variable with the public certificate fingerprint. CI checks the ad hoc macOS signature and arm64 disk image, the unsigned Windows x64 binaries, and the matching Android certificate fingerprint and ABI.

See [Tauri ad hoc signing](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing) and [Android apksigner](https://developer.android.com/tools/apksigner). Keep secrets out of shell history, screenshots, issue reports, and version control.

## Release checklist

1. Verify the affected behavior locally. For changes to signing, installation, native integration, or credential storage, exercise the relevant install, upgrade, permissions, or recovery path. Reuse checks that already passed for the same code; the release workflow runs the full gates and packages the installers once.
2. Set the same version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock`. Move the release entries in `CHANGELOG.md` under the matching version heading. Check the version with `node scripts/release-version.mjs`.
3. Push the verified commit and its annotated version tag. Use a new version for a correction to packages that are already published.
4. Confirm the release is public and all four installers download and match SHA256SUMS. Then update the website to point to the verified release. Keep the [website copy](../site/README.md) and both READMEs in sync when a release changes the Cloudflare tools users can access.

Maintainers can push an approved release candidate to the exact branch `codex/release-candidate` to exercise unsigned packaging before changing the default branch. Candidates are CI artifacts only.
