# Nihongo Path · 第二阶段：Tauri v2 纯离线原生 iOS App 指南

本项目（`D:\Develop_Sofware\nihongo-path-mobile`）已升级为 **Tauri v2 纯离线原生架构**：
- **`crates/nihongo-core`**：纯离线跨平台 Rust 核心库，通过 `include_str!` 将 780KB 全套 N5–N1 课程、五十音、活用变形、声调词典与分级阅读内嵌进二进制中；首次在 iPhone 启动自动在系统沙盒创建 SQLite 数据库，**飞行模式/地铁断网 100% 可用**。
- **`src-tauri/`**：Tauri v2 原生宿主工程（支持编译为 iOS `aarch64-apple-ios` 静态库打包 `.ipa`，也可在 Windows 本地直接编译为 430×900 竖屏原生离线模拟器窗口）。
- **`web/`**：自适应双通道前端——检测到 Tauri 原生环境时自动走 `nihongo_rpc` 零网络 IPC 调用；浏览器打开时自动走局域网 HTTP。

---

## 一、在 Windows 本地直接运行「纯离线原生版」预览器
无需连接任何服务端，直接双击根目录下的：
- **`启动离线原生App窗口（本地预览）.cmd`**
即可打开 `nihongo-path-tauri.exe` 竖屏原生窗口（430×900），体验与 iPhone 真机完全一致的内嵌 SQLite 纯离线运行模式！

---

## 二、免费编译并安装 `.ipa` 到 iPhone 真机（无需 Mac、无需 $99 开发者年费）

由于苹果限制 iOS ARM64 原生应用只能通过 macOS Xcode 编译，项目已内置全自动云端打包配置 [`.github/workflows/build-ios-ipa.yml`](./.github/workflows/build-ios-ipa.yml)：

### 第 1 步：推送到你的 GitHub 仓库（私有仓库同样支持）
在 `D:\Develop_Sofware\nihongo-path-mobile` 打开终端执行：
```powershell
git init
git add .
git commit -m "feat: Nihongo Path Tauri v2 offline iOS app"
git branch -M main
git remote add origin https://github.com/<你的用户名>/nihongo-path-ios.git
git push -u origin main
```

### 第 2 步：下载云端编译好的 `.ipa`
1. 打开 GitHub 仓库顶部的 **Actions** 标签页，会看到 `Build iOS Offline IPA (Tauri v2)` 自动在 `macos-15` 云端编译（约 4–6 分钟）。
2. 编译完成后，点进该次运行底部的 **Artifacts**，下载解压得到 **`NihongoPath-iOS-Offline.ipa`**。

### 第 3 步：用 Sideloadly 或 SideStore 装入 iPhone（免费 Apple ID 即可）
1. 在 Windows 电脑安装免费签名工具 **Sideloadly**（官网 `sideloadly.io`，需装非商店版 iTunes + iCloud 驱动），用数据线连接 iPhone。
2. 将 `NihongoPath-iOS-Offline.ipa` 拖入 Sideloadly，输入你自己的普通免费 Apple ID 点 `Start` 签名安装（约 30 秒）。
3. 首次安装后，在 iPhone 打开 **设置 → 通用 → VPN 与设备管理**，信任你的 Apple ID 证书；若 iOS 16+ 提示需开启开发者模式，在 **设置 → 隐私与安全性 → 开发者模式** 打开即可。
   - *注：若希望每 7 天手机自动在 Wi-Fi 下续签而无需连电脑，可在 iPhone 安装 **SideStore** 后导入该 `.ipa`。*

---

## 三、地铁离线刷题后，如何与电脑桌面版同步？
1. 在家打开电脑上的服务（双击 `启动移动端服务（扫码连手机）.cmd`）。
2. 打开 iPhone 上的 **NihongoPath App → 底部「我的」标签**。
3. 在 Wi-Fi 地址栏确认电脑局域网地址（如 `http://192.168.227.157:3081`），点击 **「一键与 Windows 桌面版双向合并进度」**，手机端离线刷的所有 FSRS 记忆卡与答题流水即刻与电脑桌面端双向无损对齐！
