<p align="center">
  <img src="web/desktop/assets/app-icon.png" width="48" height="48" alt="InputFlux">
</p>

# InputFlux

A lightweight, local-first keyboard, mouse, app usage, and network activity monitor for Windows (formerly PulseTrace).

[Download v1.1.1 (GitHub)](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v1.1.1) · [Gitee Mirror](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v1.1.1) · [User Guide](docs/desktop-guide.md) · [简体中文](README.md)

## Key Features

- **Keymaps & Activity Rhythm** · ANSI 104 / TKL keyboard heatmaps, ten-finger load and switch wear estimates, mouse button & scroll mileage stats, plus a 7×24 rhythm matrix and yearly activity wall.
- **App Usage & Network Observation** · Foreground dwell and active time tracking, IPv4 / IPv6 and interface traffic trends, monthly usage calendar, and CSV export.
- **Local-First & Privacy-Focused** · Starts paused on first launch and counts only events, durations, and bytes; input text, window titles, and mouse coordinates are never recorded, and all data stays in local SQLite.
- **Lightweight Rust Core** · Built with Rust, Win32 Raw Input, and WebView2, idling in the tray at ~8–10 MiB private memory (see [Performance](docs/performance.md)).
- **Opt-In Extensions** · SMTC music tracking (QQ Music / NetEase), campus portal monitoring, and encrypted WebDAV backup are off by default and stay hidden until enabled.

## Screenshots

| Dark Dashboard | Keyboard Heatmap |
| --- | --- |
| ![Dark Dashboard](docs/screenshots/dashboard.png) | ![Keyboard Heatmap](docs/screenshots/keyboard.png) |
| **Activity Rhythm & Yearly Wall** | **Zen Pulse** |
| ![Activity Rhythm & Yearly Wall](docs/screenshots/activity-history.png) | ![Zen Pulse](docs/screenshots/zen-pulse.png) |

## Installation & Docs

Requires **Windows 10/11 x64** and Microsoft Edge WebView2 Evergreen Runtime:

- **Installer**: run `InputFlux-Setup-v1.1.1-x64.exe`; data is stored in `data/` and upgrades automatically migrate legacy PulseTrace data, collector services, and startup entries.
- **Portable**: extract `InputFlux-v1.1.1-x64.zip` completely and run `InputFlux.exe`.

[v1.1.1 Release Notes](docs/releases/v1.1.1.md) · [User Guide](docs/desktop-guide.md) · [Performance](docs/performance.md) · [Build from Source](docs/build.md) · [Measurement Limits](docs/traffic-rankings.md)

## License

Released under the [MIT License](LICENSE). Third-party notices are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Code and documentation were developed with the assistance of OpenAI Codex and verified through local builds and testing.
