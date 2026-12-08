# Contributing to CFDeck

CFDeck puts frequently used Cloudflare operations in one app. When proposing a feature, name the Cloudflare service or optional integration and describe the everyday task it helps with.

Provider adapter contributions should verify the API contract, permission requirement and platform assumptions. Link the relevant official specification and identify the product or server version. Mark observations from your own account as observations; redact its identity and all request credentials.

For implementation changes, follow [the development guide](docs/development.md), keep the diff scoped to one behavior, and use a Conventional Commit prefix: feat, fix, docs, refactor, test, ci or chore. Explain what a user can now do, the platforms tested and any limitations. A UI change should include a Demo screenshot or an accessible reproduction sequence. For an adapter, cover both a success case and a realistic failure such as missing permission, a partial result or a rate limit.

Never include a live token, signing material, mailbox contents, private topology or full HTTP trace in a PR. Report security issues using [the security policy](SECURITY.md). By contributing, you agree that your contribution may be distributed under the project's [MIT license](LICENSE).
