<p align="center">
  <img src="web/desktop/assets/app-icon.png" width="48" height="48" alt="InputFlux">
</p>

# InputFlux

面向 Windows 的轻量本地键鼠、应用与网络活动统计工具（原 PulseTrace）。

[下载 v1.1.2 (GitHub)](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v1.1.2) · [Gitee 镜像](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v1.1.2) · [使用说明](docs/desktop-guide.md) · [English](README_EN.md)

## 核心特点

- **键鼠热力图与节律** · ANSI 104／TKL 物理键盘热力图、十指负载与按键寿命估算、鼠标按键分布与滚轮里程，以及 7×24 昼夜节律与年度活动墙。
- **应用与网络观测** · 前台停留与有效活跃时长统计、IPv4／IPv6 与网卡双向流量趋势、月度流量日历与 CSV 导出。
- **本地优先与隐私克制** · 首次启动默认暂停，仅统计次数、时长与流量字节；不记录输入文本、窗口标题或鼠标轨迹，所有数据保留在本地 SQLite。
- **纯 Rust 轻量常驻** · 基于 Rust + Win32 Raw Input + WebView2 构建，后台托盘常驻约 8–10 MiB 私有内存（详见 [性能实测](docs/performance.md)）。
- **按需开启扩展** · SMTC 音乐统计（QQ 音乐／网易云）、校园网余额监控与加密 WebDAV 云备份默认全部关闭，未开启时不占界面空间。

## 界面预览

| 深色总览 | 键盘热力图 |
| --- | --- |
| ![深色总览](docs/screenshots/dashboard.png) | ![键盘热力图](docs/screenshots/keyboard.png) |
| **昼夜节律与年度活动墙** | **脉冲模式** |
| ![昼夜节律与年度活动墙](docs/screenshots/activity-history.png) | ![脉冲模式](docs/screenshots/zen-pulse.png) |

## 安装与文档

适用于 **Windows 10/11 x64**（需系统自带或安装 Microsoft Edge WebView2 Evergreen Runtime）：

- **安装版**：运行 `InputFlux-Setup-v1.1.2-x64.exe`；数据保存在安装目录 `data/`，升级时自动迁移旧版 PulseTrace 的数据、采集服务与自启项。
- **便携版**：完整解压 `InputFlux-v1.1.2-x64.zip` 后运行 `InputFlux.exe` 即可。

[v1.1.2 更新日志](docs/releases/v1.1.2.md) · [使用说明](docs/desktop-guide.md) · [性能实测](docs/performance.md) · [源码构建](docs/build.md) · [统计边界](docs/traffic-rankings.md)

## 开源协议

本项目基于 [MIT License](LICENSE) 开源，第三方组件许可见 [第三方声明](THIRD-PARTY-NOTICES.md)。开发过程中使用了 OpenAI Codex 辅助编写代码与文档，所有功能均经过本地构建与实测验证。
