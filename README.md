#⚔️ RM Studio

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](./LICENSE)
[![Rust + Tauri v2](https://img.shields.io/badge/Rust-Tauri%20v2-orange.svg)](https://tauri.app/)
[![React 18](https://img.shields.io/badge/React-18-61dafb.svg)](https://react.dev/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-blue.svg)](#运行环境)

**一款使用 Rust + Tauri v2 构建的 RPG Maker 游戏资源解包、预览与导出工具。**

RM Studio 提供 AssetStudio 风格的桌面界面，支持 RPG Maker MV、MZ、XP、VX 与 VX Ace。核心解析、解密、索引和导出由 Rust 实现；前端使用 TypeScript 与 React。

## 功能特性

- **五种引擎识别**：支持 MV / MZ 项目目录与 XP / VX / VX Ace 加密归档。
- **MV / MZ 资源解密**：支持 `.rpgmvp`、`.rpgmvm`、`.rpgmvo`、`.png_`、`.m4a_`、`.ogg_` 等扩展名。
- **RGSSAD 归档解包**：支持 XP `.rgssad`、VX `.rgss2a` 与 VX Ace `.rgss3a` 的相应兼容路径。
- **自动密钥检测**：可从加密 PNG、`System.json` 或 `rpg_core.js` 检测密钥，并支持手动密钥与自定义伪头。
- **丰富的资源预览**：图片、音频、视频、字体、文本、JSON、Hex 与资源属性。
- **高效的资源浏览**：目录树、名称与类型筛选、排序、多选和固定行高虚拟滚动。
- **批量导出**：按筛选结果导出，显示任务进度，支持协作式取消与单文件失败隔离。
- **安全导出**：清理危险归档路径，拒绝目录穿越、绝对路径及 Windows 保留名称。
- **按需读取**：Rust 后端使用固定缓冲区导出和分块预览，避免按整个归档大小分配内存。
- **中英双语**：简体中文与 English 界面，语言偏好本地持久化。

## 支持范围

| 引擎 | 输入 | 当前状态 |
| --- | --- | --- |
| RPG Maker MV | 游戏项目目录、加密图片与音频 | 已验证真实未加密项目及 MV 加密格式固定向量 |
| RPG Maker MZ | 游戏项目目录、加密图片与音频 | 已验证真实未加密项目及 MZ 加密格式固定向量 |
| RPG Maker XP | `.rgssad` / RGSSAD v1 | 已验证真实 v1 归档与 XP 源目录 |
| RPG Maker VX | `.rgss2a` | 已验证真实 v1 兼容样本；RGSSAD v2 仍未验证 |
| RPG Maker VX Ace | `.rgss3a` / RGSSAD v3 | 已验证真实 v3 归档 |

## 运行环境

- 64 位 Windows 10 或 Windows 11。
- Microsoft Edge WebView2 Runtime。
- 安装包使用 `downloadBootstrapper` 模式；缺少 WebView2 时会尝试从微软官方服务器下载安装，因此首次安装需要网络连接。

## 安装与使用

1. 获取已发布的 Windows 安装包 `RM-Studio-0.1.0-x64-setup.exe` 或便携包 `RM-Studio-0.1.0-x64-portable.zip`，也可以按照下方说明自行构建安装包。
2. 安装版运行安装程序；便携版解压 ZIP 后运行其中的 `rm-studio-tauri.exe`。
3. 点击 **打开目录** 选择游戏项目，或点击 **打开归档** 选择 RGSSAD 文件。
4. 在左侧筛选并选择资源，在右侧查看 Preview / Dump。
5. 使用 **导出全部（筛选结果）** 选择输出目录并导出资源。

仓库不包含安装包、便携包、真实游戏样本或本地验收报告；这些文件不应提交到 Git。自行构建的 NSIS 安装包位于 `src-tauri/target/release/bundle/nsis/`。

## 本地开发

### 环境要求

- Node.js 20 LTS 或更新版本。
- Rust stable 工具链。
- Windows MSVC C++ 构建工具。
- Tauri v2 所需的 Windows 系统依赖与 WebView2。

### 安装与启动

```powershell
npm install
npm run dev
```

`npm run dev:tauri` 是等价的开发入口。

### 测试与类型检查

```powershell
npm run typecheck
npm run test:rust
npm run test:node
```

测试覆盖 Rust Core、Tauri Commands、任务与取消、路径安全、契约映射和 React 静态组件。真实游戏样本不随仓库分发。

### 构建

```powershell
# Tauri Release + Windows NSIS 安装包
npm run build

# 仅构建 Release 主程序
npm run build:tauri -- --no-bundle

# 分别构建正式 UI 与诊断页
npm run build:tauri:ui
npm run build:tauri:poc
```

正式发布必须使用 Tauri CLI 构建，不能用直接 `cargo build --release` 替代发布验证。

## 项目结构

```text
rm-studio/
├─ src-tauri/
│  ├─ src/
│  │  ├─ core/              # 引擎识别、索引、解密、导出与路径安全
│  │  ├─ commands.rs        # Tauri Commands 与请求校验
│  │  ├─ events.rs          # 按任务隔离的事件桥接
│  │  └─ state.rs           # 后台任务与分块数据会话
│  ├─ examples/             # 参数化诊断与性能测量工具
│  ├─ tests/                # Rust 集成测试
│  └─ tauri.conf.json       # 应用、窗口、NSIS 与 WebView2 配置
├─ src/
│  ├─ renderer/             # React 界面与样式
│  └─ shared/               # 共享类型、契约映射与不可变固定向量
├─ scripts/                 # Windows 安装与 WebView2 验收脚本
├─ tests/                   # Tauri 契约与 React 组件测试
└─ tauri-poc/               # 独立的 Rust/Tauri 诊断页
```

## 已知限制

- 媒体数据按 1 MiB 分块传输，但前端最终构造完整 Blob；这不是流式播放，大媒体仍会占用相应内存。
- 数据预览最多加载 16 MiB，部分 Hex 预览只读取 8 KiB；预览截断不会影响完整导出。
- `.rvdata2` 等 Ruby Marshal 数据当前主要提供 Hex / 属性视图，不包含完整的 Marshal 对象查看器。
- 尚未提供地图 JSON 与 Tileset 的组合渲染。

## 贡献

欢迎提交 Issue 和 Pull Request。

- 报告解析问题时，请提供引擎版本、文件格式、最小复现步骤和错误信息。
- 不要上传无权分发的商业游戏或素材；优先使用自行创建的最小样本。
- 修改前端契约时，请同步更新共享适配层与相关测试。

## 合规与素材版权

本工具仅供学习研究、素材版权自查、互操作性分析与个人游戏数据恢复使用。

- 解密或导出的素材版权归原素材作者及其他权利人所有。
- 未经明确授权，不得重新分发、出售或将相关素材用于违反其原始许可证的用途。
- RPG Maker、MV、MZ、XP、VX、VX Ace 等名称及相关商标归各自权利人所有；本项目与这些权利人没有隶属或背书关系。
- 本仓库不包含第三方商业游戏资源。用于本地验收的真实样本不得提交到仓库或发布包。

## 开源许可证

RM Studio 的原创源代码以 **MIT License** 发布，完整条款见 [LICENSE](./LICENSE)。

## 参考项目与致谢

本项目在格式研究、算法交叉核对和界面设计过程中参考了以下开源项目：

| 项目 |
| --- |
| [Petschko/RPG-Maker-MV-Decrypter](https://github.com/Petschko/RPG-Maker-MV-Decrypter) |
| [uuksu/RPGMakerDecrypter](https://github.com/uuksu/RPGMakerDecrypter) |
| [mkxp-z/mkxp-z](https://github.com/mkxp-z/mkxp-z) |
| [Perfare/AssetStudio](https://github.com/Perfare/AssetStudio) |

同时感谢 [Tauri](https://tauri.app/)、[Rust](https://www.rust-lang.org/)、[React](https://react.dev/)、[Vite](https://vite.dev/) 及其生态中的开源维护者。
