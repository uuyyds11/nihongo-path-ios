# Nihongo Path · iOS 移动端（PWA 独立版）

本项目独立存放于 `D:\Develop_Sofware\nihongo-path-mobile`，与桌面端 Windows 版（`D:\Develop_Sofware\nihongo-path`）完全分离、互不冲突。

## 双版本对比与分工

| 维度 | Windows 桌面版 | iOS 移动版（本目录） |
| :--- | :--- | :--- |
| **存放路径** | `D:\Develop_Sofware\nihongo-path` | `D:\Develop_Sofware\nihongo-path-mobile` |
| **监听地址** | `127.0.0.1:3080`（仅本机访问） | `0.0.0.0:3081`（支持同 Wi-Fi / Tailscale 手机直连） |
| **数据存储** | `data/nihongo_path.db` | `data/nihongo_path_mobile.db`（支持一键与桌面版双向合并） |
| **界面形态** | 284px 侧边栏 + 宽屏三栏沉浸阅读 + `Ctrl+K` 键盘流 | iPhone 底部 5-Tab 栏 + 底部上滑抽屉查词 + 安全区刘海屏适配 |
| **输入法策略** | 默认开启罗马音自动转平假名 | 触屏设备默认优先使用 iOS 原生日语九宫格/假名键盘（防页面缩放） |
| **离线与省流** | 本地直读 | 内置 `sw.js` Service Worker，播过的 MP3 与页面自动本地缓存 |

## iPhone 快速上手三步曲
1. 在电脑上双击 **[启动移动端服务（扫码连手机）.cmd](./启动移动端服务（扫码连手机）.cmd)**，浏览器会自动弹出二维码页（`http://127.0.0.1:3081/me`）。
2. 确保 iPhone 与电脑连在**同一个 Wi-Fi**（若出门在外，可在电脑和 iPhone 安装免费的 **Tailscale** 组网），用 **iPhone 相机扫码**在 Safari 中打开。
   - *注：若首次同 Wi-Fi 扫不开，请在 Windows 防火墙弹窗中勾选允许 `nihongo-path-mobile-server.exe` 通过专用网络。*
3. 在 iPhone Safari 底部点击 **「分享」图标 →「添加到主屏幕」**，即可在 iPhone 桌面生成专属红色「日」字 App 图标，点开即为无地址栏的全屏原生级体验！

## 与电脑桌面版同步进度
无论你在手机上刷了题还是在电脑桌面版学了新课，只需点击手机端顶部导航栏的 **🔄 同步图标**（或「我的」页中的「一键与 Windows 桌面版双向同步进度」），服务端会自动基于 SQLite 增量合并两端的 FSRS 记忆卡片、掌握度、五十音进度与阅读生词本。
