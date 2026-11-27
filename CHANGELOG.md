# Changelog

## [1.1.1-beta.4](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.3...v1.1.1-beta.4) (2026-11-27)

### ✨ Features

* add multiple copy sounds and custom audio support ([321c856](https://github.com/EcoPasteHub/EcoPaste/commit/321c8563acb99a56889c97ea2768477e7567692c))

## [1.1.1-beta.3](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.2...v1.1.1-beta.3) (2026-11-25)

### ✨ Features

* reference local image files instead of writing clipboard copies ([618b92b](https://github.com/EcoPasteHub/EcoPaste/commit/618b92babb78e2aca9d5c2ce54acf248b5b4bda6))

### ⚡️ Performance

* keep clipboard list refresh within a single frame when the window opens ([4e56517](https://github.com/EcoPasteHub/EcoPaste/commit/4e565170310b4369112cb77728046e346b343b14))

## [1.1.1-beta.2](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.1...v1.1.1-beta.2) (2026-11-24)

### 🐛 Bug Fixes

* relax power policy for administrator tasks and mark task-driven launches as silent ([8d033ff](https://github.com/EcoPasteHub/EcoPaste/commit/8d033ffa743429625509dda3833602ca567d0dd0))

## [1.1.1-beta.1](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-nightly.20260813.1...v1.1.1-beta.1) (2026-11-22)

### ✨ Features

* add check-for-updates action in update settings ([d7fb094](https://github.com/EcoPasteHub/EcoPaste/commit/d7fb09461819a92f34deec82712945dc927085d6))

### 🐛 Bug Fixes

* inject paste keystrokes only after the target control gains focus ([7dcb393](https://github.com/EcoPasteHub/EcoPaste/commit/7dcb393184eae41578d276953c8071d9d03121cd))
* adopt upstream paste handoff and image write-back deduplication ([3457a79](https://github.com/EcoPasteHub/EcoPaste/commit/3457a79de0132745db5d77445a0b349d24cf18bb))
* stop treating Office/WPS text as images ([cd70bf1](https://github.com/EcoPasteHub/EcoPaste/commit/cd70bf155b7540c0454e91ccc957d0506694b2f5))
* align administrator autostart with login autostart ([23646e9](https://github.com/EcoPasteHub/EcoPaste/commit/23646e960fdd3a24fc8b26478d7e256b6d61dee5))

### ⚡️ Performance

* keep clipboard list ordering in a memory index ([9f1587d](https://github.com/EcoPasteHub/EcoPaste/commit/9f1587d5b784aa5cf8f63b7c11a89344cb05f237))

## [1.1.0](https://github.com/EcoPasteHub/EcoPaste/compare/v1.0.0...v1.1.0) (2026-07-22)

### ✨ Features

* add image save context menu ([#1353](https://github.com/EcoPasteHub/EcoPaste/issues/1353)) ([746cc05](https://github.com/EcoPasteHub/EcoPaste/commit/746cc0558d656ddb694c47c81a46549b89139c79))
* add nightly update channel support ([#1350](https://github.com/EcoPasteHub/EcoPaste/issues/1350)) ([9544725](https://github.com/EcoPasteHub/EcoPaste/commit/95447258f9e443d5285d46b775c7279d3d14fddc))

### 🐛 Bug Fixes

* correct timezone offset for legacy data import ([#1338](https://github.com/EcoPasteHub/EcoPaste/issues/1338)) ([d6ea9ed](https://github.com/EcoPasteHub/EcoPaste/commit/d6ea9ed4d1ce6af99673a53a3c1ed78068f83d53))
* deduplicate Windows autostart entries ([#1355](https://github.com/EcoPasteHub/EcoPaste/issues/1355)) ([0d87458](https://github.com/EcoPasteHub/EcoPaste/commit/0d87458b70323da27456cfaa16b51dcde9ea220e))
* prevent app freezes that may cause history loss ([#1342](https://github.com/EcoPasteHub/EcoPaste/issues/1342)) ([7a75196](https://github.com/EcoPasteHub/EcoPaste/commit/7a75196e90f4a4abfb49d9f84c591d80c735a468))
* quote windows autostart paths ([#1369](https://github.com/EcoPasteHub/EcoPaste/issues/1369)) ([d9d718e](https://github.com/EcoPasteHub/EcoPaste/commit/d9d718e456173e62f112ebd96609c049a331a1e8))
* retry Windows clipboard reads for screenshot capture ([#1367](https://github.com/EcoPasteHub/EcoPaste/issues/1367)) ([e6f7e80](https://github.com/EcoPasteHub/EcoPaste/commit/e6f7e80e83ae18681a976929d710d99119168866))
* show logo for clipboard items without source app ([#1370](https://github.com/EcoPasteHub/EcoPaste/issues/1370)) ([ad9eee0](https://github.com/EcoPasteHub/EcoPaste/commit/ad9eee0f1b7e3abe6546d4b3ac0fc8d4899bd5cb))
* skip invalid legacy import rows ([#1326](https://github.com/EcoPasteHub/EcoPaste/issues/1326)) ([c0f2d58](https://github.com/EcoPasteHub/EcoPaste/commit/c0f2d587677ab51f9c707f1e50fda6a83ce78a3e))
* update beta preference copy ([#1329](https://github.com/EcoPasteHub/EcoPaste/issues/1329)) ([185bb25](https://github.com/EcoPasteHub/EcoPaste/commit/185bb2520e8ce90da8246c0c73b1ce87e54403e5))

## [1.0.0](https://github.com/EcoPasteHub/EcoPaste/compare/v0.6.0-beta.3...v1.0.0) (2026-07-03)

This is a fully refactored version of EcoPaste. The app is lighter, faster, and more stable overall.

### ✨ Features

- EcoPaste can now open on Windows without taking focus from other windows.
- Added a Windows Win+V toggle, so EcoPaste can replace the system clipboard panel.
- Added first-run onboarding for permissions, shortcuts, ignored apps, and legacy data import.
- Added source app detection and ignored apps, so you can control which apps are excluded from clipboard history.
- Added capture preferences for saved content types, size limits, and priority.
- Added sensitive content protection to automatically skip high-risk content such as private keys, tokens, AWS keys, and JWTs.
- Added full content preview for text, image, and file records.
- Added drag-out support for dragging text, rich text, images, and file records into external apps.
- Added deletion protection for favorites and pinned items.
- Added preference search and preference reset.
- Backup import and export now support encrypted backups and merge import.
- Added a Windows administrator launch setting.
- Moved software updates into a dedicated window for checking, downloading, and installing new versions.
- More new features are ready for you to download, try, and explore.

### 🐛 Bug Fixes

- Fixed autostart not working when EcoPaste runs as administrator on Windows.

### ⚡️ Performance

- Clipboard monitoring, search, list rendering, and content preview are faster and more stable.
- App startup, everyday usage, and background resource usage have been further optimized.
- Image thumbnails, app icons, and file icons now load more efficiently.
- Added lightweight mode to reduce background refresh work and memory usage after the window is hidden.

### ⚠️ Upgrade Notice

- This refactored version only supports macOS and Windows.
- This version supports migrating history data from the legacy app during first-run onboarding.
