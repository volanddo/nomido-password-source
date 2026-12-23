# Upstream sources

Each component is a snapshot of an upstream release, imported without upstream git
history on 2026-11-09. For every component the first commit is the unmodified import and
the second commit is the strip, so `git diff <import> <strip> -- <dir>` shows exactly what
changed relative to upstream.

| Directory | Upstream | Tag | Commit | Licence |
|---|---|---|---|---|
| `backend/` | https://github.com/dani-garcia/vaultwarden | `1.37.5` | `6ed6921cc2b0e03b4d74189574d2a5e71c512e97` | AGPL-3.0-only (`backend/LICENSE.txt`) |
| `ios/` | https://github.com/bitwarden/ios | `v2026.10.1-bwpm` | `779a17564dd4279568d7e9258d261209a8192894` | GPL-3.0 (`ios/LICENSE.txt`) |
| `android/` | https://github.com/bitwarden/android | `v2026.10.1-bwpm` | `1470154cf3d3d0511cdbe5bfc6493971b6478edf` | GPL-3.0 (`android/LICENSE.txt`) |
| `extension/` | https://github.com/bitwarden/clients | `browser-v2026.10.2` | `a540dcdb74db44fd90d20d721ef91a7225d5a34f` | GPL-3.0 (`extension/LICENSE.txt`, `extension/LICENSE_GPL.txt`) |

These were the latest stable (non-prerelease) releases of each repository on the import
date. The derived code stays under the upstream licence of its component. Upstream
`LICENSE` files and per-file copyright headers are unchanged.

After the import and strip, all four components were renamed to Nomidocloud Password (see
"Renamed" below). Removed artwork is listed in `ASSETS_TODO.md`. Bitwarden cloud endpoints
that were removed, and links that still point at Bitwarden, are listed in
`ENDPOINTS_TODO.md`.

## What was removed

### `backend/` (Vaultwarden)

- `.github/`: CI and release workflows, funding, CODEOWNERS, issue templates, and the
  security-contact image. `SECURITY.md` and `.pre-commit-config.yaml` were edited where
  they pointed into it.
- Nothing else. Vaultwarden contains no Bitwarden-licensed code, no Bitwarden artwork and
  no embedded telemetry keys. Its own Vaultwarden logos were kept by the strip and
  removed later by the rename (see `ASSETS_TODO.md`).

Things to know for later steps:

- The web vault is not in this tree. `Dockerfile` and `docker/` pull the prebuilt
  `docker.io/vaultwarden/web-vault` image.
- At import, `src/config.rs` and `.env.template` defaulted the mobile push relay to
  Bitwarden's push and identity servers and the fill-assist rules URL to Bitwarden's
  feed. `src/api/web.rs` served an `apple-app-site-association` listing Bitwarden's iOS
  app ids. All three were changed by the rename (see below and `ENDPOINTS_TODO.md`). The
  admin diagnostics GitHub release polling was removed in plan `7.backend.1`.

### `ios/` (bitwarden/ios)

- Bitwarden artwork: app icons for all targets (asset-catalog icon sets and Icon Composer
  `.icon` bundles), logos and wordmarks, the shield glyph, watch complication icons,
  extension-setup screenshots and the autofill animations that show the Bitwarden logo.
  Asset-catalog slots were kept but emptied.
- All 86 `__Snapshots__` directories (834 reference screenshots of the Bitwarden-branded
  UI used by snapshot tests). They have to be re-recorded after the rebrand.
- `.github/`, `fastlane/` (Fastfile, Appfile and App Store metadata for both apps),
  `crowdin.yml`.
- Signing: Bitwarden's Apple team id in `Configs/Common-*.xcconfig` (now empty), and
  `Scripts/select_variant.sh`, `Scripts-bwa/select_variant.sh`,
  `Scripts/configure_provisioning_profiles.sh`, `Scripts/download-artifacts.sh`.
