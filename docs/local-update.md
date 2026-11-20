# 局域网自建更新分发

本分支的自动更新不再走官方 `https://releases.ecopaste.cn`，改为从内网 IIS（`https://192.168.8.1/Update/EcoPaste/`）分发，并使用本仓库自有的更新签名密钥。

## 签名密钥

- 私钥：`C:\Users\heipa\.tauri\ecopaste.key`，空口令；**不入仓库、不进 WebRoot**。
- 公钥：key id `E5813F8D26817250`，已写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。
- 换密钥的代价：与官方安装包互相不可更新。私钥一旦丢失，所有已发布的客户端都无法再自动更新，只能重装，因此需要单独备份。

## 更新端点

- 编译期默认值在 `src-tauri/src/update.rs` 顶部三个常量：`DEFAULT_STABLE_ENDPOINT`、`DEFAULT_BETA_ENDPOINT`、`DEFAULT_NIGHTLY_ENDPOINT`，分别指向 `update.json`、`update-beta.json`、`update-nightly.json`。
- 运行期可被环境变量覆盖：`ECOPASTE_UPDATE_ENDPOINT`、`ECOPASTE_UPDATE_BETA_ENDPOINT`、`ECOPASTE_UPDATE_NIGHTLY_ENDPOINT`。
- 公钥同样支持运行期覆盖：`TAURI_UPDATER_PUBLIC_KEY`、`TAURI_SIGNING_PUBLIC_KEY`。
- 注意：`update.rs` 里 `updater_builder().endpoints(...)` 会覆盖 `tauri.conf.json` 的 `endpoints`，**只改配置文件不生效**，两处需同步。

## 构建

```powershell
$env:PATH = "C:\Program Files\nodejs;" + $env:PATH          # 必须用系统 Node 24
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content "C:\Users\heipa\.tauri\ecopaste.key" -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
$env:PLATFORM = "windows"
pnpm tauri build --target x86_64-pc-windows-msvc --bundles nsis
```

两个坑：

- `TAURI_SIGNING_PRIVATE_KEY` 要**私钥文件内容**；`TAURI_SIGNING_PRIVATE_KEY_PATH` 不被 CLI 识别，会在打包末尾报 “A public key has been found, but no private key”。
- Tauri v2 的 NSIS 更新产物是 `EcoPaste_<version>_x64-setup.exe` + `EcoPaste_<version>_x64-setup.exe.sig`；`.nsis.zip` 只在 `createUpdaterArtifacts: "v1Compatible"` 时产生。

产物位于 `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`。

## 发布目录

`D:\WebRoot\Update\EcoPaste`（对外 `https://192.168.8.1/Update/EcoPaste/`）：

| 文件 | 作用 |
|---|---|
| `EcoPaste_<version>_x64-setup.exe` | 安装包本体，updater 直接下载这个 |
| `EcoPaste_<version>_x64-setup.exe.sig` | minisign 签名（base64），写进 JSON 的 `signature` 字段 |
| `update.json` / `update-beta.json` / `update-nightly.json` | 三通道静态更新元数据，内容一致 |
| `web.config` | 目录级 MIME 修正 |
| `ecopaste-update-192.168.8.1.cer` | 服务端自签证书，供其他机器导入信任 |

`web.config` 解决两类 IIS 默认行为：

- `.sig` 未注册扩展名 → 默认 `404.3`；映射为 `application/pgp-signature`。
- updater 下载固定发 `Accept: application/octet-stream`，与 IIS 给出的 `application/x-zip-compressed` 不匹配 → `406`；`.exe` 显式映射为 `application/octet-stream`。

## 更新元数据

```json
{
  "version": "1.1.0",
  "notes": "更新说明",
  "pub_date": "2026-11-20T16:09:03Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<.sig 文件的完整内容>",
      "url": "https://192.168.8.1/Update/EcoPaste/EcoPaste_1.1.0_x64-setup.exe"
    }
  }
}
```

`version` 小于等于客户端当前版本时，更新窗口显示“已是最新”；要触发更新必须抬高版本号后重新构建发布。

## 发布后校验

```powershell
foreach ($n in 'update.json','update-beta.json','update-nightly.json') {
  curl.exe -sS -o NUL -w "$n %{http_code} %{content_type}`n" "https://192.168.8.1/Update/EcoPaste/$n"
}
curl.exe -sS -H "Accept: application/octet-stream" -o NUL -w "%{http_code} %{content_type}`n" `
  "https://192.168.8.1/Update/EcoPaste/EcoPaste_1.1.0_x64-setup.exe"
```

期望：三份 JSON 为 `200 application/json`；exe 为 `200 application/octet-stream`。`.sig` 解码后第二行 key id 应与 `ecopaste.key.pub` 解码后的 key id（`E5813F8D26817250`）一致。

## 已知风险

- **降级安装**：本地版本号低于已装版本时属覆盖降级，NSIS 是否拦截未验证。
- **提权**：安装在 `Program Files` 时，`installMode: passive` 的静默更新需要管理员权限，否则可能失败。
- **证书信任**：其他客户端机器需先导入 `ecopaste-update-192.168.8.1.cer`，否则 updater 的 TLS 握手失败。
- **上游合并**：`update.rs` 常量与 `tauri.conf.json` 的 `pubkey` / `endpoints` 会与上游持续产生冲突。
