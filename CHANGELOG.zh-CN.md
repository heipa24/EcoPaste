# 更新日志

## [1.1.1-beta.4](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.3...v1.1.1-beta.4) (2026-11-27)

### ✨ 新功能

* 复制成功提示音支持多音效与自定义音频 ([321c856](https://github.com/EcoPasteHub/EcoPaste/commit/321c8563acb99a56889c97ea2768477e7567692c))

## [1.1.1-beta.3](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.2...v1.1.1-beta.3) (2026-11-25)

### ✨ 新功能

* 复制本地图片时引用文件路径，不再落盘副本 ([618b92b](https://github.com/EcoPasteHub/EcoPaste/commit/618b92babb78e2aca9d5c2ce54acf248b5b4bda6))

### ⚡️ 性能优化

* 打开窗口的剪贴板列表刷新压到单帧内 ([4e56517](https://github.com/EcoPasteHub/EcoPaste/commit/4e565170310b4369112cb77728046e346b343b14))

## [1.1.1-beta.2](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-beta.1...v1.1.1-beta.2) (2026-11-24)

### 🐛 问题修复

* 放宽管理员任务电源策略并标记任务拉起的静默启动 ([8d033ff](https://github.com/EcoPasteHub/EcoPaste/commit/8d033ffa743429625509dda3833602ca567d0dd0))

## [1.1.1-beta.1](https://github.com/EcoPasteHub/EcoPaste/compare/v1.1.1-nightly.20260813.1...v1.1.1-beta.1) (2026-11-22)

### ✨ 新功能

* 更新设置新增立即检查更新 ([d7fb094](https://github.com/EcoPasteHub/EcoPaste/commit/d7fb09461819a92f34deec82712945dc927085d6))

### 🐛 问题修复

* 粘贴交接在目标控件取得键盘焦点后才注入按键 ([7dcb393](https://github.com/EcoPasteHub/EcoPaste/commit/7dcb393184eae41578d276953c8071d9d03121cd))
* 接入上游 #1441 粘贴交接与图片写回去重 ([3457a79](https://github.com/EcoPasteHub/EcoPaste/commit/3457a79de0132745db5d77445a0b349d24cf18bb))
* 粘贴 Office/WPS 文本不再被识别为图片 ([cd70bf1](https://github.com/EcoPasteHub/EcoPaste/commit/cd70bf155b7540c0454e91ccc957d0506694b2f5))
* 管理员自启与自启动对齐 ([23646e9](https://github.com/EcoPasteHub/EcoPaste/commit/23646e960fdd3a24fc8b26478d7e256b6d61dee5))

### ⚡️ 性能优化

* 剪贴板列表排序改为内存索引，不再全表扫描 ([9f1587d](https://github.com/EcoPasteHub/EcoPaste/commit/9f1587d5b784aa5cf8f63b7c11a89344cb05f237))

## [1.1.0](https://github.com/EcoPasteHub/EcoPaste/compare/v1.0.0...v1.1.0) (2026-07-22)

### ✨ 新功能

* 新增保存图片右键菜单 ([#1353](https://github.com/EcoPasteHub/EcoPaste/issues/1353)) ([746cc05](https://github.com/EcoPasteHub/EcoPaste/commit/746cc0558d656ddb694c47c81a46549b89139c79))
* 新增每日构建更新通道支持 ([#1350](https://github.com/EcoPasteHub/EcoPaste/issues/1350)) ([9544725](https://github.com/EcoPasteHub/EcoPaste/commit/95447258f9e443d5285d46b775c7279d3d14fddc))

### 🐛 问题修复

* 修正旧版数据导入的时区偏移 ([#1338](https://github.com/EcoPasteHub/EcoPaste/issues/1338)) ([d6ea9ed](https://github.com/EcoPasteHub/EcoPaste/commit/d6ea9ed4d1ce6af99673a53a3c1ed78068f83d53))
* 去除重复的 Windows 开机启动项 ([#1355](https://github.com/EcoPasteHub/EcoPaste/issues/1355)) ([0d87458](https://github.com/EcoPasteHub/EcoPaste/commit/0d87458b70323da27456cfaa16b51dcde9ea220e))
* 防止应用卡死导致历史记录丢失 ([#1342](https://github.com/EcoPasteHub/EcoPaste/issues/1342)) ([7a75196](https://github.com/EcoPasteHub/EcoPaste/commit/7a75196e90f4a4abfb49d9f84c591d80c735a468))
* 为 Windows 开机启动路径添加引号 ([#1369](https://github.com/EcoPasteHub/EcoPaste/issues/1369)) ([d9d718e](https://github.com/EcoPasteHub/EcoPaste/commit/d9d718e456173e62f112ebd96609c049a331a1e8))
* 截图采集时重试读取 Windows 剪贴板 ([#1367](https://github.com/EcoPasteHub/EcoPaste/issues/1367)) ([e6f7e80](https://github.com/EcoPasteHub/EcoPaste/commit/e6f7e80e83ae18681a976929d710d99119168866))
* 没有来源应用的剪贴板记录显示 Logo ([#1370](https://github.com/EcoPasteHub/EcoPaste/issues/1370)) ([ad9eee0](https://github.com/EcoPasteHub/EcoPaste/commit/ad9eee0f1b7e3abe6546d4b3ac0fc8d4899bd5cb))
* 跳过旧版数据导入中的无效记录 ([#1326](https://github.com/EcoPasteHub/EcoPaste/issues/1326)) ([c0f2d58](https://github.com/EcoPasteHub/EcoPaste/commit/c0f2d587677ab51f9c707f1e50fda6a83ce78a3e))
* 更新测试版偏好设置文案 ([#1329](https://github.com/EcoPasteHub/EcoPaste/issues/1329)) ([185bb25](https://github.com/EcoPasteHub/EcoPaste/commit/185bb2520e8ce90da8246c0c73b1ce87e54403e5))

## [1.0.0](https://github.com/EcoPasteHub/EcoPaste/compare/v0.6.0-beta.3...v1.0.0) (2026-07-03)

这是 EcoPaste 的全新重构版本，应用整体更轻、更快，也更稳定。

### ✨ 新功能

- Windows 打开 EcoPaste 时支持不抢占其他窗口焦点。
- 新增 Windows Win+V 唤起开关，可用 EcoPaste 替代系统剪贴板面板。
- 新增首次启动引导，帮助完成权限、快捷键、忽略应用和旧版数据导入设置。
- 新增来源应用识别与忽略应用，可按应用控制哪些内容不保存到历史记录。
- 新增采集偏好，可控制保存的内容类型、大小限制和优先顺序。
- 新增敏感内容保护，自动跳过私钥、Token、AWS Key、JWT 等高风险内容。
- 新增完整内容预览，支持预览文本、图片和文件记录。
- 新增拖出能力，可将文本、富文本、图片和文件记录拖到外部应用。
- 新增收藏项与置顶项删除保护。
- 新增偏好设置搜索和重置偏好设置。
- 备份导入导出新增加密备份和合并导入支持。
- 新增 Windows 管理员权限启动设置。
- 软件更新改为独立窗口，可检查、下载并安装新版本。
- 更多新功能，等你下载体验与探索。

### 🐛 问题修复

- 修复 Windows 以管理员权限运行时开机自启动失效的问题。

### ⚡️ 性能优化

- 剪贴板监听、搜索、列表展示和内容预览更快更稳定。
- 应用启动、日常使用和后台资源占用进一步优化。
- 图片缩略图、应用图标和文件图标加载更高效。
- 新增轻量模式，窗口隐藏后减少后台刷新与内存占用。

### ⚠️ 升级说明

- 本重构版仅支持 macOS 和 Windows。
- 本版本支持迁移旧版历史数据，可在首次启动引导中完成导入。