- `.claude/` (upstream's agent configuration).
- No Bitwarden-licensed code exists in this repository.

Kept on purpose: the Authenticator and TestHarness apps (the task was to vendor the
repository; only their artwork was stripped), the placeholder `GoogleService-Info.plist`
files (they contain no real keys), and the Firebase Crashlytics package dependency.

### `android/` (bitwarden/android)

- Bitwarden artwork: launcher icon layers (main, beta and release variants, and the
  Authenticator app), logos and wordmarks, the shield and notification glyphs, and the
  autofill setup animations. The files were deleted; references to them remain.
- `.github/`, `fastlane/`, `app/src/fdroid/fastlane/` (F-Droid listing text, removed in a
  separate follow-up commit), `crowdin.yml`, `scripts/download-artifacts.sh`,
  `scripts/release-notes.sh`.
- Signing: `keystores/` (Bitwarden's debug keystores) and the `signingConfigs` blocks in
  `app/build.gradle.kts` and `authenticator/build.gradle.kts` that pointed at them. Debug
  builds now fall back to the local default Android debug key.
- Telemetry: `app/src/standardDebug/google-services.json` and
  `authenticator/src/debug/google-services.json` (API keys of Bitwarden's `bitwarden-dev`
  Firebase project).
- `.claude/` and `.mcp.json` (upstream's agent configuration; the MCP entry ran
  `npm install` on first use).
- No Bitwarden-licensed code exists in this repository.

Kept on purpose: the Authenticator and TestHarness apps, the Google Services and
Crashlytics Gradle plugins (the `standard` flavour needs a `google-services.json` again
before it builds; the `fdroid` flavour does not use them), and the dependency on
`com.bitwarden:sdk-android` from `maven.pkg.github.com/bitwarden/sdk`, which needs a
GitHub token to download.

### `extension/` (bitwarden/clients)

Not imported at all (never entered this repository's history):

- `bitwarden_license/` (`bit-browser`, `bit-cli`, `bit-common`, `bit-desktop`, `bit-web`)
  and `LICENSE_BITWARDEN.txt`: the code under the Bitwarden License v1.0.
- `apps/web`, `apps/desktop`, `apps/cli`, `e2e/`.
- `libs/billing`, `libs/dirt`, `libs/node`, `libs/pam`. The set of libs to keep was
  computed by following every import, `templateUrl`/`styleUrl` and CSS `@import` from
  `apps/browser` through the `tsconfig.base.json` path aliases; the closure reaches no
  file in the removed apps or in `bitwarden_license/`. `libs/pricing` and
  `libs/subscription` are not reached from the extension but are imported by
  `libs/common`, so they were kept. `libs/eslint`, `libs/nx-plugin` and `libs/shared` are
  kept because the root lint and Nx configuration use them.
- `.cargo/`, `.devcontainer/`, `.claude/`, `.mcp.json`.

Removed in the strip commit:

- Bitwarden artwork: extension and toolbar icons, logos, the Safari wrapper app icon,
  screenshots that show the logo, the download QR code, the shield source SVG, and the
  markup of 19 inline logo SVGs.
- `.github/`, `.husky/`, `.codescene/`, `.vscode/`, `.debug/`, `clients.code-workspace`,
  `.git-blame-ignore-revs`, `apps/browser/store/` (store listings in 64 languages, store
  icons and screenshots, the Windows package manifest), `apps/browser/crowdin.yml`,
  `apps/browser/beta-release.json`.
- Bitwarden's Apple team id in `apps/browser/src/safari/desktop.xcodeproj`.
- References to the code that was not imported: the `*:bit:*` npm scripts and
  `commercial-*` Nx configurations of `apps/browser`, tsconfig paths and includes, Jest
  projects, the `bit-web` / `web` / `desktop` projects in `angular.json`, Storybook and
  Tailwind globs, the `e2e` and `desktop_native/napi` workspaces, the
  `@bitwarden/commercial-sdk-internal` and `@bitwarden/desktop-napi` dependencies, the
  desktop app's Rust tooling scripts, `scripts/sdk-internal-versions.ts`,
  `scripts/dep-ownership.ts`, `docs/using-nx-to-build-projects.md` and the `prepare`
  (husky) script. `package-lock.json` was regenerated with
  `npm install --package-lock-only --ignore-scripts`; no dependency version changed.
- Upstream agent instructions, replaced by `extension/AGENTS.md` (their technical
  conventions were carried over): `extension/apps/browser/CLAUDE.md`,
  `extension/libs/components/CLAUDE.md`, `extension/libs/auth/CLAUDE.md`,
  `extension/libs/common/src/auth/CLAUDE.md`,
  `extension/libs/angular/src/auth/CLAUDE.md`.

Left in place deliberately:

- `extension/LICENSE.txt` is upstream's unmodified licence notice. It still names the
  Bitwarden License and `/bitwarden_license`, although no such code is present here. It is
  the only file outside this document that matches a search for "bitwarden license".
- `extension/eslint.config.mjs` still contains lint rules that forbid importing from
  `bitwarden_license/**` and `@bitwarden/bit-*`, and file globs for the removed apps. They
  are guards, not imports, and match nothing now.
- Three Storybook stories import a test helper from the removed web app
  (`libs/auth/src/angular/input-password/input-password.stories.ts`,
  `libs/auth/src/angular/registration/registration-start/registration-start.stories.ts`,
  `libs/vault/src/cipher-form/cipher-form.stories.ts`). They are not part of the
  extension build; Storybook will fail on them.
- `docs/cipher-types.md` and the `scripts/reverse-proxy-emulator` still mention paths in
  the removed apps.
- The dependency on the npm package `@bitwarden/sdk-internal` (GPL-3.0), downloaded at
  install time.

## Renamed

Branch `rename-nomidocloud`, one commit per component:

- backend: `86d4929b`
- extension: `0bf7dd10`
- android: `f1d5d634`, plus `2f1e4c2e` for test fixtures
- ios: `08cf84ad`

`git diff import-upstream rename-nomidocloud -- <dir>` shows the complete change.

### Names and identifiers

| | Value |
|---|---|
| Product name | Nomidocloud Password |
| Authenticator app | Nomidocloud Authenticator |
| iOS bundle id base | `fr.volandd.nomidocloud.password`. Extensions append upstream's suffixes, e.g. `.autofill`, `.find-login-action-extension`, `.share-extension`, `.notification`, `.shared` and the watch app / widget. Frameworks use `fr.volandd.nomidocloud.{password-kit,password-resources,networking,authenticator-bridge-kit}`. |
| iOS Authenticator / test harness | `fr.volandd.nomidocloud.authenticator`, `fr.volandd.nomidocloud.testharness` |
| iOS app group | `group.fr.volandd.nomidocloud.password-authenticator`. Keychain access groups derive from the bundle ids. |
| Apple team id | empty everywhere: the xcconfigs, the Safari project, and `APPLE_TEAM_ID` in `backend/src/api/web.rs` |
| Android applicationId / namespace | `fr.volandd.nomidocloud.password` (with `.dev` / `.beta` suffixes as upstream). Sources moved from `com/x8bit/bitwarden` to `fr/volandd/nomidocloud/password`. |
| Android Authenticator | applicationId `fr.volandd.nomidocloud.authenticator` |
| URL scheme | `nomidocloud-password://`, replacing `bitwarden://`. Used by SSO, Duo, WebAuthn, cookie acquisition and the iOS/Android callbacks. |
| Browser extension | name "Nomidocloud Password", Gecko id `password@nomidocloud.com`, native-messaging host `fr.volandd.nomidocloud.password`, Safari wrapper `fr.volandd.nomidocloud.password.desktop` |
| Server crate / binary | `nomidocloud-password` |
| Docker image | `nomidocloud/password-server`. The config hook is `/etc/nomidocloud-password.sh` and `.d/`. |
| Server user agent | `NomidocloudPassword` (HTTP client) and `nomidocloud-password:Duo/` (Duo) |
| Domain | `nomidocloud.com`, used only where a domain is required: manifest homepage, Gecko id, email addresses in strings |

User-visible strings were rebranded from "Bitwarden" / "Vaultwarden" to "Nomidocloud
Password" in every locale of every component. Exceptions:

- URLs were not touched.
- Licence texts, copyright headers and attribution were not touched. "Bitwarden Inc" and
  "Bitwarden License" are kept wherever they occur.

The About screens carry the attribution "Based on Bitwarden (GPL-3.0) / Vaultwarden
(AGPL-3.0); not affiliated with or endorsed by Bitwarden Inc.":

- extension About dialog
- Android About screen and the Authenticator settings
- iOS `AppInfoService.copyrightString` and the Authenticator settings
- server: `--help`, the startup banner, the 404 page, the admin diagnostics page and the
  plain-text email footer

### Removed during the rename

- Bitwarden cloud defaults:
  - US / EU / FedRAMP region URLs
  - push relay
  - fill assist
  - phishing blocklist
  - the `bitwarden` icon service
  - store and rating links

  The backend and the extension now ship empty values. Android and iOS ship
  `*.unconfigured.invalid` placeholders. Full list in `ENDPOINTS_TODO.md`.
- Bitwarden's associated domains and app links:
  - iOS entitlements
  - Android `autoVerify` filters
  - the Bitwarden domain blocks in Android `network_security_config.xml`
  - Bitwarden's signer digests in `known_authenticator_app_certs`
  - Bitwarden's Android key hash in the server's FIDO `app-id.json`
- Vaultwarden logos in `backend/` (listed in `ASSETS_TODO.md`; the server needs
  replacements to compile).

### Deliberately not renamed

**Wire protocol** (must stay compatible with Bitwarden-protocol servers and clients):

- API paths and JSON field names, e.g. `bitwardenProduct`.
- The `Bitwarden-Client-Name` / `Bitwarden-Client-Version` headers and device-type values.
- The mobile user agents `Bitwarden_Mobile/…` and `Bitwarden_Authenticator_Mobile`, which
  the server parses.
- The SSO token subject `"vaultwarden"`.
- The `/css/vaultwarden.css` route and its `user.vaultwarden.scss` override name, which
  operators' existing customisations depend on.
- The LastPass import callback `bitwarden://import-callback-lp`, which LastPass registers
  on its side.
- Export formats, KDF constants, encryption-type names.

**Storage** (renaming them would lose existing data):

- Database and table names.
- The iOS Core Data model "Bitwarden".
- Keychain and user-defaults keys, e.g. `hasUserDismissedDownloadBitwardenCard`.
- Info.plist keys such as `BitwardenAppIdentifier`.

**Internal symbols**: type, module, file and target names (`BitwardenShared`,
`BitwardenKit`, `com.bitwarden.*` Android library modules, the `@bitwarden/*` npm
workspaces, the `Bitwarden` iOS target and `Bitwarden.entitlements`). None of these is
shown to users. The Android library modules keep `com.bitwarden.*` so they do not collide
with the `com.bitwarden:sdk-android` package.

**Third-party dependencies**: the Bitwarden SDK (`com.bitwarden:sdk-android`,
`@bitwarden/sdk-internal`, the iOS `sdk-swift` package) and its download locations.

**Unresolved**: help, legal and marketing links still point at bitwarden.com, and the
region-matching host lists still name Bitwarden's domains. No replacement pages or hosts
exist yet. Both are listed in `ENDPOINTS_TODO.md`.

## Git history

The unmodified-import commits of `backend/`, `ios/`, `android/` and `extension/` contain
the Bitwarden artwork, upstream CI files, the Android debug keystores and the Firebase
debug configuration that the strip commits then delete. They are therefore still
reachable in this branch's history. Bitwarden-licensed code is not: it was excluded
before the first extension commit.

## Local modifications

Files present at tag `upstream-baseline` are upstream-owned and are edited minimally (root `AGENTS.md` §1.2). Every non-trivial edit of such a file is listed here, one line per file, with the plan that made it.

- `backend/docker/Dockerfile.j2`, `backend/docker/Dockerfile.debian`, `backend/docker/Dockerfile.alpine`: switched the build to the repository-root context `.` (`COPY web/...`, `COPY ./backend/ ...`, `COPY backend/docker/healthcheck.sh backend/docker/start.sh /`) and the npm token BuildKit secret to `id=npm_token` (plan `32.release.1`).
- `backend/docker/docker-bake.hcl`, `backend/docker/bake.sh`, `backend/docker/podman-bake.sh`: build from the repository-root context (`../..`), `backend/docker/Dockerfile.*` dockerfile paths, `WEB_BUILD_ID` variable, no `web` named context (plan `32.release.1`).
- `backend/docker/Dockerfile.j2`: `web-builder` stage copies no `web/.npmrc`, mounts no npm token and runs plain `npm ci` (plan `36.release.1`).
- `backend/docker/Dockerfile.debian`: same `web-builder` change as `Dockerfile.j2` (plan `36.release.1`).
- `backend/docker/Dockerfile.alpine`: same `web-builder` change as `Dockerfile.j2` (plan `36.release.1`).

- `backend/src/main.rs`: added `mod nomidocloud;` declaration for Nomidocloud-owned modules (plan `3.backend.1`).
- `backend/.env.template`: pointed repository links to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/Cargo.toml`: pointed `repository` metadata to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/README.md`: rewrote as standalone public source README with AGPL-3.0-only notice, upstream origin, layout, build/test commands and removed outdated missing-logo paragraph (plan `35.backend.1`).
- `backend/SECURITY.md`: pointed source and issue tracker links to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/docker/docker-bake.hcl`: pointed OCI documentation and url labels to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/docker/podman-bake.sh`: pointed OCI documentation and url labels to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/src/config.rs`: pointed discovery cache doc comment and plain-text `ADMIN_TOKEN` notice URL to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/src/main.rs`: pointed missing web-vault error URL to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/src/static/templates/admin/diagnostics.hbs`: pointed diagnostics sharing URL to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `backend/src/static/templates/admin/settings.hbs`: pointed `ADMIN_TOKEN` and backups links to `https://github.com/volanddo/nomido-password-source` (plan `35.backend.1`).
- `extension/apps/browser/src/safari/desktop/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` keys (`icon16.png`, `icon32.png`, `icon128.png`) for macOS Safari wrapper icons (plan `4.extension.1`).
- `extension/libs/angular/src/scss/bwicons/fonts/bwi-font.svg`: regenerated via `npm --prefix extension run icons:build` with Nomidocloud shield glyph (`bitwarden-shield`) (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/angular/src/scss/bwicons/fonts/bwi-font.ttf`: regenerated via `icons:build` with Nomidocloud shield glyph (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/angular/src/scss/bwicons/fonts/bwi-font.woff`: regenerated via `icons:build` with Nomidocloud shield glyph (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/angular/src/scss/bwicons/fonts/bwi-font.woff2`: regenerated via `icons:build` with Nomidocloud shield glyph (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/angular/src/scss/bwicons/styles/style.scss`: regenerated via `icons:build` alongside `bwi-font` (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/angular/src/scss/bwicons/styles/style.css`: regenerated via `icons:build` alongside `bwi-font` (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/admin-console.ts`: populated Nomidocloud Admin Console inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/bitwarden-icon.ts`: populated Nomidocloud rounded-tile shield inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/bitwarden-logo-beta.icon.ts`: populated Nomidocloud Beta horizontal inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/bitwarden-logo.icon.ts`: populated Nomidocloud Password horizontal inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/business-unit-portal.ts`: populated Nomidocloud Business Unit Portal inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/extension-mock-login.ts`: populated Nomidocloud extension login card mock inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/import-bitwarden.icon.ts`: populated Nomidocloud import tile inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/password-manager.ts`: populated Nomidocloud Password Manager nav inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/provider-portal.ts`: populated Nomidocloud Provider Portal nav inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/secrets-manager-alt.ts`: populated Nomidocloud Secrets Manager lockup inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/secrets-manager.ts`: populated Nomidocloud Secrets Manager nav inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/shield.ts`: populated Nomidocloud cloud-shield inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/side-nav-logo-beta.ts`: populated Nomidocloud Sidebar Beta inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/libs/assets/src/svg/svgs/side-nav-logo.ts`: populated Nomidocloud Sidebar inline `BitSvg` markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/apps/browser/src/autofill/content/components/icons/shield.ts`: populated Lit `Shield` autofill inline SVG path (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/apps/browser/src/autofill/utils/svg-icons.ts`: populated `logoIcon` and `logoLockedIcon` SVG markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/apps/browser/src/autofill/popup/default-password-manager/default-password-manager-illustrations.ts`: populated `DefaultPasswordIconLight` and `DefaultPasswordIconDark` inline SVG markup (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `extension/apps/browser/src/autofill/overlay/inline-menu/pages/button/__snapshots__/autofill-inline-menu-button.spec.ts.snap`: synced snapshots for populated `Shield` autofill SVG (plan `4.extension.1`); C-1 mark (plan 39.extension.1).
- `ios/Authenticator/Application/Support/Assets.xcassets/AppIcon-Beta.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Beta.png`) (plan `6.ios.1`).
- `ios/Authenticator/Application/Support/Assets.xcassets/AppIcon-Dev.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Dev.png`) (plan `6.ios.1`).
- `ios/Authenticator/Application/Support/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` key (`AppIcon.png`) (plan `6.ios.1`).
- `ios/Authenticator/Application/Support/Assets.xcassets/logoAuthenticator.imageset/Contents.json`: restored `"filename"` key (`authenticator-logo.pdf`) (plan `6.ios.1`).
- `ios/Authenticator/Application/Support/Assets.xcassets/logoBitwarden.imageset/Contents.json`: restored `"filename"` keys (`logo.png`, `logo@2x.png`, `logo@3x.png`) (plan `6.ios.1`).
- `ios/AuthenticatorShared/UI/Platform/Application/Support/Images.xcassets/authenticator-logo.imageset/Contents.json`: restored `"filename"` key (`authenticator-logo.pdf`) (plan `6.ios.1`).
- `ios/AuthenticatorShared/UI/Platform/Application/Support/Images.xcassets/logo.imageset/Contents.json`: restored `"filename"` keys (`logo.png`, `logo@2x.png`, `logo@3x.png`) (plan `6.ios.1`).
- `ios/Bitwarden/Application/Support/Assets.xcassets/AppIcon-Beta.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Beta.png`) (plan `6.ios.1`).
- `ios/Bitwarden/Application/Support/Assets.xcassets/AppIcon-Dev.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Dev.png`) (plan `6.ios.1`).
- `ios/Bitwarden/Application/Support/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` key (`Icon-1024.png`) (plan `6.ios.1`).
- `ios/Bitwarden/Application/Support/Assets.xcassets/logoBitwarden.imageset/Contents.json`: restored `"filename"` keys (`logo.png`, `logo@2x.png`, `logo@3x.png`) (plan `6.ios.1`).
- `ios/BitwardenActionExtension/Application/Support/Assets.xcassets/AppIcon-Beta.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Beta-Monochrome.png`) (plan `6.ios.1`).
- `ios/BitwardenActionExtension/Application/Support/Assets.xcassets/AppIcon-Dev.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Dev-Monochrome.png`) (plan `6.ios.1`).
- `ios/BitwardenActionExtension/Application/Support/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Monochrome.png`) (plan `6.ios.1`).
- `ios/BitwardenResources/Icons.xcassets/shield24.imageset/Contents.json`: restored `"filename"` key (`shield24.pdf`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/Images/Autofill/autofill_ios_dark.dataset/Contents.json`: restored `"filename"` key (`autofill_ios_dark.gif`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/Images/Autofill/autofill_ios_light.dataset/Contents.json`: restored `"filename"` key (`autofill_ios_light.gif`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/Images/app_extension_activate.imageset/Contents.json`: restored `"filename"` keys (`app_extension_activate.png`, `app_extension_activate@2x.png`, `app_extension_activate@3x.png`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/Images/app_extension_enabled.imageset/Contents.json`: restored `"filename"` key (`app_extension_enabled.pdf`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/Images/password_autofill_preview.imageset/Contents.json`: restored `"filename"` key (`password_autofill_preview.pdf`) (plan `6.ios.1`).
- `ios/BitwardenShared/UI/Platform/Application/Support/Images.xcassets/logo.imageset/Contents.json`: restored `"filename"` keys (`logo.png`, `logo@2x.png`, `logo@3x.png`) (plan `6.ios.1`).
- `ios/BitwardenWatchApp/Assets.xcassets/AppIcon-Beta.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Beta.png`) (plan `6.ios.1`).
- `ios/BitwardenWatchApp/Assets.xcassets/AppIcon-Dev.appiconset/Contents.json`: restored `"filename"` key (`AppIcon-Dev.png`) (plan `6.ios.1`).
- `ios/BitwardenWatchApp/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` key (`Icon-1024.png`) (plan `6.ios.1`).
- `ios/BitwardenWatchApp/Assets.xcassets/BitwardenImagetype.imageset/Contents.json`: restored `"filename"` keys (`logo-horizontal-blue (2) 1.pdf`, `logo-horizontal-blue (2) 2.pdf`, `logo-horizontal-blue (2) 3.pdf`) (plan `6.ios.1`).
- `ios/BitwardenWatchApp/Assets.xcassets/ComplicationIcon.imageset/Contents.json`: restored `"filename"` key (`bw-logo.pdf`) (plan `6.ios.1`).
- `ios/BitwardenWatchWidgetExtension/Assets.xcassets/AccentedComplicationIcon.imageset/Contents.json`: restored `"filename"` key (`bw-logo.pdf`) (plan `6.ios.1`).
- `ios/BitwardenWatchWidgetExtension/Assets.xcassets/AppIcon.appiconset/Contents.json`: restored `"filename"` key (`Icon-1024.png`) (plan `6.ios.1`).
- `ios/BitwardenWatchWidgetExtension/Assets.xcassets/ComplicationIcon.imageset/Contents.json`: restored `"filename"` key (`Icon-100.png`) (plan `6.ios.1`).
- `backend/src/config.rs`: replaced Vaultwarden wiki and `bitwarden.com/host` references in operator strings/docs while keeping defaults and validators intact (plan `7.backend.1`).
- `backend/src/main.rs`: replaced missing web-vault Vaultwarden wiki link with `https://github.com/volanddo/nomido-password` while keeping AGPL notices (plan `7.backend.1`).
- `backend/src/api/admin.rs`: removed `dani-garcia/vaultwarden` and `bw_web_builds` GitHub release polling, switched HTTP probe to `https://cloudflare.com/cdn-cgi/trace` and DNS probe to `cloudflare.com`, and gated `web_vault_compare` for unit tests (plan `7.backend.1`).
- `backend/src/static/templates/admin/diagnostics.hbs`: removed `Server Latest` / `Web Latest` rows and updated DNS label (`cloudflare.com`) and support contact text (plan `7.backend.1`).
- `backend/src/static/scripts/admin_diagnostics.js`: removed obsolete `initVersionCheck` / `checkVersions` badge handlers matching the template cleanup (plan `7.backend.1`).
- `backend/src/static/templates/admin/settings.hbs`: replaced Vaultwarden wiki links for `ADMIN_TOKEN` and backups with `https://github.com/volanddo/nomido-password` (plan `7.backend.1`).
- `backend/src/static/templates/scss/user.vaultwarden.scss.hbs`: updated override comment while keeping filename and `/css/vaultwarden.css` route intact (plan `7.backend.1`).
- `backend/Cargo.toml`: pointed `repository` metadata to `https://github.com/volanddo/nomido-password` while keeping AGPL license and upstream `authors` (plan `7.backend.1`).
- `backend/SECURITY.md`: updated security disclosure contact to `mailto:contact@nomidocloud.com` and `https://github.com/volanddo/nomido-password` (plan `7.backend.1`).
- `backend/.env.template`: replaced Vaultwarden wiki and Bitwarden Duo help URLs with repository/operator guidance (plan `7.backend.1`).
- `backend/docker/docker-bake.hcl`: updated OCI documentation/URL labels and registry comment examples to Nomidocloud Password (plan `7.backend.1`).
- `backend/docker/podman-bake.sh`: updated OCI documentation/URL labels to `https://github.com/volanddo/nomido-password` (plan `7.backend.1`).
- `backend/docker/README.md`: replaced upstream Vaultwarden builder and registry examples with Nomidocloud Password equivalents (plan `7.backend.1`).
- `backend/README.md`: linked Nomidocloud Password repository while keeping upstream Vaultwarden/Bitwarden AGPL/GPL attribution (plan `7.backend.1`).
- `backend/src/api/identity.rs`: `nomidocloud_hub` grant arm and private `hub_login`, `ConnectData.hub_token`, `LOCAL_LOGIN_DISABLED` guards on the password grant, the user API-key grant, `register_verification_email` and `register_finish` (plan `8.backend.1`).
- `backend/src/auth.rs`: `AuthMethod::Hub` (scope `api offline_access`) and refresh arms `HUB_DISABLED` / `LOCAL_LOGIN_DISABLED` (plan `8.backend.1`).
- `backend/src/config.rs`: config group `nomidocloud_hub` (six settings), hub settings and cron validation, `is_signup_disabled` true in `hub_only` (plan `8.backend.1`).
- `backend/src/api/core/mod.rs`: `"nomidocloud"` object in `/api/config` (plan `8.backend.1`).
- `backend/src/api/core/ciphers.rs`: entitlement guard as first statement of `post_ciphers_create`, `post_ciphers` and `post_ciphers_import` (plan `8.backend.1`).
- `backend/src/api/core/organizations.rs`: entitlement guard as first statement of `post_org_import` (plan `8.backend.1`).
- `backend/src/db/models/user.rs`: `nomidocloudEntitlement` in `User::to_json`, `HubUser::delete_by_user` in `User::delete` (plan `8.backend.1`).
- `backend/src/db/schema.rs`: `hub_users` table, `joinable!` and query list entry (plan `8.backend.1`).
- `backend/src/db/models/mod.rs`: `nomidocloud_hub_user` module and `HubUser` re-export (plan `8.backend.1`).
- `backend/src/main.rs`: hub entitlement refresh job in the scheduler after the SSO purge job (plan `8.backend.1`).
- `backend/.env.template`: commented block for the six `HUB_*` settings (plan `8.backend.1`).
- `backend/src/api/core/accounts.rs`: `register` refuses an existing user that has a `hub_users` row (`ensure_local_register_allowed`, before any invitation is consumed) (plan `12.backend.1`).
- `extension/libs/common/src/platform/services/default-environment.service.ts`: set `PRODUCTION_REGIONS = []`, `DEFAULT_REGION = Region.SelfHosted`, `DEFAULT_REGION_CONFIG = undefined`, null-safe fallbacks, and empty-vault `getScimUrl`/`getSendUrl` guards (plan `7.extension.2`).
- `extension/libs/common/src/autofill/constants/index.ts`: cleared `Firefox` and `Unknown` URLs in `BrowserShortcutsUris` and `DisablePasswordManagerUris` (plan `7.extension.2`).
- `extension/apps/browser/src/platform/services/browser-initial-install.service.ts`: removed post-install `WELCOME_PAGE_URL` tab launch while retaining install tracking (plan `7.extension.2`).
- `extension/apps/browser/src/background/runtime.background.ts`: guarded empty or invalid `vaultUrl` in `getBwTabs()` (plan `7.extension.2`).
- `extension/apps/browser/src/auth/popup/settings/account-security.component.ts`: removed unbacked Bitwarden Help Center constants and `launchAccountFingerprint` handler (plan `7.extension.2`).
- `extension/apps/browser/src/auth/popup/settings/account-security.component.html`: removed unbacked account fingerprint help link (plan `7.extension.2`).
- `extension/apps/browser/src/autofill/popup/settings/autofill.component.ts`: added `if (!uri) { return; }` guard in `openURI` and removed dead `auto-fill-browser` help call (plan `7.extension.2`).
- `extension/apps/browser/src/autofill/popup/settings/autofill.component.html`: hid disable-password-manager and shortcut rows when URIs are empty (plan `7.extension.2`).
- `extension/apps/browser/src/autofill/popup/settings/blocked-domains.component.html`: removed unbacked blocked-domains help link (plan `7.extension.2`).
- `extension/apps/browser/src/autofill/popup/settings/fill-assist-popover/fill-assist-popover.component.ts`: removed unbacked fill-assist help URL property (plan `7.extension.2`).
- `extension/apps/browser/src/autofill/popup/settings/fill-assist-popover/fill-assist-popover.component.html`: removed unbacked fill-assist help anchor (plan `7.extension.2`).
- `extension/apps/browser/src/dirt/phishing-detection/popup/phishing-warning.component.html`: removed unbacked phishing-protection help link (plan `7.extension.2`).
- `extension/apps/browser/src/popup/app.component.html`: removed unbacked help anchor from popup shell (plan `7.extension.2`).
- `extension/apps/browser/src/tools/popup/settings/about-page/about-page-v2.component.ts`: removed `helpCenter`, `rateExtension`, `RateUrls`, and unbacked launch handlers; guarded `openWebVault()` on empty URL (plan `7.extension.2`).
- `extension/apps/browser/src/tools/popup/settings/about-page/about-page-v2.component.html`: removed unbacked Help Center and Rate Extension rows (plan `7.extension.2`).
- `extension/apps/browser/src/tools/popup/settings/settings-v2.component.html`: removed unbacked Download Bitwarden and More from Bitwarden navigation links (plan `7.extension.2`).
- `extension/apps/browser/src/vault/popup/settings/download-bitwarden.component.html`: removed unbacked Bitwarden desktop download link (plan `7.extension.2`).
- `extension/apps/browser/src/vault/popup/settings/more-from-bitwarden-page.component.ts`: removed unbacked Bitwarden product promo navigation handlers (plan `7.extension.2`).
- `extension/apps/browser/src/vault/popup/settings/more-from-bitwarden-page.component.html`: removed unbacked Bitwarden product promo items while preserving free families action (plan `7.extension.2`).
- `extension/libs/auth/src/angular/registration/registration-start/registration-start.component.html`: minimal surgical edit in frozen `libs/auth/` replacing `terms`/`privacy` with `https://nomidocloud.com/{terms,privacy}` and removing `email-preferences` link (plan `7.extension.2`).
- `extension/libs/auth/src/angular/fingerprint-dialog/fingerprint-dialog.component.html`: minimal surgical edit in frozen `libs/auth/` removing unbacked fingerprint help link (plan `7.extension.2`).
- `extension/libs/auth/src/angular/input-password/input-password.component.ts`: minimal surgical edit in frozen `libs/auth/` removing unbacked encryption-key and storage help URLs (plan `7.extension.2`).
- `extension/libs/auth/src/angular/input-password/input-password.component.html`: minimal surgical edit in frozen `libs/auth/` removing unbacked encryption-key and storage help links (plan `7.extension.2`).
- `extension/libs/angular/src/key-management/encrypted-migration/prompt-migration-password.component.html`: removed unbacked KDF migration help link (plan `7.extension.2`).
- `extension/libs/auto-confirm/src/angular/components/auto-confirm-extension-dialog.component.ts`: removed unbacked auto-confirm help link (plan `7.extension.2`).
- `extension/libs/auto-confirm/src/angular/components/auto-confirm-warning-dialog.component.html`: removed unbacked auto-confirm warning help link (plan `7.extension.2`).
- `extension/libs/importer/src/models/import-options.ts`: made `instructionLink?: string` optional and cleared upstream Bitwarden help URLs (plan `7.extension.2`).
- `extension/libs/importer/src/models/import-upgrade-options.ts`: made `instructionLink?: string` optional and cleared upstream Bitwarden help URLs (plan `7.extension.2`).
- `extension/libs/importer/src/components/import-controls/import-controls.component.ts`: guarded empty `instructionLink` state (plan `7.extension.2`).
- `extension/libs/importer/src/components/import-controls/import-controls.component.html`: rendered import instructions anchor only when `instructionLink` is present (plan `7.extension.2`).
- `extension/libs/key-management-ui/src/key-rotation/key-rotation-dialog.component.ts`: removed unbacked key-rotation help URL call and unused `PlatformUtilsService` dependency (plan `7.extension.2`).
- `extension/libs/key-management-ui/src/trust/emergency-access-trust.component.html`: removed unbacked emergency-access fingerprint help link (plan `7.extension.2`).
- `extension/libs/logging-angular/src/troubleshooting-dialog/troubleshooting-dialog.component.html`: replaced `https://bitwarden.com/contact/` with `mailto:contact@nomidocloud.com` (plan `7.extension.2`).
- `extension/libs/vault/src/cipher-form/components/autofill-options/advanced-uri-option-dialog.component.ts`: removed unbacked URI match help URL property (plan `7.extension.2`).
- `extension/libs/vault/src/cipher-form/components/autofill-options/advanced-uri-option-dialog.component.html`: removed unbacked URI match help anchor (plan `7.extension.2`).
- `extension/libs/vault/src/cipher-form/components/new-item-nudge/new-item-nudge.component.ts`: removed unbacked nudge learn-more link (plan `7.extension.2`).
- `extension/libs/vault/src/components/coachmark/tours/new-user-tour.ts`: cleared unbacked `learnMoreUrl` fields on tour steps (plan `7.extension.2`).
- `extension/libs/vault/src/components/new-experience-dialog/new-experience-dialog.component.ts`: removed unbacked blog/learn-more URL handler (plan `7.extension.2`).
- `extension/libs/vault/src/components/new-experience-dialog/new-experience-dialog.component.html`: removed unbacked learn-more anchor (plan `7.extension.2`).
- `extension/libs/vault/src/components/permit-cipher-details-popover/permit-cipher-details-popover.component.ts`: removed unbacked help URL handler (plan `7.extension.2`).
- `extension/libs/vault/src/components/permit-cipher-details-popover/permit-cipher-details-popover.component.html`: removed unbacked help anchor (plan `7.extension.2`).
- `extension/libs/vault/src/components/show-quick-copy-actions-details-popover/show-quick-copy-actions-details-popover.component.ts`: removed unbacked quick-copy help URL handler (plan `7.extension.2`).
- `extension/libs/vault/src/components/show-quick-copy-actions-details-popover/show-quick-copy-actions-details-popover.component.html`: removed unbacked quick-copy help anchor (plan `7.extension.2`).
- `extension/libs/vault/src/components/vault-items-transfer/leave-confirmation-dialog.component.ts`: removed unbacked transfer-leave help URL handler (plan `7.extension.2`).
- `extension/libs/vault/src/components/vault-items-transfer/leave-confirmation-dialog.component.html`: removed unbacked transfer-leave help anchor (plan `7.extension.2`).
- `extension/libs/vault/src/components/vault-items-transfer/transfer-items-dialog.component.ts`: removed unbacked transfer-items help URL handler (plan `7.extension.2`).
- `extension/libs/vault/src/components/vault-items-transfer/transfer-items-dialog.component.html`: removed unbacked transfer-items help anchor (plan `7.extension.2`).
- `extension/package.json`: set `author`, `homepage`, `repository.url`, and `bugs.url` to Nomidocloud while keeping workspace metadata intact (plan `7.extension.2`).
- `extension/libs/admin-console/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/angular/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/auth/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/common/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/importer/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/key-management/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/key-management-ui/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/platform/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/pricing/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/export-vault-core/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/export-vault-ui/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/generator/components/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/generator/core/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/generator/extensions/history/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/generator/extensions/legacy/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/generator/extensions/navigation/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/tools/send/send-ui/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/ui/common/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/libs/vault/package.json`: updated package `author`/`homepage`/`repository`/`bugs` to Nomidocloud while keeping `@bitwarden/*` package name (plan `7.extension.2`).
- `extension/SECURITY.md`: updated security contact to `mailto:contact@nomidocloud.com` and `https://github.com/volanddo/nomido-password` (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/cs/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/da/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/fi/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/fr/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/gl/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/ko/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/lv/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/nb/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/apps/browser/src/_locales/pl/messages.json`: cleaned Bitwarden hostnames in localized `"message"` strings while preserving placeholders (plan `7.extension.2`).
- `extension/libs/common/src/platform/services/default-environment.service.spec.ts`: updated unit expectations for `SelfHosted` default, empty `PRODUCTION_REGIONS`, and empty-vault `getSendUrl`/`getScimUrl` behavior (plan `7.extension.2`).
- `extension/libs/common/src/platform/services/default-available-regions.service.spec.ts`: updated unit expectations for empty `PRODUCTION_REGIONS` (plan `7.extension.2`).
- `extension/apps/browser/src/platform/services/browser-initial-install.service.spec.ts`: asserted install skips opening external welcome tab (plan `7.extension.2`).
- `extension/apps/browser/src/background/runtime.background.spec.ts`: added empty/invalid `vaultUrl` coverage for `getBwTabs()` (plan `7.extension.2`).
- `extension/apps/browser/src/vault/popup/settings/more-from-bitwarden-page.component.spec.ts`: updated unit expectations for removed Bitwarden product promo links (plan `7.extension.2`).
- `extension/libs/importer/src/components/import-controls/import-controls.component.spec.ts`: updated unit expectations for optional `instructionLink` (plan `7.extension.2`).
- `extension/libs/importer/src/models/import-upgrade-options.spec.ts`: updated upgrade-options expectations after clearing upstream help URLs (plan `7.extension.2`).
- `extension/libs/importer/src/services/import.service.spec.ts`: updated importer test assumptions to allow absent `instructionLink` (plan `7.extension.2`).
- `extension/libs/key-management-ui/src/key-rotation/key-rotation-dialog.component.spec.ts`: updated unit test setup after removing unused `PlatformUtilsService` dependency (plan `7.extension.2`).
- `extension/libs/vault/src/cipher-form/components/new-item-nudge/new-item-nudge.component.spec.ts`: updated nudge expectations for removed help URL (plan `7.extension.2`).
- `extension/libs/vault/src/components/new-experience-dialog/new-experience-dialog.component.spec.ts`: updated dialog expectations for removed learn-more anchor (plan `7.extension.2`).
- `extension/libs/vault/src/components/coachmark/coachmark.service.spec.ts`: updated coachmark tour step expectations for cleared `learnMoreUrl` (plan `7.extension.2`).
- `android/SECURITY.md`: updated security disclosure contact to mailto:contact@nomidocloud.com (plan `7.android.3`).
- `android/app/src/debug/res/xml/network_security_config.xml`: removed debug domain-config blocks for Bitwarden domains (plan `7.android.3`).
- `android/data/src/main/kotlin/com/bitwarden/data/repository/model/Environment.kt`: emptied DEFAULT_INTERNAL_ENVIRONMENTS and updated Prod region labels to *.unconfigured.invalid (plan `7.android.3`).
- `android/data/src/main/kotlin/com/bitwarden/data/datasource/disk/model/EnvironmentUrlDataJson.kt`: removed Bitwarden internal/FedRAMP host constants, made isFedRamp and isInternal return false (plan `7.android.3`).
- `android/data/src/main/kotlin/com/bitwarden/data/repository/util/EnvironmentUrlDataJsonExtensions.kt`: defaulted null environment to Environment.SelfHosted with blank base URL (plan `7.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/util/HostnameRedactionUtil.kt`: emptied BITWARDEN_HOSTS list so all remote hosts are redacted (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/data/platform/provider/BaseUrlsProviderImpl.kt`: defaulted fallback URLs to Environment.SelfHosted with blank base URL (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/manager/restriction/RestrictionManagerImpl.kt`: guarded blank base URLs by defaulting to Environment.SelfHosted with blank base URL (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/model/UserState.kt`: defaulted EMPTY_ACCOUNT environment to Environment.SelfHosted with blank base URL (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/util/EnvironmentExtensions.kt`: routed Duo, WebAuthn, and SSO callbacks to nomidocloud-password:// scheme (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/DuoUtils.kt`: emptied BITWARDEN_HOSTS list (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/SsoUtils.kt`: emptied BITWARDEN_HOSTS list (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/WebAuthUtils.kt`: emptied BITWARDEN_HOSTS list (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/billing/manager/PremiumStateManager.kt`: removed unbacked UPGRADED_TO_PREMIUM_LEARN_MORE_URL (plan `7.android.3`).
- `android/network/src/test/kotlin/com/bitwarden/network/interceptor/BaseUrlInterceptorTest.kt`: updated base URL unit test assertions for unconfigured placeholder hosts (plan `7.android.3`).
- `android/network/src/test/kotlin/com/bitwarden/network/interceptor/CookieInterceptorTest.kt`: updated cookie interceptor test URLs to example.com (plan `7.android.3`).
- `android/network/src/test/kotlin/com/bitwarden/network/util/HostnameRedactionUtilTest.kt`: updated test expectations for emptied BITWARDEN_HOSTS list (plan `7.android.3`).
- `android/data/src/test/kotlin/com/bitwarden/data/repository/util/EnvironmentExtensionsTest.kt`: updated test assertions to match *.unconfigured.invalid and example.com (plan `7.android.3`).
- `android/data/src/test/kotlin/com/bitwarden/data/repository/util/EnvironmentUrlsDataJsonExtensionsTest.kt`: updated default environment test expectations to SelfHosted (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/platform/repository/EnvironmentRepositoryTest.kt`: updated environment repository default test expectations to SelfHosted (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/glide/GlideCookieInterceptorTest.kt`: updated Glide cookie interceptor test URLs to example.com (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/platform/util/EnvironmentExtensionsTest.kt`: updated callback scheme and appLinksScheme unit test expectations to nomidocloud-password (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/DuoUtilsTest.kt`: updated Duo callback test expectations for emptied host list and custom scheme (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/SsoUtilsTest.kt`: updated SSO callback test expectations for emptied host list and custom scheme (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/util/WebAuthUtilsTest.kt`: updated WebAuthn callback test expectations for emptied host list and custom scheme (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/data/platform/manager/restriction/RestrictionManagerTest.kt`: updated restriction manager test expectations with blank-URL guard and example domains (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/util/UserStateExtensionsTest.kt`: updated user state environment label test expectations to unconfigured placeholders (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/vaultunlock/VaultUnlockViewModelTest.kt`: updated vault unlock test expectations to us.unconfigured.invalid (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/landing/LandingViewModel.kt`: restricted environmentTypeOptions to Environment.Type.SELF_HOSTED (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/startregistration/StartRegistrationViewModel.kt`: restricted environmentTypeOptions to SELF_HOSTED and removed marketing email actions (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/startregistration/StartRegistrationScreen.kt`: pointed privacy and terms to nomidocloud.com, removed marketing email switch and server geology help (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/startregistration/handlers/StartRegistrationHandler.kt`: removed marketing email and server geology help handlers (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/environment/EnvironmentScreen.kt`: updated self-hosted server URL placeholder text to password.example.com (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/accountsetup/SetupBrowserAutofillScreen.kt`: removed unbacked why is this step required help link (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/accountsetup/SetupBrowserAutofillViewModel.kt`: removed why is this step required action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/premium/upgraded/UpgradedToPremiumScreen.kt`: removed unbacked learn more button (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/premium/upgraded/UpgradedToPremiumViewModel.kt`: removed unbacked learn more action, event, and URL (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/SettingsScreen.kt`: removed learn more action from UpgradedToPremium card (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/SettingsViewModel.kt`: removed learn more action and URL from UpgradedToPremium card handling (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/about/AboutScreen.kt`: pointed privacy policy to nomidocloud.com, removed Help Center and Learn About Organizations rows (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/about/AboutViewModel.kt`: removed Help Center and Organizations actions and events (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/accountsecurity/AccountSecurityScreen.kt`: switched fingerprint phrase dialog to basic dialog without external help link (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/accountsecurity/AccountSecurityViewModel.kt`: removed fingerprint phrase help action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/appearance/AppearanceScreen.kt`: removed unbacked website icons help tooltip (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/appearance/AppearanceViewModel.kt`: removed website icons help tooltip action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/autofill/AutoFillScreen.kt`: removed fill assist tooltip, match detection dialog, and default CTA card help link (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/autofill/AutoFillViewModel.kt`: removed fill assist and autofill help actions and events (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/autofill/handlers/AutoFillHandlers.kt`: removed fill assist and autofill help click handlers (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/flightrecorder/FlightRecorderScreen.kt`: removed unbacked flight recorder Help Center link (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/flightrecorder/FlightRecorderViewModel.kt`: removed flight recorder Help Center action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/generator/GeneratorScreen.kt`: removed username tooltip and UpgradedToPremium CTA button (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/generator/GeneratorViewModel.kt`: removed username tooltip action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/generator/handlers/UsernameTypeHandlers.kt`: removed username tooltip click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendContent.kt`: removed actionButton from UpgradedToPremium card in Send view (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendEmpty.kt`: removed actionButton from UpgradedToPremium card in Send empty view (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendScreen.kt`: removed About Send overflow item and UpgradedToPremium action button (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendViewModel.kt`: removed About Send and UpgradedToPremium actions and events (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/model/UpgradedToPremiumCardData.kt`: removed onClick action from UpgradedToPremiumCardData (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditScreen.kt`: removed tooltip from master password reprompt toggle (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditAdditionalOptions.kt`: removed master password reprompt help tooltip and handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditLoginItems.kt`: removed authenticator key tooltip and match detection learn more dialog (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditUriItem.kt`: removed learn more link from match detection warning dialog (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditViewModel.kt`: removed authenticator key tooltip and match detection help actions and events (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/handlers/VaultAddEditCommonHandlers.kt`: removed reprompt tooltip click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/handlers/VaultAddEditLoginTypeHandlers.kt`: removed authenticator help tooltip and learn more click handlers (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/ImportLoginsScreen.kt`: removed unbacked import help link and updated preview domain (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/ImportLoginsViewModel.kt`: removed import help action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/components/ImportLoginsInstructionStep.kt`: removed unbacked import help hypertext link (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/handlers/ImportLoginHandler.kt`: removed import help click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/item/VaultItemLoginContent.kt`: removed authenticator key tooltip in both enabled and disabled states (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/item/VaultItemViewModel.kt`: removed authenticator help tooltip action, event, and URL (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/item/handlers/VaultLoginItemTypeHandlers.kt`: removed authenticator help tooltip click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/leaveorganization/LeaveOrganizationScreen.kt`: replaced learn more hypertext link with plain text (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/leaveorganization/LeaveOrganizationViewModel.kt`: removed help link action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/leaveorganization/handlers/LeaveOrganizationHandler.kt`: removed help link click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/migratetomyitems/MigrateToMyItemsScreen.kt`: replaced learn more hypertext link with plain text and updated preview organization (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/migratetomyitems/MigrateToMyItemsViewModel.kt`: removed help link action and event (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/migratetomyitems/handler/MigrateToMyItemsHandler.kt`: removed help link click handler (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultActionCard.kt`: removed actionButton from UpgradedToPremium vault action card (plan `7.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultViewModel.kt`: handled UpgradedToPremium card click without navigating to external URL (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/ui/authenticator/feature/itemlisting/ItemListingScreen.kt`: omitted DownloadBitwardenApp and SyncWithBitwarden learn more buttons (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/ui/authenticator/feature/itemlisting/ItemListingViewModel.kt`: omitted DownloadBitwardenApp card and removed learn more actions and events (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/ui/platform/feature/settings/SettingsScreen.kt`: pointed privacy policy to nomidocloud.com, removed Help Center row and Sync learn more link (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/ui/platform/feature/settings/SettingsViewModel.kt`: removed Help Center and Sync learn more actions and events, hid sync row when app is not installed (plan `7.android.3`).
- `android/authenticator/src/main/kotlin/com/bitwarden/authenticator/ui/platform/feature/settings/importing/ImportingScreen.kt`: switched import error dialog to basic dialog without external help link (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/util/EnvironmentExtensionsTest.kt`: updated environment labels test to *.unconfigured.invalid (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/landing/LandingViewModelTest.kt`: asserted environmentTypeOptions contains only SELF_HOSTED (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/landing/LandingScreenTest.kt`: updated landing screen test for single SELF_HOSTED option and us.unconfigured.invalid (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/startregistration/StartRegistrationViewModelTest.kt`: updated start registration test expectations for SELF_HOSTED options and removed marketing actions (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/startregistration/StartRegistrationScreenTest.kt`: updated privacy and terms assertions to nomidocloud.com, removed marketing and geology help tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/environment/EnvironmentScreenTest.kt`: updated environment placeholder test assertion to password.example.com (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/accountsetup/SetupBrowserAutofillScreenTest.kt`: removed why is this step required click tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/accountsetup/SetupBrowserAutofillViewModelTest.kt`: removed why is this step required action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/premium/upgraded/UpgradedToPremiumScreenTest.kt`: removed learn more click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/premium/upgraded/UpgradedToPremiumViewModelTest.kt`: removed learn more action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/SettingsScreenTest.kt`: removed UpgradedToPremium learn more button test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/SettingsViewModelTest.kt`: removed UpgradedToPremium learn more action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/about/AboutScreenTest.kt`: updated privacy policy assertion and removed Help Center and Organizations tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/about/AboutViewModelTest.kt`: removed Help Center and Organizations action tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/accountsecurity/AccountSecurityScreenTest.kt`: removed fingerprint phrase help click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/accountsecurity/AccountSecurityViewModelTest.kt`: removed fingerprint phrase help action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/appearance/AppearanceScreenTest.kt`: removed website icons tooltip click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/appearance/AppearanceViewModelTest.kt`: removed website icons tooltip action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/autofill/AutoFillScreenTest.kt`: removed fill assist and autofill help tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/autofill/AutoFillViewModelTest.kt`: removed fill assist and autofill help action tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/flightrecorder/FlightRecorderScreenTest.kt`: removed flight recorder Help Center click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/flightrecorder/FlightRecorderViewModelTest.kt`: removed flight recorder Help Center action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/generator/GeneratorScreenTest.kt`: removed username tooltip and UpgradedToPremium CTA tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/generator/GeneratorViewModelTest.kt`: removed username tooltip and UpgradedToPremium action tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendScreenTest.kt`: removed About Send and UpgradedToPremium CTA tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/tools/feature/send/SendViewModelTest.kt`: removed About Send and UpgradedToPremium action tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditScreenTest.kt`: removed reprompt and authenticator tooltip tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditViewModelTest.kt`: removed reprompt, authenticator tooltip, and match detection action tests (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/ImportLoginsScreenTest.kt`: removed import help click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/importlogins/ImportLoginsViewModelTest.kt`: removed import help action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/item/VaultItemScreenTest.kt`: removed authenticator help tooltip click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/item/VaultItemViewModelTest.kt`: removed authenticator help tooltip action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/leaveorganization/LeaveOrganizationScreenTest.kt`: removed learn more help link click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/leaveorganization/LeaveOrganizationViewModelTest.kt`: removed help link action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/migratetomyitems/MigrateToMyItemsScreenTest.kt`: removed learn more help link click test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/migratetomyitems/MigrateToMyItemsViewModelTest.kt`: removed help link action test (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultScreenTest.kt`: removed UpgradedToPremium CTA test and updated environment label expectations (plan `7.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultViewModelTest.kt`: removed UpgradedToPremium URL navigation and updated environment label expectations (plan `7.android.3`).
- `android/authenticator/src/test/kotlin/com/bitwarden/authenticator/ui/authenticator/feature/itemlisting/ItemListingScreenTest.kt`: removed download Bitwarden and sync learn more tests (plan `7.android.3`).
- `android/authenticator/src/test/kotlin/com/bitwarden/authenticator/ui/authenticator/feature/itemlisting/ItemListingViewModelTest.kt`: asserted DownloadBitwarden card is omitted and removed learn more action tests (plan `7.android.3`).
- `android/authenticator/src/test/kotlin/com/bitwarden/authenticator/ui/platform/feature/settings/SettingsScreenTest.kt`: removed Bitwarden listing and sync learn more tests (plan `7.android.3`).
- `android/authenticator/src/test/kotlin/com/bitwarden/authenticator/ui/platform/feature/settings/SettingsViewModelTest.kt`: updated sync row visibility test when app is not installed and removed sync learn more action test (plan `7.android.3`).
- `android/ui/src/main/res/values-bg-rBG/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-de-rDE/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-en-rGB/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-en-rIN/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-et-rEE/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-hu-rHU/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-ko-rKR/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-lv-rLV/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-nl-rNL/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-sr-rSP/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `android/ui/src/main/res/values-te-rIN/strings.xml`: replaced Bitwarden domain references with nomidocloud.com inside string resources (plan `7.android.3`).
- `ios/SECURITY.md`: updated security disclosure contact to mailto:contact@nomidocloud.com (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Models/Domain/EnvironmentURLData.swift`: added defaultSelfHosted static property and safe fallbacks (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Models/Enum/RegionType.swift`: removed bitwarden.pw matching from init (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Utilities/ExternalLinksConstants.swift`: updated privacy policy link and removed dead Bitwarden help links (plan `7.ios.4`).
- `ios/BitwardenKit/UI/Platform/DebugMenu/AddFillAssistRule/AddFillAssistRuleView.swift`: updated example domain placeholder to example.com (plan `7.ios.4`).
- `ios/BitwardenKit/UI/Platform/Settings/FlightRecorder/EnableFlightRecorder/EnableFlightRecorderView.swift`: removed dead flight recorder help link button (plan `7.ios.4`).
- `ios/BitwardenKit/UI/Platform/Settings/FlightRecorder/FlightRecorderSettingsSection/FlightRecorderSettingsSectionView.swift`: removed dead flight recorder help link button (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Models/Enum/RegionType.swift`: restricted userSelectableCases to selfHosted only and cleared authCallbackHost (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/EnvironmentService.swift`: defaulted default environment to defaultSelfHosted (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Utilities/ExternalLinksConstants.swift`: updated terms of service link, set appReview to nil, and removed dead Bitwarden help/plans links (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Utilities/RegionHelper.swift`: defaulted active region to selfHosted (plan `7.ios.4`).
- `ios/AuthenticatorShared/Core/Platform/Services/EnvironmentService.swift`: defaulted default environment to defaultSelfHosted (plan `7.ios.4`).
- `ios/AuthenticatorShared/Core/Platform/Utilities/ExternalLinksConstants.swift`: removed unbacked Bitwarden Play/App Store and TOTP sync links (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Models/Domain/EnvironmentURLDataTests.swift`: updated tests for defaultSelfHosted (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Models/Domain/EnvironmentURLsTests.swift`: updated fallback URL tests (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Models/Enum/RegionTypeTests.swift`: removed bitwarden.pw region test assertions (plan `7.ios.4`).
- `ios/BitwardenKit/Core/Platform/Extensions/URLTests.swift`: updated tests for self-hosted callback scheme (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Models/Enum/RegionTypeTests.swift`: updated selectable regions tests to selfHosted only (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/EnvironmentServiceTests.swift`: updated default environment test assertions to selfHosted (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/AuthServiceTests.swift`: updated auth service callback expectations (plan `7.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/AuthenticatorSyncServiceTests.swift`: updated sync tests for self-hosted region (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Utilities/RegionHelperTests.swift`: updated region helper tests to default to selfHosted (plan `7.ios.4`).
- `ios/AuthenticatorShared/Core/Platform/Services/EnvironmentServiceTests.swift`: updated authenticator environment service tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingProcessor.swift`: updated landing region selection and defaults (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedProcessor.swift`: guarded blank server URL prefill (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/StartRegistration/StartRegistrationView.swift`: updated privacy and terms links, removed marketing emails (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/StartRegistration/StartRegistrationState.swift`: updated default registration state (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/StartRegistration/StartRegistrationProcessor.swift`: removed marketing emails handling and updated legal URLs (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/SettingsProcessor.swift`: removed dead help and feedback actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/About/AboutView.swift`: updated privacy policy link and removed dead help rows (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/About/AboutProcessor.swift`: removed dead help/organizations actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/About/AboutAction.swift`: removed dead help action cases (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/About/AboutEffect.swift`: removed dead help effect cases (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AccountSecurity/AccountSecurityView.swift`: removed dead fingerprint phrase help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AccountSecurity/AccountSecurityProcessor.swift`: removed dead fingerprint help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/Appearance/AppearanceView.swift`: removed dead website icons help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AutoFill/AutoFillView.swift`: removed dead fill assist and keyboard help links (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AutoFill/AutoFillProcessor.swift`: removed dead autofill help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AutoFill/PasswordAutoFill/PasswordAutoFillView.swift`: removed dead autofill help links (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Generator/Generator/GeneratorView.swift`: removed dead generator help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Generator/Generator/GeneratorProcessor.swift`: removed dead generator help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Send/Send/SendList/SendListView.swift`: removed dead Send marketing/help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Send/Send/SendList/SendListProcessor.swift`: removed dead Send help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListProcessor.swift`: removed unbacked premium upgrade navigation (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Billing/PremiumUpgradeComplete/PremiumUpgradeCompleteView.swift`: removed dead learn more button (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/ImportLogins/ImportLogins/ImportLoginsView.swift`: removed dead import help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/MigrateToMyItems/MigrateToMyItemsView.swift`: removed dead migrate help link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/AddEditItem/AddEditItemView.swift`: removed dead authenticator and URI match help links (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/AddEditItem/AddEditItemProcessor.swift`: removed dead tooltip help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/ViewItem/ViewLoginItem/ViewLoginItemView.swift`: removed dead authenticator tooltip link (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/About/AboutProcessorTests.swift`: updated about processor tests for removed help actions (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingProcessorTests.swift`: updated landing tests for selfHosted defaults (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/StartRegistration/StartRegistrationProcessorTests.swift`: updated registration tests for removed marketing emails (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/AuthCoordinatorTests.swift`: updated auth coordinator tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedProcessorTests.swift`: updated self hosted processor tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Send/SendItem/ViewSendItem/ViewSendItemStateTests.swift`: updated send item tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/SettingsProcessorTests.swift`: updated settings processor tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/AutoFill/AutoFillProcessorTests.swift`: updated autofill processor tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Generator/Generator/GeneratorProcessorTests.swift`: updated generator processor tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Tools/Send/Send/SendList/SendListProcessorTests.swift`: updated send list processor tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListProcessor+BillingTests.swift`: updated billing tests (plan `7.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/AddEditItem/AddEditItemProcessorTests.swift`: updated item processor tests (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Platform/Settings/Settings/ImportItems/ImportItemsProcessor.swift`: removed dead import help actions (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Platform/Settings/Settings/ImportItems/ImportItemsProcessorTests.swift`: updated import items tests (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Platform/Settings/Settings/SettingsProcessor.swift`: removed dead store/help links and updated privacy link (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Platform/Settings/Settings/SettingsProcessorTests.swift`: updated settings tests (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Platform/Settings/Settings/SettingsView.swift`: removed dead help rows (plan `7.ios.4`).
- `ios/AuthenticatorShared/UI/Vault/ItemList/ItemList/ItemListView.swift`: removed unbacked download Bitwarden and sync learn more cards (plan `7.ios.4`).
- `ios/BitwardenResources/Localizations/et.lproj/Localizable.strings`: replaced Bitwarden domain references with nomidocloud.com (plan `7.ios.4`).
- `ios/BitwardenResources/Localizations/ko.lproj/Localizable.strings`: replaced Bitwarden domain references with nomidocloud.com (plan `7.ios.4`).
- `ios/BitwardenResources/Localizations/te.lproj/Localizable.strings`: replaced Bitwarden domain references with nomidocloud.com (plan `7.ios.4`).
- `backend/.env.template`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/Cargo.toml`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/README.md`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/SECURITY.md`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/docker/docker-bake.hcl`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/docker/podman-bake.sh`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/src/config.rs`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/src/main.rs`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/src/static/templates/admin/diagnostics.hbs`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `backend/src/static/templates/admin/settings.hbs`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `extension/SECURITY.md`: repository URL renamed to `https://github.com/volanddo/nomido-password` (repo rename, image names unchanged) (plan `13.rules.1`).
- `extension/**/package.json` (20 files listed above with `homepage`/`repository`/`bugs`): URLs renamed to `https://github.com/volanddo/nomido-password` (plan `13.rules.1`).
- `extension/libs/common/src/auth/enums/authentication-type.ts`: added `AuthenticationType.NomidocloudHub = 5` (plan `8.extension.2`).
- `extension/libs/common/src/abstractions/api.service.ts`: added `NomidocloudHubTokenRequest` to `postIdentityToken` parameter union (plan `8.extension.2`).
- `extension/libs/common/src/services/api.service.ts`: added `NomidocloudHubTokenRequest` to `postIdentityToken` parameter union (plan `8.extension.2`).
- `extension/libs/auth/src/common/abstractions/login-strategy.service.ts`: added `NomidocloudHubLoginCredentials` to `logIn` parameter union (plan `8.extension.2`).
- `extension/libs/auth/src/common/services/login-strategies/login-strategy.service.ts`: added `NomidocloudHubLoginCredentials` union member and `AuthenticationType.NomidocloudHub` initialization/cache case (plan `8.extension.2`).
- `extension/libs/auth/src/common/login-strategies/login.strategy.ts`: added `NomidocloudHubTokenRequest` and `NomidocloudHubLoginCredentials` to base `LoginStrategyData`/`LoginStrategy` unions (plan `8.extension.2`).
- `extension/libs/auth/src/common/services/login-strategies/login-strategy.state.ts`: added `nomidocloudHub?: NomidocloudHubLoginStrategyData` to `CacheData` and `CACHE_KEY` deserializer (plan `8.extension.2`).
- `extension/libs/auth/src/common/models/domain/index.ts`: re-exported `nomidocloud-hub-login-credentials` (plan `8.extension.2`).
- `extension/libs/common/src/platform/models/response/server-config.response.ts`: parsed `nomidocloud` hub config block (plan `8.extension.2`).
- `extension/libs/common/src/platform/models/data/server-config.data.ts`: persisted `nomidocloud` hub config block in `ServerConfigData` and `fromJSON` (plan `8.extension.2`).
- `extension/libs/common/src/platform/abstractions/config/server-config.ts`: exposed `readonly nomidocloud: NomidocloudHubConfig` (plan `8.extension.2`).
- `extension/libs/common/src/models/response/profile.response.ts`: parsed `nomidocloudEntitlement` from profile response (plan `8.extension.2`).
- `extension/libs/auth/src/angular/login/login.component.ts`: injected optional `NomidocloudHubEntry` to expose `hubMode` (plan `8.extension.2`).
- `extension/libs/auth/src/angular/login/login.component.html`: added "Log in with Nomidocloud" button and gated local email form on `hubMode !== "hub_only"` (plan `8.extension.2`).
- `extension/libs/angular/src/auth/password-management/set-initial-password/set-initial-password.component.ts`: injected optional `NomidocloudHubPasswordCheck` to refuse hub password and clear it after success (plan `8.extension.2`).
- `extension/apps/browser/src/popup/app-routing.module.ts`: mounted `NOMIDOCLOUD_HUB_ROUTES` under anon layout and added `nomidocloudEntitlementGuard` to `add-cipher`, `import`, and `import-source-select` (plan `8.extension.2`).
- `extension/apps/browser/src/popup/services/services.module.ts`: spread `NOMIDOCLOUD_HUB_PROVIDERS` into popup providers (plan `8.extension.2`).
- `extension/apps/browser/src/vault/popup/components/vault/vault.component.html`: added `app-nomidocloud-entitlement-banner` and gated `app-new-item-dropdown` `[canCreateCipher]` (plan `8.extension.2`).
- `extension/apps/browser/src/vault/popup/components/vault/vault.component.ts`: imported `NomidocloudEntitlementBannerComponent`, refreshed entitlement on init, and combined lock state into `canCreateCipher$` (plan `8.extension.2`).
- `extension/apps/browser/src/vault/popup/components/vault/add-edit/add-edit.component.ts`: handled 403 `ENTITLEMENT_REQUIRED` (`isEntitlementRequiredError`) with toast and entitlement refresh (plan `8.extension.2`).
- `extension/apps/browser/src/manifest.json`: added `"identity"` permission for `chrome.identity.launchWebAuthFlow` (plan `8.extension.2`).
- `extension/apps/browser/src/manifest.v3.json`: added `"identity"` permission for `chrome.identity.launchWebAuthFlow` (plan `8.extension.2`).
- `extension/apps/browser/src/_locales/en/messages.json`: added `nomidocloudHub*` English i18n strings (plan `8.extension.2`).
- `android/network/src/main/kotlin/com/bitwarden/network/model/ConfigResponseJson.kt`: added `@SerialName("nomidocloud") val nomidocloud: NomidocloudHubConfigJson? = null` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/model/SyncResponseJson.kt`: added `@SerialName("nomidocloudEntitlement") val nomidocloudEntitlement: NomidocloudEntitlementJson? = null` on `Profile` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/model/IdentityTokenAuthModel.kt`: added `IdentityTokenAuthModel.NomidocloudHub` (`grantType = "nomidocloud_hub"`) (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/api/UnauthenticatedIdentityApi.kt`: added `@Field("hub_token") hubToken: String?` parameter to `getToken` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/service/IdentityServiceImpl.kt`: passed `(authModel as? IdentityTokenAuthModel.NomidocloudHub)?.hubToken` in `getToken` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/retrofit/Retrofits.kt`: added `createExternalStaticRetrofit(baseUrl: String)` for non-cookie static clients (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/retrofit/RetrofitsImpl.kt`: implemented `createExternalStaticRetrofit` backed by `externalOkHttpClient` via shared `createStaticRetrofitInternal` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/BitwardenServiceClient.kt`: exposed `val nomidocloudHubService: NomidocloudHubService` (plan `8.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/BitwardenServiceClientImpl.kt`: wired `nomidocloudHubService` using `retrofits.createExternalStaticRetrofit()` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/AuthRepository.kt`: added `loginWithHubToken(email: String, hubToken: String): LoginResult` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/repository/AuthRepositoryImpl.kt`: implemented `loginWithHubToken` setting `NOMIDOCLOUD_HUB_SSO_ORG_IDENTIFIER` and delegating to `loginCommon` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/manager/UserLogoutManagerImpl.kt`: cleared `nomidocloudHubDiskSource` and `nomidocloudHubSessionManager` in `clearData` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/manager/di/AuthManagerModule.kt`: injected `NomidocloudHubDiskSource` and `NomidocloudHubSessionManager` into `UserLogoutManagerImpl` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/auth/datasource/disk/di/AuthDiskModule.kt`: provided `NomidocloudHubDiskSource` using `@KeystoreEncryptedPreferences` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/vault/manager/VaultSyncManagerImpl.kt`: updated `NomidocloudEntitlementManager` from `syncResponse.profile.nomidocloudEntitlement` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/vault/manager/di/VaultManagerModule.kt`: bound `NomidocloudEntitlementManager` and wired it into `VaultSyncManagerImpl` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/setpassword/SetPasswordViewModel.kt`: refused master password matching in-memory hub password and cleared it on success/cancel (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/auth/AuthNavigation.kt`: registered hub auth destinations and landing hub navigation (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/landing/LandingScreen.kt`: rendered "Log in with Nomidocloud" button above local fields and hid local fields in `hub_only` mode (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/landing/LandingViewModel.kt`: derived `hubMode` from `ServerConfigRepository` and handled `HubLoginClick` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/AuthCallbackViewModel.kt`: forwarded `nomidocloud-password://hub-callback` OAuth callbacks to `NomidocloudHubSessionManager` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultScreen.kt`: rendered `NomidocloudEntitlementCard` when entitlement is locked (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultViewModel.kt`: exposed `isEntitlementLocked` and `UnlockProClick` URI launch (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/addedit/VaultAddEditViewModel.kt`: blocked add mode when locked and mapped `ENTITLEMENT_REQUIRED` create errors to locked dialog (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/vault/VaultSettingsScreen.kt`: rendered `BitwardenBasicDialog` for `VaultSettingsState.DialogState.EntitlementLocked` (plan `8.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/vault/VaultSettingsViewModel.kt`: blocked import items navigation with locked dialog when entitlement is locked (plan `8.android.3`).
- `android/app/src/main/AndroidManifest.xml`: added `<intent-filter>` for `nomidocloud-password://hub-callback` on `.AuthCallbackActivity` (plan `8.android.3`).
- `android/ui/src/main/res/values/strings.xml`: added English `nomidocloud_hub_*` string resources (plan `8.android.3`).
- `ios/BitwardenKit/Core/Platform/Models/Domain/ServerConfig.swift`: stored parsed `nomidocloud: NomidocloudHubConfig?` hub config (plan `8.ios.4`).
- `ios/BitwardenKit/Core/Platform/Services/API/Response/ConfigResponseModel.swift`: decoded `nomidocloud: NomidocloudHubConfig?` from `/api/config` response (plan `8.ios.4`).
- `ios/BitwardenResources/Localizations/en.lproj/Localizable.strings`: added English `NomidocloudHub*` localization strings (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Models/Request/IdentityTokenRequestModel.swift`: added `.nomidocloudHub(hubToken:)` (`grant_type=nomidocloud_hub`, `hub_token`) (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Models/Request/IdentityTokenRequestModelTests.swift`: added unit test for `.nomidocloudHub` grant payload (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Repositories/AuthRepository.swift`: injected `hubAccountService` and `nomidocloudEntitlementService` to clear hub session and entitlement on `logout(userId:userInitiated:)` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Repositories/AuthRepositoryTests.swift`: wired mock hub/entitlement services and asserted logout cleanup (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/AuthService.swift`: added `loginWithNomidocloudHub(hubToken:email:)` and `AuthWebSessionCallbackKind.nomidocloudHub` (`hub-callback`) (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/AuthServiceTests.swift`: added unit tests for `loginWithNomidocloudHub` and `hub-callback` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/KeychainRepository.swift`: added `.nomidocloudHubApiKey(userId:)` with `AfterFirstUnlockThisDeviceOnly` and wiped it in `deleteItems(for:)` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/KeychainRepositoryTests.swift`: added tests for hub API key formatting, protection, and deletion (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Auth/Services/TestHelpers/MockAuthService.swift`: added stubbing/tracking for `loginWithNomidocloudHub` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/ServiceContainer.swift`: instantiated and exposed `hubAccountService` and `nomidocloudEntitlementService` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/Services.swift`: added `HasHubAccountService` and `HasNomidocloudEntitlementService` to `Services` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/TestHelpers/ServiceContainer+Mocks.swift`: registered `MockHubAccountService` and `MockNomidocloudEntitlementService` in `withMocks` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Vault/Models/Response/ProfileResponseModel.swift`: decoded `nomidocloudEntitlement: NomidocloudEntitlementModel?` (plan `8.ios.4`).
- `ios/BitwardenShared/Core/Vault/Services/SyncService.swift`: updated `nomidocloudEntitlementService` from synced `ProfileResponseModel` (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/AuthCoordinator.swift`: added `HasHubAccountService`/`HasPasteboardService` and routed the 6 `.hub*` `AuthRoute` cases (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/AuthRoute.swift`: added `.hubLogin`, `.hubTwoFactor`, `.hubRegister`, `.hubFinishSignup`, `.hubForgotPassword`, and `.hubWebAuth` routes (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingAction.swift`: added `hubSignInTapped` action (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingProcessor.swift`: resolved `hubMode` from pre-auth config and routed Hub sign-in taps (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingProcessorTests.swift`: added tests for `hub_only`/`hub_and_local`/`local_only` landing behavior (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingState.swift`: added `hubMode: HubAuthMode` and visibility computed properties (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/Landing/LandingView.swift`: rendered "Log in with Nomidocloud" button and gated local fields on `hubMode` (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/SetMasterPassword/SetMasterPasswordProcessor.swift`: refused master password matching pending Hub password and cleared Hub session on save/cancel (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Auth/SetMasterPassword/SetMasterPasswordProcessorTests.swift`: added unit tests for Hub password reuse rejection and cleanup (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/Vault/VaultSettingsProcessor.swift`: gated `.importItemsTapped` on per-user `nomidocloudEntitlementService.isLocked(userId:)` (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/Vault/VaultSettingsProcessorTests.swift`: added tests for locked/active-user import blocking (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Platform/Settings/SettingsCoordinator.swift`: added `& HasNomidocloudEntitlementService` to `SettingsCoordinator.Services` (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListProcessor.swift`: added `subscribeToEntitlement()` hook and active-user entitlement stream (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListState.swift`: added `isEntitlementLocked` state flag (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListView.swift`: rendered non-dismissable `NomidocloudTrialBanner` when locked (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/AddEditItem/AddEditItemProcessor.swift`: added appear entitlement guard and save-time `ENTITLEMENT_REQUIRED` handling (plan `8.ios.4`).
- `ios/BitwardenShared/UI/Vault/VaultItem/VaultItemCoordinator.swift`: added `& HasNomidocloudEntitlementService` to `VaultItemCoordinator.Services` (plan `8.ios.4`).
- `backend/Cargo.toml`: added `webrtc = "0.21.0"`, `tokio-tungstenite = { version = "0.30.0", features = ["native-tls"] }`, `uuid` `"serde"`, and `tokio` `"macros"`/`"sync"` for the hub tunnel peer and signaling client (plan `9.backend.1`).
- `backend/.env.template`: documented `HUB_TUNNEL_ENABLED` and `HUB_WS_URL` defaults under Nomidocloud hub settings (plan `9.backend.1`).
- `backend/src/config.rs`: added `hub_tunnel_enabled` and `hub_ws_url` to `nomidocloud_hub` and wired `validate_hub_tunnel_settings` in `validate_config` (plan `9.backend.1`).
- `backend/src/main.rs`: cloned `pool` for Rocket state and spawned `nomidocloud::tunnel::spawn_tunnel_if_enabled` from `launch_rocket` after `ignite` (plan `9.backend.1`).
- `extension/libs/common/src/abstractions/api.service.ts`: exported `NomidocloudTunnelFetchDelegate` interface and optional `setTunnelDelegate?` method on `ApiService` (plan `9.extension.2`).
- `extension/libs/common/src/services/api.service.ts`: added optional `tunnelDelegate` forwarding for `nativeFetch` and `nativeXMLHttpRequest` (`onProgress?.(100)`) when the hub tunnel handles a path (plan `9.extension.2`).
- `extension/apps/browser/src/platform/offscreen-document/offscreen-document.ts`: registered MV3 offscreen tunnel command handlers (`nomidocloudTunnelConnect`, `Request`, `Disconnect`) with `isAllowedInternalTunnelSender` guard (plan `9.extension.2`) and `validateOffscreenIceServers` / in-memory `iceServers` forwarding to `NomidocloudTunnelPeer` (plan `11.extension.2`).
- `extension/apps/browser/src/background/main.background.ts`: wired background `NomidocloudTunnelService` delegate onto `apiService`, suppressed SignalR notifications via `disconnectFromInactivity()` while tunneled, and handled internal `NOMIDOCLOUD_TUNNEL_*` runtime commands (plan `9.extension.2`).
- `extension/apps/browser/src/popup/services/services.module.ts`: instantiated popup `NomidocloudTunnelService` (`proxyToBackground: true`), attached delegate to `apiService`, and cleared hub state on unregister/switch/logout (plan `9.extension.2`).
- `extension/apps/browser/src/vault/popup/components/vault/vault.component.ts`: imported `NomidocloudTunnelBannerComponent`, injected optional `NomidocloudTunnelService` and `DestroyRef`, and started 5-minute foreground vault sync loop (`startForegroundSyncLoop`) (plan `9.extension.2`).
- `extension/apps/browser/src/vault/popup/components/vault/vault.component.html`: rendered `<app-nomidocloud-tunnel-banner>` above the vault entitlement banner and list (plan `9.extension.2`).
- `extension/apps/browser/src/_locales/en/messages.json`: added `nomidocloudHubTunnel{Connecting,ConnectedDirect,ConnectedViaHub,Offline,Error,Retry}` English UI messages (plan `9.extension.2`).
- `android/gradle/libs.versions.toml`: added alphabetized `streamWebrtc = "1.3.8"` and `stream-webrtc-android` catalog entry (plan `9.android.3`).
- `android/app/build.gradle.kts`: added `implementation(libs.stream.webrtc.android)` dependency (plan `9.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/model/BitwardenServiceClientConfig.kt`: added optional `tunnelDelegateProvider` callback defaulting to `null` (plan `9.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/BitwardenServiceClientImpl.kt`: built optional `NomidocloudTunnelInterceptor` from `tunnelDelegateProvider` and passed to `RetrofitsImpl` (plan `9.android.3`).
- `android/network/src/main/kotlin/com/bitwarden/network/retrofit/RetrofitsImpl.kt`: attached optional `tunnelInterceptor` after `baseUrlInterceptor` on vault API/static clients while keeping `externalOkHttpClient` un-intercepted (plan `9.android.3`).
- `android/network/src/test/kotlin/com/bitwarden/network/retrofit/RetrofitsTest.kt`: added unit coverage verifying `tunnelInterceptor` runs on vault clients and not external clients (plan `9.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/datasource/network/di/PlatformNetworkModule.kt`: bridged `dagger.Lazy<NomidocloudTunnelManager>` via `tunnelDelegateProvider` without Hilt cycles (plan `9.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultScreen.kt`: rendered `NomidocloudTunnelBanner` above `NomidocloudEntitlementCard` and wired `TunnelRetryClick` (plan `9.android.3`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultViewModel.kt`: injected `NomidocloudTunnelManager`, mapped `TunnelBannerState`, wired `TunnelRetryClick`, and ran open + 5-min foreground `vaultRepository.sync(forced = true)` while tunneled (plan `9.android.3`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/vault/feature/vault/VaultViewModelTest.kt`: mocked `NomidocloudTunnelManager` and tested banner states, retry, and 5-min sync triggers (plan `9.android.3`).
- `android/ui/src/main/res/values/strings.xml`: added English `nomidocloud_hub_tunnel_*` UI string resources (plan `9.android.3`).
- `ios/project-common.yml`: added `stasel/WebRTC` (`125.0.0`) Swift package dependency (plan `9.ios.4`).
- `ios/project-pm.yml`: linked `WebRTC` package onto `Bitwarden` and `BitwardenShared` targets (plan `9.ios.4`).
- `ios/BitwardenResources/Localizations/en.lproj/Localizable.strings`: added English `NomidocloudHubTunnel*` status banner localization strings (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Auth/Repositories/AuthRepository.swift`: injected optional `nomidocloudTunnelService` and disconnected active tunnels on `logout(userId:userInitiated:)` (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Auth/Repositories/AuthRepositoryTests.swift`: wired `MockNomidocloudTunnelService` and added `test_logout_disconnectsTunnel` (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/API/APIService.swift`: wrapped `client` in `NomidocloudTunnelHTTPClient` and exposed `setTunnelDelegate(_:)` while leaving `APIService+NomidocloudHub.swift` untouched (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/ServiceContainer.swift`: instantiated `DefaultNomidocloudTunnelService`, wired it to `APIService` and `DefaultAuthRepository`, and exposed `nomidocloudTunnelService` (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/Services.swift`: added `HasNomidocloudTunnelService` to `Services` (plan `9.ios.4`).
- `ios/BitwardenShared/Core/Platform/Services/TestHelpers/ServiceContainer+Mocks.swift`: registered `MockNomidocloudTunnelService` in `withMocks` (plan `9.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListEffect.swift`: added `.streamTunnelState` and `.retryTunnelConnection` effects (plan `9.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListProcessor.swift`: added `HasNomidocloudTunnelService`, tunnel sync loop task cancellation, and routing to `VaultListProcessor+Tunnel.swift` (plan `9.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListProcessorTests.swift`: wired `MockNomidocloudTunnelService` and added tunnel state/banner/5-minute sync unit tests (plan `9.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListState.swift`: added `tunnelState: NomidocloudTunnelState = .idle` (plan `9.ios.4`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListView.swift`: rendered `NomidocloudTunnelBanner` above `NomidocloudTrialBanner` and attached `.streamTunnelState` task (plan `9.ios.4`).
- `backend/src/config.rs`: defaulted `web_vault_enabled` to `false`, added env-only `apple_team_id` and `android_apk_key_hash` settings and startup validation hooks (plan `10.backend.1`).
- `backend/src/api/web.rs`: moved `app_id` and `apple_app_site_association` out of `if CONFIG.web_vault_enabled()` and delegated payloads to `crate::nomidocloud::association` (plan `10.backend.1`).
- `backend/.env.template`: updated `# WEB_VAULT_ENABLED=false` and documented optional `# APPLE_TEAM_ID=` and `# ANDROID_APK_KEY_HASH=` (plan `10.backend.1`).
- `backend/docker/DockerSettings.yaml`: removed `vault_version` and `vault_image_digest` (plan `10.backend.1`).
- `backend/docker/Dockerfile.j2`: removed `vault` stage (`docker.io/vaultwarden/web-vault`) and `COPY --from=vault` while preserving `xx_cargo_config()` (plan `10.backend.1`).
- `backend/docker/Dockerfile.debian`: re-rendered without the `vault` stage or `COPY --from=vault` (plan `10.backend.1`).
- `backend/docker/Dockerfile.alpine`: re-rendered without the `vault` stage or `COPY --from=vault` (plan `10.backend.1`).
- `backend/Dockerfile`: synced with `backend/docker/Dockerfile.debian` without the `vault` stage (plan `10.backend.1`).
- `backend/docker/docker-bake.hcl`: updated default `CONTAINER_REGISTRIES` to `ghcr.io/volanddo/nomido-password-server` and fixed stale comment (plan `10.backend.1`).
- `extension/apps/browser/webpack/manifest.js`: wired `applyChromeReleaseKey` from `nomidocloud-release-config.js` to inject `manifest.key` only on Chrome builds when configured (plan `10.extension.2`).
- `extension/apps/browser/webpack.base.js`: exposed `NOMIDOCLOUD_CHROME_STORE_URL` and `NOMIDOCLOUD_FIREFOX_STORE_URL` via `DefinePlugin` from `loadReleaseConfig()` (plan `10.extension.2`).
- `extension/libs/common/src/vault/utils/get-web-store-url.ts`: returned validated HTTPS Chrome Web Store / Firefox AMO URLs from build env or `""` when unset (plan `10.extension.2`).
- `extension/apps/browser/.gitignore`: ignored `config/release.local.json`, `*.pem`, and `*.crx` (plan `10.extension.2`).
- `extension/apps/browser/package.json`: added `print:ids` script invoking `scripts/nomidocloud-extension-ids.mjs` (plan `10.extension.2`).
- `android/app/build.gradle.kts`: added env/properties-driven `signingConfigs.create("release")` with all-or-nothing guard, optional `NOMIDOCLOUD_VERSION_{CODE,NAME}` overrides, and `beta`/`release` signing wiring (plan `10.android.3`).
- `android/.gitignore`: ignored `signing.properties`, `*.keystore`, `*.jks`, `/app/google-services.json`, `/app/src/standard/google-services.json`, and `/app/src/standardDebug/google-services.json` (plan `10.android.3`).
- `ios/Configs/Bitwarden-Debug.xcconfig`: set `APS_ENVIRONMENT = development` (plan `10.ios.4`).
- `ios/Configs/Bitwarden-Release.xcconfig`: set `APS_ENVIRONMENT = production` (plan `10.ios.4`).
- `ios/Bitwarden/Application/Support/Bitwarden.entitlements`: parameterized `aps-environment` to `$(APS_ENVIRONMENT)` while keeping `associated-domains` empty and group/keychain identifiers unchanged (plan `10.ios.4`).
- `ios/.gitignore`: ignored `*.p12`, `*.mobileprovision`, `*.provisionprofile`, `*.cer`, and `Bitwarden/Application/Support/GoogleService-Info.local.plist` (plan `10.ios.4`).
- `backend/docker/Dockerfile.j2`: added non-root `nomido` user/group (`10001:10001`), `/data` ownership, `ROCKET_PORT=8080`, `EXPOSE 8080`, and `USER 10001:10001` in the runtime stage (plan `15.backend.1`).
- `backend/docker/Dockerfile.debian`: re-rendered runtime stage with non-root `nomido` (`10001:10001`), `/data` ownership, `ROCKET_PORT=8080`, `EXPOSE 8080`, and `USER 10001:10001` (plan `15.backend.1`).
- `backend/docker/Dockerfile.alpine`: re-rendered runtime stage with non-root `nomido` (`10001:10001`), `/data` ownership, `ROCKET_PORT=8080`, `EXPOSE 8080`, and `USER 10001:10001` (plan `15.backend.1`).
- `backend/Dockerfile`: synced via symlink with `backend/docker/Dockerfile.debian` for non-root `10001:10001` and port `8080` (plan `15.backend.1`).
- `backend/docker/healthcheck.sh`: updated default `ROCKET_PORT` fallback from `80` to `8080` (plan `15.backend.1`).
- `extension/libs/common/src/abstractions/api.service.ts`: exported `NomidocloudPlaintextConsentDelegate` and optional `setPlaintextConsentDelegate?` method on `ApiService` (plan `17.extension.1`).
- `extension/libs/common/src/services/api.service.ts`: added `ensureAllowedUrl` check enforcing HTTPS, loopback HTTP, or consented plaintext HTTP in `fetch` and `postAttachmentFile` (plan `17.extension.1`).
- `extension/libs/angular/src/auth/self-hosted-env-config-dialog/self-hosted-env-config-dialog.component.ts`: wired LAN discovery selection, strict `http://`/`https://` scheme validation, blocking plaintext HTTP confirmation dialog, and stale-host consent revocation (plan `17.extension.1`).
- `extension/libs/angular/src/auth/self-hosted-env-config-dialog/self-hosted-env-config-dialog.component.html`: mounted `<nomidocloud-lan-discovery-panel>` below `baseUrl` (plan `17.extension.1`).
- `extension/apps/browser/src/popup/services/services.module.ts`: provided `NomidocloudPlaintextConsentService` and wired its `setPlaintextConsentDelegate` onto `ApiService` in popup `APP_INITIALIZER` (plan `17.extension.1`).
- `extension/apps/browser/src/background/main.background.ts`: instantiated `NomidocloudPlaintextConsentService` and wired `setPlaintextConsentDelegate` onto background `apiService` (plan `17.extension.1`).
- `extension/apps/browser/src/_locales/en/messages.json`: added `nomidocloudLan*`, `nomidocloudPlaintext*`, and `selfHostedEnvInvalidUrlScheme` English i18n messages (plan `17.extension.1`).
- `extension/libs/components/src/tw-theme.css`: mapped `:root` and `.theme_dark` brand, neutral, surface, text, border, and illustration CSS variables to `agents/ecosystem/tokens.json` while keeping danger/warning/success/status/red/orange/yellow/green/pink/code colors untouched (plan `17.extension.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/datasource/network/di/PlatformNetworkModule.kt`: wired `Lazy<NomidocloudPlaintextConsentManager>` via `plaintextConsentProvider` in `BitwardenServiceClientConfig` (plan `18.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/environment/EnvironmentScreen.kt`: mounted `NomidocloudLanDiscoveryPanel` below `serverUrl` and rendered `BitwardenTwoButtonDialog` for `EnvironmentState.DialogState.PlaintextHttpConsent` (plan `18.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/environment/EnvironmentViewModel.kt`: injected `NomidocloudLanDiscoveryManager` and `NomidocloudPlaintextConsentManager`, handled `FindServerClick`/`DiscoveredServerClick`/`ConfirmPlaintextHttpConsentClick`, gated unconsented non-loopback HTTP saves, and revoked stale consented hosts (plan `18.android.1`).
- `android/app/src/test/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/environment/EnvironmentViewModelTest.kt`: wired mock `NomidocloudLanDiscoveryManager` and `NomidocloudPlaintextConsentManager` in `createViewModel` and updated plaintext HTTP `SaveClick` expectations (plan `18.android.1`).
- `android/network/src/main/kotlin/com/bitwarden/network/BitwardenServiceClientImpl.kt`: built optional `NomidocloudPlaintextConsentInterceptor` from `plaintextConsentProvider` and passed it to `RetrofitsImpl` (plan `18.android.1`).
- `android/network/src/main/kotlin/com/bitwarden/network/model/BitwardenServiceClientConfig.kt`: added optional `plaintextConsentProvider: ((String) -> Boolean)? = null` callback (plan `18.android.1`).
- `android/network/src/main/kotlin/com/bitwarden/network/retrofit/RetrofitsImpl.kt`: attached optional `plaintextConsentInterceptor` on authenticated, unauthenticated, and non-external static Retrofit clients while keeping `externalOkHttpClient` un-intercepted (plan `18.android.1`).
- `android/ui/src/main/kotlin/com/bitwarden/ui/platform/theme/color/ColorScheme.kt`: mapped `PrimitiveColors` `gray100`..`gray1400` and `blue050`..`blue700` to `agents/ecosystem/tokens.json` while keeping green, red, yellow, orange, and pink values untouched (plan `18.android.1`).
- `android/ui/src/main/res/values/strings.xml`: added English `nomidocloud_lan_*` and `nomidocloud_plaintext_http_*` string resources (plan `18.android.1`).
- `ios/BitwardenShared/Core/Platform/Services/API/APIService.swift`: wrapped `tunnelClient` in `NomidocloudPlaintextConsentHTTPClient` for `httpServiceBuilder` (keeping `fillAssistService` un-gated) and exposed `setPlaintextConsentHandler(_:)` (plan `19.ios.1`).
- `ios/BitwardenShared/Core/Platform/Services/ServiceContainer.swift`: instantiated `DefaultNomidocloudLanDiscoveryService` and `DefaultNomidocloudPlaintextConsentService`, wired `apiService.setPlaintextConsentHandler`, and exposed both services (plan `19.ios.1`).
- `ios/BitwardenShared/Core/Platform/Services/Services.swift`: added `HasNomidocloudLanDiscoveryService` and `HasNomidocloudPlaintextConsentService` protocols and `Services` conformance (plan `19.ios.1`).
- `ios/BitwardenShared/Core/Platform/Services/TestHelpers/ServiceContainer+Mocks.swift`: registered `MockNomidocloudLanDiscoveryService` and `MockNomidocloudPlaintextConsentService` in `withMocks` and wired `apiService.setPlaintextConsentHandler` (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedState.swift`: added `lanDiscoveryState` and `DialogState.plaintextHttpConsent(pendingURLs:)` (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedAction.swift`: added `discoveredServerTapped(String)` action (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedEffect.swift`: added `findServerTapped` and `confirmPlaintextHttpConsent` effects (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedProcessor.swift`: added `HasNomidocloudLanDiscoveryService` and `HasNomidocloudPlaintextConsentService`, handled `findServerTapped`/`discoveredServerTapped`/`confirmPlaintextHttpConsent`, gated unconsented non-loopback HTTP saves, and revoked stale plaintext host consent (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedView.swift`: mounted `NomidocloudLanDiscoveryView` below `serverUrl` and presented the `plaintextHttpConsent` blocking alert (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/Landing/SelfHosted/SelfHostedProcessorTests.swift`: wired `MockNomidocloudLanDiscoveryService` and `MockNomidocloudPlaintextConsentService` in `setUpWithError` (plan `19.ios.1`).
- `ios/BitwardenResources/Localizations/en.lproj/Localizable.strings`: added English `NomidocloudLan*` and `NomidocloudPlaintextHttp*` localization strings (plan `19.ios.1`).
- `ios/BitwardenShared/UI/Auth/AuthCoordinator.swift`: added `HasNomidocloudLanDiscoveryService` and `HasNomidocloudPlaintextConsentService` to `AuthCoordinator.Services` (plan `19.ios.1`).
- `ios/BitwardenResources/Colors.xcassets/` (38 mapped colorset `Contents.json` files): updated light and dark sRGB hex components from `agents/ecosystem/tokens.json` while keeping the 16 danger/warning/error/success/codePink/iconBadgeBackground colorsets untouched (plan `19.ios.1`).
- `backend/src/config.rs`: `validate_cloud_services` call (plan `22.backend.1`).
- `backend/.env.template`: push and fill-assist comments (plan `22.backend.1`).
- `extension/apps/browser/src/popup/tabs-v2.component.ts`: Send tab gated by `isNomidocloudWebVaultAvailable()` (plan `23.extension.1`).
- `extension/apps/browser/src/popup/app-routing.module.ts`: `nomidocloudWebVaultGuard` on the 5 Send/share routes (plan `23.extension.1`).
- `extension/apps/browser/src/tools/popup/settings/about-page/about-page-v2.component.{ts,html}`: Web vault button gated (plan `23.extension.1`).
- `extension/apps/browser/src/auth/popup/settings/account-security.component.{ts,html,spec.ts}`: change master password row and `changePassword()` gated (plan `23.extension.1`).
- `extension/apps/browser/src/vault/popup/settings/more-from-bitwarden-page.component.{ts,html,spec.ts}`: Free families link gated (plan `23.extension.1`).
- `extension/libs/auth/src/angular/two-factor-auth/two-factor-auth.component.{ts,html,spec.ts}`: recovery-code button gated; the spec's provider list was extracted into `buildProviders()` for the new case (plan `23.extension.1`).
- `extension/libs/angular/src/billing/components/premium-upgrade-dialog/premium-upgrade-dialog.component.{ts,spec.ts}`: web-vault fallback shows the `nomidocloudWebAppUnavailable` toast (plan `23.extension.1`).
- `extension/apps/browser/src/_locales/en/messages.json`: added `nomidocloudWebAppUnavailable` (plan `23.extension.1`).
- `extension/apps/browser/src/auth/popup/settings/account-security.component.spec.ts`, `extension/apps/browser/src/vault/popup/settings/more-from-bitwarden-page.component.spec.ts`, `extension/libs/auth/src/angular/two-factor-auth/two-factor-auth.component.spec.ts`: the "web vault off" tests force `isNomidocloudWebVaultAvailable` to `false` (`jest.spyOn` / delegating `jest.mock`) now that the URL is set (plan `30.clients.1`).
- `android/app/src/main/AndroidManifest.xml`: removed the `android.intent.action.SEND` intent filter (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/manager/PolicyManagerImpl.kt`: Send policy forced to disabled while `NomidocloudWebVault` is unavailable (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/vaultunlockednavbar/VaultUnlockedNavBarViewModel.kt`: `SendShortcut` ignored when sends are disabled (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/data/platform/manager/FirstTimeActionManagerImpl.kt`: import-logins card and badge gated (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/settings/{about/AboutScreen,about/AboutViewModel,accountsecurity/AccountSecurityScreen,accountsecurity/AccountSecurityViewModel,vault/VaultSettingsViewModel,vault/VaultSettingsScreen}.kt`: web-vault rows hidden, `showImportItems` state added (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/auth/feature/twofactorlogin/TwoFactorLoginViewModel.kt`: recovery-code method filtered out while the gate is closed (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/platform/feature/premium/plan/{PlanScreen,PlanViewModel}.kt`: "Manage plan" hidden and ignored while the gate is closed (plan `24.android.1`).
- `android/app/src/main/kotlin/fr/volandd/nomidocloud/password/ui/{vault/feature/vault/VaultViewModel,vault/feature/itemlisting/VaultItemListingViewModel,vault/feature/item/VaultItemViewModel,vault/feature/addedit/VaultAddEditViewModel,vault/feature/attachments/AttachmentsViewModel,platform/feature/search/SearchViewModel,tools/feature/send/addedit/AddEditSendViewModel}.kt`: premium-upgrade web fallback shows the `nomidocloud_web_app_unavailable` snackbar (plan `24.android.1`).
- `android/ui/src/main/res/values/strings.xml`: added `nomidocloud_web_app_unavailable` (plan `24.android.1`).
- `ios/project-pm.yml`: removed the share extension from the app's embedded dependencies; the target definition stays (plan `25.ios.1`).
- `ios/BitwardenShared/Core/Vault/Services/PolicyService.swift`: Send policy forced to disabled while `NomidocloudWebVault` is unavailable (plan `25.ios.1`).
- `ios/BitwardenShared/UI/Platform/Tabs/TabCoordinator.swift`: first tab build uses `NomidocloudWebVault.isAvailable` for Send (plan `25.ios.1`).
- `ios/BitwardenShared/UI/Platform/Settings/Settings/{About/AboutProcessor,About/AboutView,Vault/VaultSettingsProcessor,Vault/VaultSettingsView,Vault/VaultSettingsState,AccountSecurity/AccountSecurityProcessor,AccountSecurity/AccountSecurityView,SettingsState}.swift`: web-vault rows, import card and import badge hidden, processor actions guarded (plan `25.ios.1`).
- `ios/BitwardenShared/UI/Auth/Login/TwoFactorAuth/TwoFactorAuthProcessor.swift`: recovery-code method offered only when the gate is open (plan `25.ios.1`).
- `ios/BitwardenShared/UI/Billing/{PremiumUpgradeHelper,PremiumPlan/PremiumPlanProcessor}.swift`, `ios/BitwardenShared/UI/Vault/Vault/VaultGroup/VaultGroupProcessor.swift`: web fallbacks show the `NomidocloudWebAppUnavailable` alert (plan `25.ios.1`).
- `ios/BitwardenShared/UI/Vault/Vault/VaultList/VaultListState.swift`: vault-list import card hidden while the gate is closed (plan `25.ios.1`).
- `ios/BitwardenShared/Core/Autofill/Repositories/FillAssistRepository.swift`: `performSync()` skips hosts ending in `.invalid` (plan `25.ios.1`).
- `ios/BitwardenResources/Localizations/en.lproj/Localizable.strings`: added `NomidocloudWebAppUnavailable` (plan `25.ios.1`).
- `backend/src/config.rs`: added the `nomidocloud_home` config group and its helpers (Home mode detection, `/app-data` default data folder) (plan `27.backend.1`).
- `backend/src/db/models/user.rs`: added `User::new_with_uuid` so Home provisioning can set `uuid = user_id` (plan `27.backend.1`).
- `backend/src/api/core/mod.rs`: mounted the C-1 `GET /api/version` route (plan `27.backend.1`).
- `backend/src/main.rs`: mounted the Home internal routes and skipped the entitlement job in Home mode (plan `27.backend.1`).
- `backend/src/util.rs`: frame-ancestors CSP for Home portal framing; `save_temp_file_to_dir` creates dirs `0750` and files `0640` (plan `27.backend.1`); `home_file_location` resolves the per-app path from C-1 `app_path` (`?app=password`, F-10 Wave A T3).
- `backend/src/api/web.rs`: `/attachments` routes personal vs org storage paths; `/__nomido/session` returns `401 {"error":"NOT_SIGNED_IN"}` JSON ahead of the SPA fallback (plan `27.backend.1`).
- `backend/src/api/core/ciphers.rs`: attachment mutations route to per-user Home storage and return `503 STORAGE_READ_ONLY` when storage is read-only (plan `27.backend.1`).
- `backend/src/api/core/sends.rs`: Send file mutations route to per-user Home storage and return `503 STORAGE_READ_ONLY` when storage is read-only (plan `27.backend.1`).
- `backend/src/db/models/attachment.rs`: per-user Home storage path resolution and read-only guard for attachment writes (plan `27.backend.1`).
- `backend/src/db/models/send.rs`: per-user Home storage path resolution and read-only guard for Send file writes (plan `27.backend.1`).
- `backend/src/db/models/cipher.rs`: cipher delete runs a preflight that refuses when Home storage is read-only (plan `27.backend.1`).
- `backend/docker/Dockerfile.j2`: added the `web-builder` stage (BuildKit `web` context, `node_auth_token` secret mount), `WEB_BUILD_ID` before the final cargo build, `/web-vault` copy with `chmod -R a+rX`, `WEB_VAULT_FOLDER=/web-vault` and `TMP_FOLDER=/tmp/vw-tmp` (plan `29.release.1`).
- `backend/docker/Dockerfile.debian`: re-rendered with the `web-builder` stage, `WEB_BUILD_ID` and the `/web-vault` bundle (plan `29.release.1`).
- `backend/docker/Dockerfile.alpine`: re-rendered with the `web-builder` stage, `WEB_BUILD_ID` and the `/web-vault` bundle (plan `29.release.1`).
- `backend/Dockerfile`: follows `backend/docker/Dockerfile.debian` (symlink) (plan `29.release.1`).
- `backend/docker/docker-bake.hcl`: `_default_attributes` maps the BuildKit named context `web = "../web"` (plan `29.release.1`).
- `backend/docker/start.sh`: creates `${TMP_FOLDER:-/tmp/vw-tmp}` before `exec` for the Home read-only rootfs (plan `29.release.1`).
- `backend/.env.template`: documented `NOMIDO_HOME_ID`, `HOME_INTERNAL_URL`, `HOME_OIDC_JWKS_URL`, `HOME_PROVISIONING_TOKEN` and `WEB_BUILD_ID` (plan `29.release.1`).
- `android/app/src/main/res/values/ic_launcher_background.xml`: `ic_launcher_background` set to `#FFFFFFFF` per F-13 C-1 (plan `40.android.1`).
- `android/authenticator/src/main/res/values/ic_launcher_background.xml`: `ic_launcher_background` set to `#FFFFFF` per F-13 C-1 (plan `40.android.1`).
- `android/authenticator/src/main/res/values-night/ic_launcher_background.xml`: `ic_launcher_background` set to `#FFFFFF` per F-13 C-1 (plan `40.android.1`).
