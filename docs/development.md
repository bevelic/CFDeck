# Development and contribution

**Current tree:** the desktop Demo has a React frontend and a Tauri host. Live integrations and signed releases are in development.

## Toolchain and intended layout

Use the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your target. Desktop builds need Rust, Node, pnpm and a platform toolchain: Xcode on macOS; MSVC C++ build tools and WebView2 on Windows. For Android, install the compatible JDK, SDK platform, build tools, platform tools, command-line tools and NDK (side by side); set JAVA_HOME, ANDROID_HOME and NDK_HOME to the selected installations. Install only the Rust targets for the ABI you build. A system Java shim or an SDK directory alone is not evidence that Android builds work.

Use the versions pinned by the packageManager setting and the project lockfiles. The planned tree separates React features and UI (src/), Rust commands and adapters (src-tauri/src/), Android platform code (src-tauri/gen/android/) and public guides (docs/). Do not commit local research, test-account data, signing keys or machine settings.

## Local loop

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

The app should open in Demo without network credentials. Use synthetic fixtures, a loopback test server and an isolated vault in integration tests; select Live only with dedicated test resources. The .env.example template contains optional test identifiers, with no credentials. Do not add secrets to VITE_* variables: those are compiled into the frontend.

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

Use [Tauri CLI](https://v2.tauri.app/reference/cli/) through the locked project dependency. Desktop bundles are intended to use `pnpm tauri build` on the matching OS; Android release packaging uses the Android build subcommand and its APK option. Check the effective CLI help before locking CI. A browser Vite build does not validate a native bundle.

The checked-in Android project targets SDK 37 and uses Gradle 9.9.2. The ARM64 debug build was verified with NDK 29.0.14206865 and JDK 25. With those tools and environment paths set, install the Rust Android target and build a local APK:

```sh
rustup target add aarch64-linux-android
pnpm tauri android build --target aarch64 --debug --apk
```

The debug APK is for local testing. A public build requires its own signing key.

## Changes and reviews

Keep one behavior per Conventional Commit. Add tests for API shape changes, failure paths and data isolation; include a screenshot from synthetic data for visible changes. API contributions should link the official endpoint, document minimum permissions and state which version and operations were actually exercised. A read-only fallback must not suggest a write succeeded. See [contribution guidelines](../CONTRIBUTING.md) and [asset rules](assets/README.md).
