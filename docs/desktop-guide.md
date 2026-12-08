# PulseTrace

本地 Windows 活动统计工具 / Local Windows activity monitor

## 简体中文

运行完整便携包中的 PulseTrace.exe，或使用 EXE 安装包。首次启动暂停统计，在设置中选择“跟随系统 / 简体中文 / English”。关闭窗口默认进入托盘，完全退出会保存数据并停止核心。

网速在 Dashboard 和 Network 页面显示。任务栏网速组件已移除，关闭到托盘和后台监测仍可正常使用。

新安装默认 D:\Program Files (x86)\PulseTrace，data 固定在安装目录内。D 不可用会给出替代位置。安装时一次授权独立后台网络采集组件，主界面保持普通权限；显式选择当前用户安装则不包含该组件，协议／进程采集可能受 Windows 权限限制。不修改整个 Program Files 的 ACL。组件说明见 `docs/network-collector.md`。

升级保留原安装位置和设置。旧版独立数据目录通过安装器安全迁移，一致性备份、原目录保留；目标已有数据时不会覆盖或合并。普通卸载保留 data，重新安装会继续读取历史。

日期选择先编辑草稿，确认后查询；分钟精度、本地时间与 UTC 转换。仅保存聚合统计，不记录输入内容或鼠标轨迹，敏感操作前请暂停。

设置按常规、监测、校园网、云备份、数据、更新及关于分类，提供 Deep Ocean、Pearl Mist 和跟随系统主题。使用统计分开显示前台停留与有效活跃，默认空闲阈值 120 秒，可排除应用、调整保留期及导出 CSV。阅读或视频可能被判断为空闲，不记录窗口标题、文档或 URL。网络页显示各软件上传／下载排行，来源需显式启用，同 EXE 多进程合并。键位排名默认收起，展开状态随刷新保留；热力图默认对数，保留已保存的线性偏好。

v0.7.0 新增默认关闭的坚果云 WebDAV 加密备份。使用第三方应用密码与独立恢复口令；从云端下载校验、明确确认后，于下次启动且数据库未打开时恢复。详见云备份文档 `docs/cloud-backup.md`。

校园网监控默认关闭。配置门户与允许登录域名后，在独立 WebView2 窗口完成登录；自动识别结果需在设置页确认，无法识别时可点击网页字段手动映射。门户真实值、本地估算费用和未知状态分开显示；详见 [校园网说明](campus-portal.md)。

v0.8.0 新增默认关闭的音乐统计，可在“设置 → 监测 → 音乐”启用 QQ 音乐 / 网易云，并开启主监测。提供检测播放时长、有效次数、排行、趋势和 CSV，详见 [音乐说明](music.md)。

v0.9.0 增加十指负载、活动节律、BGM Buff 和脉冲模式。从 v0.8.0 升级沿用 SQLite schema 9，无需迁移。较旧数据库在迁移前自动备份。保存失败时会保留待写入聚合并重试，降级前需准备兼容的备份。详见 [恢复说明](persistence-recovery.md)。

更新支持 GitHub/Gitee。尚未配置可信发布签名，下载核对 SHA-256 后只提供手动安装，不自动执行 EXE。IPv4/IPv6 为真实物理接口观测，仍带未完成独立抓包对照的质量标识，不等于校园网账单。

## English

Run PulseTrace.exe from the complete portable ZIP, or use the EXE installer. Monitoring starts paused. Choose System default, 简体中文, or English in Settings. Closing the window normally hides it to the tray; Exit saves data and stops the core.

Network speed is displayed on Dashboard and Network. The taskbar speed widget has been removed; close-to-tray and background monitoring remain available.

New installations default to D:\Program Files (x86)\PulseTrace. All data stays in its data subfolder. If D is unavailable, an alternative is suggested. Permission checks occur before copying; explicitly elevate the installer if required, or choose another location. The running app does not require administrator rights and the parent Program Files ACL is not changed.

Upgrades keep the existing location and preferences. The installer can copy legacy external data using consistent SQLite backups while preserving the source. An occupied destination is never silently overwritten or merged. Uninstall keeps data; reinstall reads the retained history.

The calendar edits a draft and commits on confirmation, with minute precision and local/UTC conversion. Only aggregate statistics are saved. Input text and mouse trails are not recorded; pause before sensitive activity.

Settings has General, Monitoring, Campus, Cloud backup, Data, Updates and About categories, with Deep Ocean, Pearl Mist and System themes. App Usage separates foreground dwell from input-idle activity (120 seconds by default), with exclusions, retention and CSV export. Reading or video may appear idle. No titles, documents or URLs are recorded. Network shows software upload/download rankings with explicitly enabled sources; processes sharing an EXE are combined. Installation authorizes a separate network collector once while the main window keeps normal user permissions. Current-user installation omits the component and Windows may deny protocol/process capture. Keyboard rankings collapse by default and preserve their state; the heatmap defaults to logarithmic while preserving a saved linear preference.

v0.7.0 adds opt-in encrypted Jianguoyun WebDAV backup using a third-party app password and a separate recovery passphrase. Restore verifies first, requires confirmation, and runs before opening SQLite on the next startup. See `docs/cloud-backup.md`.

Campus monitoring is disabled by default. After configuring the portal and allowed sign-in origins, complete sign-in in an isolated WebView2 window. Recognition proposals require confirmation, and fields can be selected manually. Portal values, local estimates and unknown states remain separate; see [campus portal details](campus-portal.md).

v0.8.0 adds opt-in QQ Music / NetEase playback statistics under Settings → Monitoring → Music. Enable the main capture switch too. Detected playback, qualified plays, rankings, trends and CSV are available; see [music limits](music.md).

v0.9.0 adds ten-finger load, activity rhythms, BGM Buff and Zen Pulse. Upgrading from v0.8.0 retains SQLite schema 9 without migration. Older databases are backed up before migration. Failed saves retain pending aggregates for retry. Downgrades require a compatible backup. See the [recovery notes](persistence-recovery.md).

GitHub/Gitee update sources are supported. A trusted publisher signature is not configured, so hash-checked downloads require manual installation and never run automatically. IPv4/IPv6 values remain physical-interface observations with explicit quality limitations, not a billing total.

Microsoft Evergreen WebView2 Runtime is required / 需要系统 WebView2 Runtime:
https://developer.microsoft.com/microsoft-edge/webview2/

验证、迁移与限制 / Validation, migration and limitations: docs/release-notes.md · docs/app-usage.md
