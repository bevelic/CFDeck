# Development and contribution

CFDeck organizes Cloudflare operations by area: domains, networking, R2 and email, and edge and AI. Overview brings their status together. If you add a provider, keep its setup and permissions separate from the core Cloudflare connection.

## Toolchain and layout

Use the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your target. Desktop builds need Rust, Node, pnpm and a platform toolchain: Xcode on macOS; MSVC C++ build tools and WebView2 on Windows. For Android, install the compatible JDK, SDK platform, build tools, platform tools, command-line tools and NDK (side by side); set JAVA_HOME, ANDROID_HOME and NDK_HOME to the selected installations. Install only the Rust targets for the ABI you build. A system Java shim or an SDK directory alone is not evidence that Android builds work.

Use the versions pinned by the packageManager setting and the project lockfiles. React features and UI live in `src/`, Rust commands and provider adapters in `src-tauri/src/`, and Android code in `src-tauri/gen/android/`. Do not commit local research, test-account data, signing keys or machine settings.

## Local loop

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

With a fresh profile, CFDeck opens the Cloudflare connection form. Use **Settings → View sample data** to check the interface without credentials. Use synthetic fixtures, a loopback test server and isolated storage for automated tests, and dedicated accounts for provider integration. `.env.example` contains optional test identifiers. Never put secrets in `VITE_*` variables; Vite compiles them into the frontend.

The quality gate, from the repository root (Rust uses the Tauri crate's manifest):

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
pnpm exec tsc --noEmit
pnpm exec eslint . --max-warnings 0
pnpm test
pnpm exec vite build
```

Use the locked [Tauri CLI](https://v2.tauri.app/reference/cli/) to build each supported installer on the matching host. A Windows Server GitHub Actions runner can build the Windows installers; verify installation and upgrade on Windows 11 x64 separately. A Vite build does not validate an installer.

| Release platform | Build command | Artifact |
|---|---|---|
| macOS Apple Silicon (arm64) | `pnpm tauri build --target aarch64-apple-darwin --bundles dmg` | DMG |
| Windows 11 x64 | `pnpm tauri build --target x86_64-pc-windows-msvc --bundles msi,nsis` | MSI and EXE |
| Android arm64-v8a | `pnpm tauri android build --target aarch64 --apk` | APK (sign the release package) |

The checked-in Android project targets SDK 37 and uses Gradle 9.9.2. The ARM64 debug build was verified with NDK 29.0.14206865 and JDK 25. With those tools and environment paths set, install the Rust Android target and build a local APK:

```sh
rustup target add aarch64-linux-android
pnpm tauri android build --target aarch64 --debug --apk
```

The debug APK is for local testing. For the three-target GitHub workflow, signature verification and release checklist, see [Building and publishing CFDeck](releasing.md).

## Changes and reviews

Keep one behavior per Conventional Commit. Add tests for API shape changes, failure paths and data isolation; include a screenshot from synthetic data for visible changes. API contributions should link the official endpoint, document minimum permissions and state which version and operations were actually exercised. A read-only fallback must not suggest a write succeeded. See [contribution guidelines](../CONTRIBUTING.md) and [asset rules](assets/README.md).
