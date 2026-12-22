# InputFlux（原 PulseTrace）开发状态

## InputFlux v1.1.4 纯 Cargo 发版与双源发布（2026-12-22）

- 将单一版本源 `rust/inputflux-core/Cargo.toml`（及 `Cargo.lock`、`InputFlux.manifest`）升至 `1.1.4`，新增双语发布说明 `docs/releases/v1.1.4.md`，同步更新 `README.md` 与 `README_EN.md`。
- 通过纯 Cargo 流水线 `tools/build.ps1 -Toolchain PortableLLVM -Configuration Release` 完整构建 `InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe`（PE 版本 `1.1.4`），通过 `cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、24 项 Rust 单元测试、全部 22 项 Node 测试、7 档图标校验与纯净 PATH 便携版启动冒烟检查。
- 打包生成 `InputFlux-v1.1.4-x64.zip`、`InputFlux-Setup-v1.1.4-x64.exe`、旧版自动更新兼容副本 `PulseTrace-Setup-v1.1.4-x64.exe` 及 `.sha256` 与 `SHA256SUMS.txt`，创建并推送 Tag `v1.1.4` 发布至 GitHub 与 Gitee。

## 彻底移除遗留 C++、FFI 与 CMake 外壳，切换纯 Cargo 工程（2026-12-22）

- **资源与版本源迁入 Rust**：将 Windows 资源文件迁至 `rust/inputflux-core/resources/`（`InputFlux.rc`、`InputFlux.manifest`、`resource.h`），并将 `rust/inputflux-core/Cargo.toml`（同步更新 `Cargo.lock`）的 `version = "1.1.3"` 确立为唯一版本源；`build.rs` 直接读取 `CARGO_PKG_VERSION` 并移除 `staticlib` 产物类型。
- **彻底删除 C++ 与 CMake 遗留层**：删除 `src/`（42 文件）、`include/`（33 文件）、`cmake/`、`CMakeLists.txt`、`.clang-format`、`rust/inputflux-core/src/ffi.rs`（1,588 行）、94 个旧 C++ 测试与参照文件（`tests/*.cpp`、`tests/reference/`），以及过期脚本（`bootstrap-music.ps1`、`install.ps1`、`publish-release.ps1`、`generate-icons.ps1`、`test-installer*.ps1`、`test-legacy-layout.ps1`）与旧图标 `assets/PulseTrace.ico`；将安装脚本重命名为 `installer/InputFlux.iss`。
- **Rust 死代码清理与 NDIS 采集修复**：移除 `ffi.rs` 暴露出的全部 FFI 专用胶水函数与 `models::Model`，同时将 `core_service.rs` 中的 `WorkerAdapter.ndis` 切换为 `collector_client::Ndis`（恢复非管理员模式通过 `InputFluxCollector` 服务采集 NDIS 流量），并在 `desktop_security.rs` 补充安装目录安全校验单元测试。
- **纯 Cargo 构建与测试流水线**：重写 `tools/build.ps1` 为纯 Cargo 构建与测试脚本（自动执行 `generate-locales.cjs`、`cargo build`、产物整理、`cargo test` 与全部 22 项 `tests/*.cjs`），同步更新 `tools/bootstrap-deps.ps1`、`tools/package.ps1`、`tools/build-installer.ps1`、`tools/publish-dual.ps1`、`tools/prepare-release.ps1`、`tools/test-package.ps1`、`THIRD-PARTY-NOTICES.md`、`docs/build.md` 与 `tests/readme_docs_tests.cjs`。

## InputFlux v1.1.3 全窗口实时亚克力模糊双源发布（2026-12-10）

- 同步 `113e992` 全窗口实时模糊调整：毛玻璃主题下将 Win11 原生亚克力实时模糊扩展至顶部原生标题栏（`DWMWA_COLOR_NONE`）与主工作区／卡片半透明层，微调次级文字对比度；非毛玻璃模式及系统关闭透明时仍自动回退实色。
- 将 `cmake/version.cmake` 升至 `1.1.3`，新增双语发布说明 `docs/releases/v1.1.3.md`，同步更新 `README.md` 与 `README_EN.md`。
- 重建 Portable LLVM x64 Release（`InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe`、`desktop_assets`，PE 版本 `1.1.3`），通过 README 283 项校验、`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、相关 CTest 与纯净 PATH 便携版冒烟启动，生成并发布全部 7 份产物至 GitHub 与 Gitee。

## InputFlux v1.1.2 修复覆盖升级目录校验并双源发布（2026-12-10）

- 修复 `desktop_security.rs` 中 `check_install_path` 与 `set_install_permissions` 仅识别 `PulseTrace.exe` 导致覆盖升级已安装 `InputFlux.exe` 目录时误报不可写的问题。
- 将 `cmake/version.cmake` 升至 `1.1.2`，新增双语发布说明 `docs/releases/v1.1.2.md`，更新 `README.md` 与 `README_EN.md`，重建 Portable LLVM x64 Release（PE 版本 `1.1.2`）并通过 `generate-locales.cjs`、README 283 项校验、`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、7 项 CTest 与纯净 PATH 便携版冒烟启动，生成并发布全部 7 份产物至 GitHub 与 Gitee。

## InputFlux v1.1.1 README 重写与全站视觉统一双源发布（2026-12-10）

- 去 AI 化重写 `README.md` 与 `README_EN.md`（精简为首屏图标与定位、核心特点、界面预览、安装与文档、开源协议），同步更新 `tests/readme_docs_tests.cjs` 校验规则。
- 将 `cmake/version.cmake` 升至 `1.1.1`，新增双语发布说明 `docs/releases/v1.1.1.md`（涵盖 `578d2c4` 全站视觉打磨与文档更新）。
- 重建 Portable LLVM x64 Release（`InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe`、`desktop_assets`，PE 版本 `1.1.1`），通过 `generate-locales.cjs`、README 校验、`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、7 项 CTest 与纯净 PATH 便携版冒烟启动，生成 `InputFlux-v1.1.1-x64.zip`、`InputFlux-Setup-v1.1.1-x64.exe`、`PulseTrace-Setup-v1.1.1-x64.exe` 及校验文件并发布至 GitHub 与 Gitee。

## InputFlux v1.1.0 发版准备与双源发布（2026-12-10）

- 将单一版本源 `cmake/version.cmake` 升至 `1.1.0`，新增中英双语发布说明 `docs/releases/v1.1.0.md`，同步更新 `README.md` 与 `README_EN.md` 的版本链接与发版摘要。
- 完整重建 Portable LLVM x64 Release（`InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe` 与 `desktop_assets`，PE 版本号 `1.1.0`），通过 `generate-locales.cjs`、README 301 项校验、`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、7 项核心／前端／双语／自启 CTest 及纯净 PATH 便携版冒烟启动。
- 生成 `InputFlux-v1.1.0-x64.zip`、`InputFlux-Setup-v1.1.0-x64.exe`、旧版自动更新兼容副本 `PulseTrace-Setup-v1.1.0-x64.exe` 及对应 `.sha256` 与 `SHA256SUMS.txt`，创建并推送 Tag `v1.1.0` 发布至 GitHub 与 Gitee。

## 总览页去 AI 化、校园网关闭彻底隐藏与更新说明 Markdown 精简渲染（2026-12-10）

- **总览页与材质优化**（`style.css`、`immersive.css`、`product.css`、`activity-history.css`、`dashboard.js`、`range-controls.js`）：
  - 拆掉总览页 `3×2` 独立 KPI 卡片墙，重构为上下发丝线分隔的紧凑指标带；移除标题装饰 SVG 图标、监测时长占位大时钟与 `.period-change` 药丸胶囊框，改为纯文本同比；优化 `sparkline` 为柔和面积微渐变折线（去除密布圆点）并适度加宽柱状图。
  - 自定义起止日期与统计粒度修改后改为即时刷新，弱化筛选栏边框与「查询」按钮视觉权重。
  - 收紧亚克力毛玻璃范围：仅左侧导航栏保持半透明毛玻璃，右侧主工作区采用稳重实色底面以提升对比度与原生工具感。
- **校园网关闭时彻底隐藏**（`campus-view.js`、`campus.css`、`ui-validation.js`）：
  - 设置页继续保留「启用校园网」开关（默认关闭）；关闭状态下总览页与网络页的 `.campus-overview` 直接设为 `hidden` 并清空占位提示，不再显示未启用横幅，打开开关后即刻呈现；同步在 `validateCampusOverview` 补齐显隐校验。
- **更新弹窗 Markdown 安全渲染与内容精简**（`update-notice.js`、`update-view.js`、`product.css`）：
  - 新增纯 DOM 安全渲染器 `renderReleaseNotes`（不使用 `innerHTML`，支持标题、列表、加粗与行内代码），在弹窗与设置页更新说明中按当前界面语言自动过滤双语重复条目，并隐藏「安装与升级 / 验证与限制 / 校验和」等技术噪音段落，仅保留核心更新要点。
- **验证**：6 个修改的 JS 文件通过 `node --check`；`renderReleaseNotes` 通过真实 `v1.0.2.md` 中英双语过滤与 `<script>` 转义校验；`desktop_assets` 重建及 `navigation_atomic_replacement`、`frontend_local_asset_loading`、`bilingual_resource_coverage`（3／3）通过。真实 WebView2 交互桌面视觉与弹窗渲染待实机目视确认；本次为普通前端优化提交，未创建新 Tag 或 Release。

## 品牌统一更名为 InputFlux、更换新图标及旧版迁移逻辑（2026-12-10）

- **新图标替换**：引入多尺寸透明 Windows 图标 [InputFlux.ico](file:///d:/05_Codex/PulseTrace/assets/InputFlux.ico) 与前端透明 PNG [app-icon.png](file:///d:/05_Codex/PulseTrace/web/desktop/assets/app-icon.png)，同步更新 `src/desktop/PulseTrace.rc`、`rust/inputflux-core/build.rs`、`installer/PulseTrace.iss`、`web/desktop/index.html` 与总览 PNG 分享卡（`summary-card.js`）。
- **彻底重命名与 Cargo／构建链路切换**：将 Cargo crate 与目录迁至 `rust/inputflux-core`（`inputflux-core`，同步更新 `Cargo.lock` 保持 `--locked --offline` 离线构建），三个产品二进制更名为 `InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe`，安装包与便携包产物名更新为 `InputFlux-Setup-v<ver>-x64.exe`、`InputFlux-v<ver>-x64.zip`，后台采集服务名更新为 `InputFluxCollector-<id>` 与命名管道 `\\.\pipe\InputFlux.Collector.v1.<id>`。
- **对外 UI、双语与文档更新**：主窗口标题、托盘菜单与悬浮提示、校园网弹窗与通知标题、Windows PE 版本资源（`FileDescription`/`ProductName`/`OriginalFilename`）、WebView2 前端及 992 项双语词条、`README.md`/`README_EN.md` 与 `installer/PulseTrace.iss` 对外展示全部切换为 `InputFlux`。
- **平滑升级与兼容边界**：
  - 保留 GitHub／Gitee 远程仓库 URL 与自动更新源地址不变（待仓库手动改名后再切换）；更新器优先匹配 `InputFlux-Setup-v*` 并兼容回退 `PulseTrace-Setup-v*`，旧安装包清理同时覆盖两种前缀。
  - 保持 SQLite schema 9、`data/` 布局、`PTDAV001` 云备份格式、DPAPI 凭据及 Inno Setup `AppId`（`{A9F4B181-98CE-426B-AE31-7112540CB549}`）不变。
  - 在 `installer/PulseTrace.iss`、`collector_install.rs`、`desktop_maintenance.rs`、`desktop_startup.rs` 中加入完整旧版迁移：升级时优雅关闭运行中的旧版 `PulseTrace.exe`、停止并删除旧 `PulseTraceCollector-<id>` 服务与目录、自动检测并导入旧版 `PulseTrace\data`、清理旧 `PulseTrace` Run 注册表项与 `PulseTrace-<sid>` 计划任务并切换为 `InputFlux` 项、清理旧 EXE 与快捷方式。

## v1.0.3 Win10 毛玻璃兼容改进、主题状态提示与双源发布（2026-12-10）

- 改进 `desktop_caption.rs` 毛玻璃回退：仅在 Win11 22H2+ 原生亚克力成功时扩展全窗口玻璃边距（`-1`）；Win10 / 11 21H2 自动尝试 `ACCENT_ENABLE_ACRYLICBLURBEHIND` 与 `ACCENT_ENABLE_BLURBEHIND` 且不与玻璃边距冲突；不支持或系统关闭透明效果时安全回退为不透明纯色主题并输出 `backdrop_status`。
- 在设置页「主题」下拉框下方新增实时合成状态提示（`web/desktop/settings-view.js`、`product.js`、`style.css` 及双语资源）。
- 将 `cmake/version.cmake` 升至 `1.0.3`，新增双语发布说明 `docs/releases/v1.0.3.md`，同步更新 `README.md` 与 `README_EN.md`，打包生成便携版与安装版并发布至 GitHub 与 Gitee。

## 修复校园网后台定时同步导致进程静默退出（2026-12-10）

- **根因**：`desktop_campus.rs` 的 `portal_wnd_proc` 在 `REFRESH_TIMER`（默认每 5 分钟后台刷新）、锁屏解锁、休眠恢复与关闭校园网窗口时构造了临时 `CampusPortalHost { inner: rc }`；函数返回时临时对象触发 `impl Drop for CampusPortalHost`，在持有 `RefCell::borrow_mut()` 期间调用 `DestroyWindow` 同步重入 `WM_DESTROY`，触发 `RefCell` 二次可变借用 panic，进而跨 Win32 `extern "system"` 回调边界直接中止进程。
- **修复**：
  - 在 `desktop_campus.rs` 拆出不带 `Drop` 的轻量句柄 `CampusPortalHandle`，`portal_wnd_proc` 全量改用 `CampusPortalHandle`；`close()` 先释放 `RefCell` 借用后再调用 `DestroyWindow`，并在 `portal_wnd_proc` 入口增加 `try_borrow_mut()` 重入保护。
  - 在 `desktop_app.rs` 的 `open_campus`、`rescan`、`pick` 调用前先克隆 `CampusPortalHandle` 并释放 `App` 的 `RefCell` 借用；同时注册全局 `std::panic::set_hook`，将任何未预期 panic 写入 `data/logs/desktop.log` 便于排障。
- **验证**：`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings` 零告警，Release 重建及 `rust_core_unit_tests`、`campus_portal_storage`（2／2）通过。本次为普通修复提交，未创建新 Tag 或 Release。

## v1.0.2 发版准备与双源发布（2026-12-09）

- 将 `cmake/version.cmake` 升至 `1.0.2`，新增双语发布说明 `docs/releases/v1.0.2.md`，更新 `README.md` 与 `README_EN.md`。
- 重建 Portable LLVM x64 Release 产物，生成便携版 `PulseTrace-v1.0.2-x64.zip`、安装版 `PulseTrace-Setup-v1.0.2-x64.exe` 及 `.sha256` 与 `SHA256SUMS.txt`，并通过纯净 PATH 便携启动与 README 301 项检查。

## 总览及同类页面吸顶栏、校园网卡片、趋势图表与侧栏对比度优化（2026-12-09）

- **顶部吸顶栏与筛选栏**（`style.css`、`immersive.css`、`product.css`、`range-controls.js`、`index.html`）：提高滚动吸顶栏背景不透明度（深色毛玻璃 `rgba(16,18,22,.86)`、浅色毛玻璃 `rgba(244,246,249,.88)`）与 `backdrop-filter: blur(18px)`，底部增加微弱分割线；将 7 个快捷时间按钮收起为统一单行下拉选择器（`.range-preset-select`），消除「查询」按钮换行；将「查询」设为实心主题色主按钮（`.range-query-btn`），右上角「暂停监测／开始监测」改为次级描边按钮（`#toggle.secondary`）。
- **校园网门户卡片**（`campus-view.js`、`campus.css`，总览与网络页共用）：移除右侧流量明细底部重复的「总可用」汇总行；将图例色块放大为 `10px` 圆形高亮圆点并复用进度条对应分段色值。
- **趋势图表取整与虚线网格**（`dashboard.js`、`product.js`、`app-usage.js`、`music-insights.js`）：统一接入 `niceAxisScale` 与 `formatAxisCount`（如 `0`、`15k`、`30k`、`45k`、`60k`）及低透明度水平虚线网格（`--chart-grid-dash`），覆盖总览、网络、键盘、鼠标、应用使用与音乐趋势图。
- **侧栏对比度**（`style.css`）：提亮未选中导航项与「输入／系统」分组标题文字亮度（`--nav-text`、`--nav-group`），改善暗色与毛玻璃背景下的可读性。
- **验证**：7 个修改后的 JS 文件通过 `node --check`，`desktop_assets` 重建与 `navigation_atomic_replacement`、`frontend_local_asset_loading`、`bilingual_resource_coverage`（3／3）通过；本次为普通提交，未创建新 Tag 或 Release。

## v1.0.1 发版准备与双源发布（2026-12-09）

- 将 `cmake/version.cmake` 升至 `1.0.1`，新增双语发布说明 `docs/releases/v1.0.1.md`，更新 `README.md` 与 `README_EN.md`。
- 重建 Portable LLVM x64 Release 产物，生成便携版 `PulseTrace-v1.0.1-x64.zip`、安装版 `PulseTrace-Setup-v1.0.1-x64.exe` 及 `.sha256` 与 `SHA256SUMS.txt`，并通过纯净 PATH 便携启动与 README 301 项检查。

## 旧安装包清理、流量排行快捷启用与亚克力毛玻璃主题（2026-12-09）

- **旧安装包自动清理**：`update_service.rs` 在启动初始化、检查更新及新安装包下载完成后自动清理 `data/updates/` 下版本号 `<= 当前版本` 的历史 `PulseTrace-Setup-v*-x64.exe` 与残留 `.part` 文件，保留 `last-check.json` 及更新版本安装包；新增原生 Rust 单元测试（现共 **24** 项）。
- **流量使用排行快捷启用**：在网络页流量排行状态栏为「未启用」与「已暂停」状态增加一键启用按钮（Windows 进程 ETW／Mihomo／域名排行／开始监测），点击后同步更新配置与折叠表单复选框并立即刷新，避免被折叠配置隐藏。
- **原生亚克力毛玻璃主题**：`settings.rs`、`desktop_caption.rs`、`desktop_webview.rs` 与 `desktop_app.rs` 新增 `glass`（深色毛玻璃）与 `glass-light`（浅色毛玻璃）主题。通过 `DwmExtendFrameIntoClientArea(-1)`、`DWMWA_CAPTION_COLOR = DWMWA_COLOR_NONE`、`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`（Win10 回退 `SetWindowCompositionAttribute` 亚克力）及 WebView2 透明背景（`alpha=0`），实现顶部原生最小化／最大化（Snap Layout）／关闭按钮与半透明应用主体无缝一体化；系统关闭透明效果或开启高对比度时自动回退至不透明主题。
- **验证**：`node tools/generate-locales.cjs`（988 项双语资源）、`cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings` 零告警、Release 重建及 `rust_core_unit_tests`、`navigation_atomic_replacement`、`frontend_local_asset_loading`、`bilingual_resource_coverage`、`database_config_upgrade_backup`、`rankings_model_database_loopback`（6／6）通过；真实 Windows 11/10 桌面透明合成观感待用户在交互桌面实机确认。本次未创建新 Tag 或 Release。

## v1.0.0 发版准备与封包（2026-12-09）

- 将单一版本源 `cmake/version.cmake` 升至 `1.0.0`，新增双语发布说明 `docs/releases/v1.0.0.md`，并更新 `README.md` 与 `README_EN.md` 的版本链接和技术栈说明。
- 重建 Portable LLVM x64 Release 产物（`PulseTrace.exe`、`PulseTraceMaintenance.exe`、`PulseTraceCollector.exe` 均嵌入 `1.0.0` 版本元数据），生成便携版 `PulseTrace-v1.0.0-x64.zip`、安装版 `PulseTrace-Setup-v1.0.0-x64.exe` 及对应 `.sha256` 与 `SHA256SUMS.txt`。
- 保留透明的验证边界说明：核心与前端／持久化／自启 16 项 CTest（含 23 项 Rust 单元）、README 301 项检查、Clippy 零告警及 `PulseTrace.exe`/`PulseTraceMaintenance.exe` 启动与 WebView2 渲染检查已通过；交互任务栏托盘恢复（`Shell_TrayWnd` 隔离）、管理员 UAC 后台采集服务安装与代码签名验证未在本次非提权无任务栏环境执行。

## 纯 Rust 主入口与全部桌面宿主迁移完成（2026-12-09）

- 完成剩余桌面宿主迁入 Rust：新增 [webview2_abi.rs](file:///d:/05_Codex/PulseTrace/rust/pulsetrace-core/src/webview2_abi.rs)（基于固定 `WebView2.h` 精确 IID 与 vtable）、[desktop_i18n.rs](file:///d:/05_Codex/PulseTrace/rust/pulsetrace-core/src/desktop_i18n.rs)、[desktop_webview.rs](file:///d:/05_Codex/PulseTrace/rust/pulsetrace-core/src/desktop_webview.rs)、[desktop_campus.rs](file:///d:/05_Codex/PulseTrace/rust/pulsetrace-core/src/desktop_campus.rs)、[desktop_app.rs](file:///d:/05_Codex/PulseTrace/rust/pulsetrace-core/src/desktop_app.rs)，以及纯 Rust 二进制入口 `src/bin/pulsetrace.rs`（`#![windows_subsystem = "windows"]`）与 `src/bin/maintenance.rs`。
- `build.rs` 直接读取 `cmake/version.cmake` 作为单一版本源，编译并嵌入 `PulseTrace.rc`（图标资源 101、PerMonitorV2 清单与版本信息），并在 `windows-gnullvm` 上为 `PulseTrace`、`PulseTraceMaintenance`、`PulseTraceCollector` 全部启用 `-static` 静态运行时链接。
- `cmake/rust.cmake` 与 `CMakeLists.txt` 已切换为由 Cargo 直接产出三个产品可执行文件（`PulseTrace.exe`、`PulseTraceMaintenance.exe`、`PulseTraceCollector.exe`），主程序及维护／采集组件均不再编译或链接 C++ 入口。
- `cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings` 零告警通过；Release 构建并验证 `rust_collector_standalone_runtime`、`windows_startup_registry_and_task_definition`、`early_startup_fallback_log`（3／3），实机验证纯 Rust `PulseTrace.exe --core-seconds 2`（DPI 120、图标资源 101 加载、核心启停与刷盘退出码 0）及 `PulseTraceMaintenance.exe --runtime-check`（退出码 0）。
- 完整交互桌面托盘恢复与发版封包／安装生命周期验收待正式发版前在可访问任务栏的交互会话中执行；本次未创建 Tag、Release 或公开安装包。

## 前端视觉去 AI 化与侧栏功能层级整理（2026-12-09）

- 替换原有高饱和深海蓝／紫罗兰配色、16px 大圆角与胶囊按钮，改为克制的原生 Windows 中性石墨／浅纸面色板（深色 `#111214`/`#16181b`/`#1c1e22`，浅色 `#f6f7f8`/`#eff0f2`/`#ffffff`，辅以低噪蓝／青绿双色数据序列与 6–8px 利落圆角），同步调整 Rust `desktop_caption.rs` 原生标题栏色值与启动页背景。
- 侧栏改为分层结构：顶部主视图（总览／历史）、「输入」分组（键盘／鼠标）、「系统」分组（网络／应用／音乐），并将「设置」固定于底部，去除品牌副标与冗余间距，提升信息密度与工具感；双语切换同步更新分组标签，保留既有页面路由与 RPC。
- Release `PulseTrace.exe` 重建完成，`navigation_atomic_replacement`、`frontend_local_asset_loading`、`bilingual_resource_coverage`（3／3）通过。下一步继续完成剩余桌面宿主（WebView2／校园网窗口／主窗口）的 Rust 迁移。

## Rust 桌面工具、自启、标题栏与维护程序迁移（2026-12-09）

- 安装路径校验与 ACL 权限封口（`desktop_security.rs`）、Windows Run 注册表／计划任务自启与早期失败日志（`desktop_startup.rs`）、DWM 标题栏／系统主题／无障碍状态与帧捕获（`desktop_caption.rs`）、以及 `PulseTraceMaintenance` 全部子命令（优雅关闭、Restart Manager 静默、在线备份／导入、自启保留与 WebView2 运行时探测，`desktop_maintenance.rs`）已迁入 Rust；对应 C++ 文件收缩为薄转发层。
- `cargo fmt`、`cargo clippy --all-targets --all-features -- -D warnings`、Release `PulseTrace`／`PulseTraceMaintenance`／`startup_tests` 构建及 `windows_startup_registry_and_task_definition`、`early_startup_fallback_log`（2／2）通过。接下来继续迁移剩余桌面宿主（WebView2／校园网窗口／主窗口）并优化前端视觉与功能层级。

## Rust CoreService 线程与原生回调迁移（2026-12-09）

- `CoreService` 的工作线程、Raw Input 输入线程、互斥锁／条件变量、原子采集门控、`CaptureWindow`、请求队列、异步回复生命周期管理、键鼠输入交接、校园网规则／快照、图标缓存、最终刷盘重试及全部原生采集器编排（网络观测、NDIS、排行／Mihomo、前台应用、SMTC 音乐、Raw Input）已迁入 Rust（`rust/pulsetrace-core/src/core_service.rs`）；`core_worker` 直接调用 Rust `WorkerHost`，不再经 C++ JSON 回调往返。C++ `CoreService` 仅保留不透明句柄与公共薄转发；UI、统计口径、schema 9 和配置格式未变。
- 新增 2 项原生 Rust 单元覆盖启动／重复启动拒绝、启动前输入交接、4 线程并发状态／沉浸／校园网／RPC 读取、锁屏／休眠／准备退出／取消退出门控、幂等停止与未启动队列回调安全释放；原生 Rust 单元现为 **23** 项。`cargo fmt --all -- --check`、默认及 `--all-targets --all-features` Clippy（`-D warnings`）与 README 301 项通过。
- Portable LLVM Release／Debug 已重建桌面程序及核心测试目标，分别通过独立运行时、Rust 单元、核心查询／输入交接对照、音乐／应用持久化、配置迁移、排行榜、故障恢复、云备份、校园网、核心网络与核心统计 CTest **13／13**；未改范围复用有效回归，未重跑全套 56 项。
- 外部环境限制：当前命令会话无法访问 `Shell_TrayWnd`（`FindWindowW == 0`），两配置下的 `desktop_webview2_lifecycle` 实际完成了 WebView2 本地加载、JSON 桥接 ping、Zen Pulse 最小化停帧、PNG 截图和核心停止刷盘，仅在托盘恢复检查（`Tray recovery unavailable`）处因环境隔离失败；完整桌面托盘恢复需在可访问任务栏的交互会话复测。下一步继续迁移 `src/desktop/` 原生桌面层，没有新 Tag、Release 或公开安装包。

## Rust Raw Input 消息泵迁移（2026-12-09）

- Windows 鼠标／键盘注册、隐藏窗口、消息泵、WTS 通知、设置／时间／电源变化、设备移除、周期校验和诊断已迁入 Rust；C++ 仅保留公共 API 与同步回调。沿用 INPUTSINK／DEVNOTIFY、不使用钩子或 NOLEGACY，热路径不引入分配、锁或 I/O，原始栈缓冲处理后逐字节清零。UI、统计口径和数据格式保持。
- 窗口回调借用独立 Rc 数据，计数修改不跨 Windows／外部回调，销毁窗口期间仍可安全重入；鼠标状态所有者保留至消息泵清理后。Rust／C++ 两侧校验诊断结构尺寸与偏移。新增两项原生单元覆盖合成报文、暂停、时钟回绕、扫描码、截断、重入、重置和刷盘；锁屏／休眠消息为合成测试，未实际锁定或挂起用户会话。
- Portable LLVM Release／Debug 已重建实际桌面及相关目标，分别验证 Rust 单元、独立运行时、输入交接、核心统计、报文／暂停、故障恢复与 WebView2 生命周期 **7／7**；原生 Rust 单元现为 **21** 项。Debug 核心统计首次因异步启动超出固定 1.5 秒等待而失败，单独复跑通过；将该测试独立修正为至多 5 秒后，两配置重建并复跑均通过。没有重跑全套 56 项。
- Release 普通权限控制台探测完成短时注册、消息循环及退出，读取／消息错误为零，私有聚合报告只保存在忽略目录。fmt、全部 features／targets Clippy（`-D warnings`）与 README 301 项通过；既有大样本算法结果复用，未宣称真实硬件全量输入精度。继续核心服务和桌面迁移，没有新 Tag、Release 或公开安装包。

## Rust 键鼠状态所有权迁移（2026-12-09）

- 分钟缓冲、设备配对／按住状态、生命周期计数和诊断改由 Rust 分配／克隆／释放，继续使用已验证的聚合算法。C++ 类保留值拷贝和移动适配，消费路径直接进入 Rust，不增加分配、锁、队列或 I/O；为后续 Raw Input Rust 消息泵提供稳定的不透明所有者。
- C++ 键盘内部读取改为只读 span，避免复制整段分钟缓冲；键鼠读视图只借用至下一次修改／销毁，所有调用仍限同一输入线程或停止后。新视图尺寸与字段偏移在 Rust／C++ 两侧编译校验，UI、计数口径、schema 及导出格式未变。
- Portable LLVM Release／Debug 构建相关目标及实际桌面程序，分别通过 Rust 单元、300 万鼠标样本、原 1,313,633 项算法字段对照／值拷贝、1,229 项输入交接对照、核心统计、报文／暂停、故障恢复和 WebView2 生命周期 CTest **8／8**。fmt、全部 features／targets Clippy（`-D warnings`）及 README 301 项通过；其余未改行为复用有效结果，未重新运行全套 56 项。
- 本批只处理状态所有权，Raw Input 的 Windows 注册／消息泵和核心原生适配仍在 C++，下一步继续迁移；没有新 Tag、Release 或公开安装包。

## Rust 更新任务编排迁移（2026-12-09）

- 更新状态、工作线程、GitHub／Gitee 并行查询、版本／来源选择、Atom 只读回退、检查时间、下载重试、流式写盘、临时文件清理、取消／析构等待及安装前再次校验已迁入 Rust。默认服务直接使用 Rust HTTP／校验；仅注入传输保留 C++ 同步回调，支持原有双源并发和即时取消，退出先通知再等待所有回调结束。UI、开关、元数据字段和自动安装门槛保持。
- 原更新用例扩展至 **67** 项，加入超限注入流、两个真实后台源线程同时阻塞期间的四线程状态读取，以及析构取消／等待两线程退出；临时文件和合成安装包仅保存在忽略的数据目录，不执行。既有手动安装、摘要破坏、来源失败、匹配回退、配额、Atom、取消与重复操作回归继续通过。
- Portable LLVM Release／Debug 构建全部更新目标及桌面程序，相关传输／文件／Atom／更新、独立运行时、原生 WebView2 生命周期 CTest 各 **6／6**。最终扩展用例后分别重建并复跑更新测试；fmt、全部 features／targets Clippy（`-D warnings`）及 README 301 项通过。未改功能复用有效结果，没有重跑全套 56 项。
- 使用默认 Rust 服务真实并行查询公开 GitHub／Gitee，两源均成功并报告当前版本；没有下载安装器、执行程序或修改用户网络设置。可信签名安装、吊销／过期证书及其他 Windows／代理环境的外部限制仍保持。继续 Raw Input、核心原生适配与桌面迁移，没有新 Tag、Release 或公开安装包。

## Rust 更新 HTTPS 传输迁移（2026-12-09）

- 更新 WinHTTP 会话、默认系统代理／TLS 校验、仓库与 CDN 重定向白名单、状态码／API 配额诊断、超时、64 KiB 流式读取、容量和取消迁入 Rust。保留现有网络错误码及写入方异常；默认下载仍边读边交接到写盘函数，C++ 只保留同步传输适配，任务编排尚待迁移。
- 冻结 `d47fc7f` 的旧传输，仅供测试。**17** 项拒绝／取消对照通过，默认测试不联网。额外显式只读 GitHub Release HTTPS 请求成功，实际验证了 JSON 元数据接收、超限数据在交接前拒绝、分块间取消及写入方拒绝；没有下载安装器、修改代理／TLS／DNS 或执行程序。重定向链、429／403 配额的真实服务器组合及其他代理环境没有逐一实测。
- Portable LLVM Release／Debug 构建传输测试、原更新测试和实际桌面程序，并各通过传输、双源更新、独立运行时及原生 WebView2 生命周期 CTest **4／4**。最后扩展显式联网检查后分别重建并复跑传输测试；fmt、全部 features／targets Clippy（`-D warnings`）、README 301 项通过。当前全套 56 项未全部重跑，其他未改行为复用有效结果。
- 继续更新编排、Raw Input 与原生桌面迁移，没有新 Tag、Release 或公开安装包。

## Rust 更新安装包校验迁移（2026-12-09）

- 64 KiB 分块 CNG SHA-256、PE64 头／机器类型／偏移边界、WinTrust 证书链吊销策略、固定发布者 SHA-256 比较与状态释放迁入 Rust。Windows 路径通过原生 UTF-16 传递，不经 JSON 改写；保留已有错误字符串、未签名时手动安装及安装前再次校验行为。C++ 保留函数转发，更新线程／HTTP 仍待迁移。
- 冻结 `85abedf` 的旧原语，仅用于测试。**85** 项已通过：跨分块／Unicode 路径摘要、已知 SHA-256 向量、读取失败、PE64 截断／边界，以及缺失、未签名或错误固定值拒绝。未执行任何夹具 EXE，未安装证书或改变系统信任；没有可用的本项目可信签名安装包，正向固定发布者、证书吊销／过期实机验收仍未完成。
- Portable LLVM Release／Debug 构建新校验目标、原更新测试及实际桌面程序，分别通过文件校验对照、双源更新回归、独立运行时和原生 WebView2 生命周期 CTest **4／4**。全部 features／targets Clippy（`-D warnings`）、fmt 和 README 301 项通过；复用其余未改代码的有效结果，当前全套 55 项未全部重跑。
- 继续更新传输／任务编排、Raw Input 和原生桌面迁移，没有新 Tag、Release 或公开安装包。

## Rust 更新备用源解析迁移（2026-12-09）

- GitHub Atom 备用源的 XmlLite 读取、DTD 禁止、64 层深度与 2 MiB 限制、命名空间／仓库链接检查和稳定／预览版本筛选迁入 Rust。通过同步原始字节 FFI 保留 UTF-16 BOM 等 XML 编码；C++ 只转发函数，备用源仍只提供版本信息，不能授权下载或安装。
- 冻结 `5a4eab0` 的旧解析函数，仅链接对照测试。**72** 项结果／错误字符串对照通过，包括 UTF-8／UTF-16／ISO-8859-1、非本仓库链接、DTD、损坏 XML、大小和深度边界。全部输入为合成夹具，没有访问实体文件或公开网络。
- Portable LLVM Release／Debug 构建相关目标，分别通过 Atom 对照、原更新双源／哈希／故障／取消及独立运行时 CTest **3／3**。fmt、默认及全部 features／targets Clippy（`-D warnings`）、README 301 项通过；未改范围复用有效结果。测试套件现为 54 项，本批没有重跑全套。
- 更新 HTTP、任务编排和原生安装器信任调用仍待迁移；继续 Raw Input 与原生桌面，没有新 Tag、Release 或公开安装包。

## Rust 应用图标提取迁移（2026-12-09）

- 本地 EXE 路径检查、远程驱动拒绝、Shell 资源提取、GDI+ 位图／PNG、内存流上限与 Base64 数据 URI 迁入 Rust。沿用原来的 PNG 编码器和参数，图标只供显示，不执行目标程序；句柄、图像、流及锁定内存按依赖顺序释放。C++ 只转发现有函数，UI 和缓存口径未变。
- 冻结 `483fcc4` 的图标实现仅供测试，逐字节比较实际 PulseTrace 图标、路径归一化、Unicode／大写 EXE 后缀；无效来源、缺失和合成损坏文件均与旧版一致，输出无 NUL。未配置或访问真实网络共享，映射网络盘拒绝仍依赖原 Windows 驱动类型判断。
- Portable LLVM Release／Debug 构建相关目标，并各通过 Rust 单元、独立运行时、排行榜／图标对照、前台应用／WTS 及原生 WebView2 生命周期 CTest **5／5**。fmt、全部 features／targets Clippy（`-D warnings`）和 README 301 项检查通过，未新增依赖版本；其余未改功能复用已有有效回归，未重跑全部 53 项。
- 继续 Raw Input、更新与原生桌面迁移；没有新 Tag、Release 或公开安装包。

## Rust SMTC 音乐采集迁移（2026-12-09）

- Windows SMTC 管理器、会话／属性／播放／时间线事件订阅、独立 MTA 工作线程、两秒异步读取边界、播放器筛选、限量会话与元数据、配置代次与错误状态迁入 Rust。临时暂停保留会话身份且不读元数据，停用释放订阅；回调只持有唤醒信号，接口与订阅在 MTA 结束前释放。C++ 保留公共薄适配，UI、音乐时间线、schema 与默认停用状态未变。
- 新增暂停状态并发 API、旧代次样本拒绝、16 次启动／去抖期间停止、重复停止及真实 SMTC 管理器订阅释放测试；本机原生路径实际通过，没有触发管理器不可用跳过分支。Rust 原生单元现为 **19** 项；C++ 四线程经实际共享入口并发查询／配置／清理通过。
- Portable LLVM Release／Debug 构建音乐探测及相关目标，分别通过独立运行时、Rust 单元、音乐／应用时间线对照、音乐持久化／关联、故障恢复与核心统计 CTest **6／6**。fmt、全部 features／targets Clippy（`-D warnings`）和 README 301 项检查通过；其余未改功能复用有效结果，未重新运行全套 53 项。
- 真实 SMTC 只读探测及 Rust 音乐采集器运行通过，未调用播放器控制、输出歌曲／账户元数据或保存原始观测。本次 QQ／网易云会话均为零，不能据此宣称这两个客户端的真实播放、切歌、循环及暂停计数已经实机验收；这些外部验证限制继续保留。
- 继续 Raw Input、图标、更新和原生桌面迁移，没有新 Tag、Release 或公开安装包。

## Rust 软件流量采样服务迁移（2026-12-09）

- Mihomo 回环 WinHTTP 请求、DPAPI 凭据读写、采样线程、配置代次、暂停同步、实时速率与分来源交接迁入 Rust；C++ 只保留公共 API 转发。与原生进程采集共用即时原子门控，HTTP 轮询不持有查询／配置锁；过期代次的响应不进入统计。UI、schema、凭据文件格式和默认开关未变。
- 既有 C++ DPAPI 凭据由 Rust 读取、新写凭据由 C++ 解密且描述一致；四线程通过真实 C++／Rust 入口并发查询、配置和裁剪。追加阻塞 HTTP 响应时即时暂停／查询、过期响应丢弃和暂停代次确认检查。
- Portable LLVM Release／Debug 构建相关目标，各通过 Rust 单元、独立运行时、排行榜／数据库／回环 HTTP、进程队列对照、SQLite／加密、业务模型、核心网络持久化与报文／暂停 CTest **8／8**；最终扩展阻塞响应检查后分别重建并复跑排行榜测试。原生 Rust 单元现为 **16** 项。fmt、全部 features／targets Clippy（`-D warnings`）及 README 301 项检查通过；其余未改功能复用有效结果，未重跑全部 53 项。
- 隔离真实 Mihomo 的 TCP／UDP IPv4／IPv6、两个 Node 进程按同一 EXE 合并、PowerShell 第二软件及原生面板自检通过。只产生合成回环流量，未读取或修改现有 Clash 配置、凭据、代理、TUN、路由或 DNS；原始证据仅在忽略的 build 目录。连接尾量仍可能在采样间消失，不作完整字节精度或 QUIC／TUN 覆盖声明。
- 整体 Rust 重构继续进行，Raw Input、SMTC、图标、更新和原生桌面仍有 C++；没有新 Tag、Release 或公开安装包。

## Rust 前台应用采集迁移（2026-12-09）

- 追加保留公共适配器的并发调用保护，避免多个 C++ 调用者同时独占借用同一个 Rust 模型。4 个线程并发执行暂停状态下的查询、配置、清理及裁剪；Release／Debug 应用时长与原生通知测试分别复跑通过，采集线程继续只访问独立 Rust 共享状态。

- 前台事件钩子、隐藏消息窗口、WTS 锁定状态、普通输入桌面检查、休眠／恢复、空闲时间、存活进程句柄及路径身份缓存迁入 Rust。C++ 应用采集器只转发现有公共 API，仍按原口径向既有时间线交接；不读取标题、文档或 URL，UI、schema 和身份键格式未改。
- 新增自身隐藏窗口／进程句柄身份检查，以及 16 次启动中停止和重复停止检查；15 项 Rust 原生单元通过。Portable LLVM Release／Debug 构建相关目标，并各通过 Rust 单元、独立运行时、应用时长／WTS 注册／合成休眠、时间线对照、核心统计、故障恢复、网络持久化及暂停 CTest **8／8**。默认及全部 features／targets Clippy（`-D warnings`）、fmt 和 README 301 项检查通过，未重新执行全部 53 项。
- 旧版与 Rust 版的受控前台窗口探测均被 Windows 拒绝前台激活，不能声称两个软件的真实前台时长归属已完成此次实机验收；未放宽系统前台限制或操作用户其他窗口。其余未改行为复用此前有效结果，继续 Raw Input、SMTC、Mihomo／更新及原生桌面迁移；没有新 Tag、Release 或公开安装包。

## Rust WebDAV WinHTTP 迁移（2026-12-09）

- WebDAV HTTPS 连接、TLS 1.2／1.3 回退、证书校验、禁止重定向／自动凭据、认证、分块传输、超时、取消及响应上限迁入 Rust。默认云备份服务直接调用 Rust 传输，不再经 C++ 往返复制归档；保留 C++ 公共薄适配和原有可注入测试传输，PTDAV001、DPAPI、配置及 UI 未改。
- 冻结 `cbbcb9d` 的原传输，仅供测试。**61** 项对照及真实回环 TLS 拒绝检查通过，覆盖 URL／取消行为、TLS 握手前不泄露合成凭据，以及默认云服务连接测试的原生错误路径；没有安装证书或修改系统信任。原有合成 DAV 的备份／恢复、故障、取消及实时核心快照回归仍通过；未提供真实坚果云账号，官方服务端鉴权／上传／异机恢复和长时大流量限制继续保持。
- Release／Debug 构建目标通过，相关 CTest 各 **5／5**（Release 4 项及额外独立运行时 1 项，Debug 5 项）；fmt、默认及全部 features／targets Clippy（`-D warnings`）、README 301 项检查通过。复用上一批未改代码的 Release 全套 52／52 等有效结果，当前新增至 53 项，未重新运行全套。继续其他原生采集、Mihomo／更新及桌面迁移，没有新 Tag、正式 Release 或公开安装包。

## Rust 后台网络采集组件（2026-12-09）

- 已接入独立 Rust Windows 服务及普通权限客户端。安装器一次授权后把组件放到独立受保护 Program Files 目录，管理员持有程序和专用父目录，普通用户只读／执行；主界面保持普通权限。原有登录任务升级时降为 LeastPrivilege，保留参数与禁用状态。当前用户安装／便携运行不自动安装服务，原有权限诊断保留。详见[组件说明](network-collector.md)。
- 本地管道拒绝远程访问，服务按 Windows 令牌验证安装所属用户和会话，客户端在接受映射前核对 SCM 与管道服务端 PID。协议只允许选择真实物理网卡、配置、快照和关闭；没有任意路径、程序、SQL 或 provider 参数。映射只有固定大小的原子整数截止值，最多 8 个逻辑上下文，消息、握手、等待及断线保留均有边界。
- NDIS／进程采集使用共享即时门控；断线关门并停 ETW，重连保留上下文。进程差量通过批次确认避免重复，服务重启后保留客户端已收到的协议计数并标记缺口。进程记录只返回能够用存活句柄核实、属于当前用户及会话的身份，其他用户／会话／无法核实者不泄露路径。组件失败不会中断普通接口总量持久化。
- 独立 AppId 的真实管理员安装、普通权限父进程探测、组件不可写／管理员所有权、升级与升级后探测、卸载移除服务／组件并保留配置均通过。两个 Node 客户端及 PowerShell 产生回环双向 IPv4／IPv6，软件归属观测通过；NDIS 短时探测 StartTrace／EnableTrace 均为 0。验收后测试服务已移除，没有替换现有正式安装、修改代理／TUN／路由／DNS／防火墙，原始记录仅在忽略的 build 内。
- 最终 Portable LLVM Release／Debug 完整构建成功；Release 全部 CTest **52／52**，Debug 相关 **11／11**，含独立运行时、Rust 单元、NDIS／进程对照、排行榜、启动任务、接口持久化及暂停。13 项原生 Rust 单元覆盖受限协议、令牌、映射、真实管道 RPC、断线／重连门控、批次确认、服务重启计数保留和进程身份范围。默认／全部 features、全部 targets Clippy（`-D warnings`）、fmt、README 301 项及脚本解析通过。
- 当前用户模式的英文安装／导入／运行中升级／卸载／重装回归及中英文向导的前进／后退／取消通过。首次隔离安装发现独立 Rust EXE 依赖开发工具链 libunwind.dll，修正静态运行时与链接配置，并新增清除工具链 PATH 的限时启动检查。仅清理了该次已核实的测试子进程和测试安装；旧长时探测脚本触发服务空闲停采后改为周期读取，IPv6 夹具明确选择地址族，最终重跑通过。附件哈希检查也保留，拒绝旧暂存程序。
- 发布准备及发布校验新增普通权限组件验收门槛。当前仍为 C++／Rust 混合实现，继续 Raw Input、SMTC／前台应用、图标、HTTP／更新及原生桌面迁移；没有新 Tag、正式 Release 或公开安装包。临时隔离测试包沿用当前版本元数据，不作为新版本发布。独立抓包字节精度、所有网卡／代理组合、其他 Windows／MSVC、跨账户实机与长期运行仍未验收。

## Rust 采集截止状态（2026-12-09，后台组件准备）

- CaptureWindow 的开始／停止时间、原子比较交换及共享所有权已迁入 Rust。C++ 保留 load／store／compare_exchange_strong 适配，NDIS 直接持有 Rust 共享状态；事件回调不再回调 C++ 读取这两个字段。
- 增加截止值镜像的有序写入基础，供后续经过身份验证的采集组件连接使用。当前仍是进程内状态，没有安装服务、映射共享内存或放宽 ETW 权限。后台组件及一次安装授权流程继续待实现。
- 并发单元检查 8 个写入线程、单一 CAS 获胜者、镜像最终值及失败时 expected 更新。默认／全部 features Clippy 与 fmt 通过；Portable LLVM Release／Debug 构建相关目标并各通过 Rust 单元、故障恢复、网络持久化、物理报文／暂停 CTest **4／4**。复用未改算法及 UI 的有效测试结果。

## 软件流量面板与新采集要求（2026-12-09，进行中）

- 用户要求知道哪些软件上传／下载消耗较多。网络页重新挂载既有应用排行及设置，接回实时查询、上传／下载／总量排序、搜索和协议族筛选，保留原有数据源隔离、可执行路径聚合、历史及隐私开关。其余网络总览、趋势、日历和归档保持。
- 用户已选择“主界面普通权限、安装时一次授权后台采集组件”。Rust 组件、受限本地通信、安装／升级／卸载和普通权限实采仍待完成；当前面板不是这项权限改造的完成回执。进程 ETW 的旧版／Rust 启用错误 5 仍是已知验证限制。
- 同轮要求的键盘热力图默认对数已独立提交 `9b07d18`；无效／未保存偏好使用 log，已保存 linear 保留。前端 18,931 项检查、本地资源、1280×800 DIP 原生键盘自检通过，两仓库该提交 SHA 已核对一致。
- 追加查询的延迟响应检查覆盖范围、来源、导航、隐藏状态和旧错误。初次原生自检出现最小化后仍刷新；加入异步返回时的可见性检查，受控延迟测试及原生复测通过。软件面板截图首次使用未允许的自检 phase 被拒绝，改用既有合法 phase；未放宽协议白名单。
- 隔离 Mihomo 实例以两个 Node 进程和一个 PowerShell 进程产生回环 TCP／UDP IPv4／IPv6，验证两个软件身份及同 EXE 多进程合并，原生面板自检通过。参考上传／下载 426,357／623,062 B，采样观测 426,357／520,662 B，下载关闭尾量少 102,400 B，继续标记不完整，不作全量精度声明。未读取或修改现有 Clash 配置、凭据、代理、TUN、路由或 DNS。
- Release／Debug 目标构建通过；前端相关 CTest 6／6，额外范围／隐藏响应及导航测试通过；Release 1280×800 DIP 受控软件面板和 Debug 800×600 DIP 网络页原生自检通过，检查了软件面板截图。最终可见性检查扩展后，Release 重跑查询竞态、排行榜前端、排行榜／数据库／回环 HTTP 及 WebView2 生命周期 4／4 通过，README 301 项通过；其余未改行为复用有效回归。没有新 Tag、Release 或安装包。

## Rust 进程流量采集迁移（2026-12-09，进行中）

- 进程流量 ETW 会话与消费线程、TDH 清单校验、时间门控、32,768 桶队列、进程句柄缓存及创建／退出时间归属已进入 Rust。C++ 保留公共入口，门控通过独立的共享原子状态，可与工作线程调用并发；不并发借用 Rust 可变模型。
- 冻结 `075cbf4` 的原计数队列，**58,118** 项合成对照通过。原生单元覆盖清单字段、截断与名称边界、回调暂停、自身进程句柄解析、早于进程创建的事件拒绝与桶交接顺序。审查时保留原 PID／桶顺序，避免预先按身份排序改变接近容量上限时的溢出归属。
- Portable LLVM x64 Release 构建相关目标及 CTest **6／6** 通过；Debug 构建相关目标及 **3／3** 通过。最终交接顺序调整后，两配置重新构建，并各复跑 Rust 单元与排行榜／数据库／回环 HTTP **2／2** 通过。未改功能与 UI 复用上一检查点完整 Release 50／50 等有效结果；当前共 51 项，未重新运行全套。
- fmt、默认及全部 features Clippy（`-D warnings`）、README 301 项校验通过，无新增依赖版本。真实进程 ETW 短时探测在迁移前二进制与 Rust 版均为 `start_status=0, enable_status=5, permission_denied`，没有可用事件；不能声称实时进程归属已完成真机验收。未提升系统权限或修改 provider 权限。
- UI、schema 9 和已有格式未改，没有新 Tag、Release 或安装包。后续继续 Raw Input、SMTC／前台应用、图标、WinHTTP／更新及原生桌面迁移；完整重构与封包验收后再发布。

## Rust NDIS ETW 迁移（2026-12-09，进行中）

- NDIS 会话、消费线程、孤儿会话回收、事件与暂停时间过滤、四向 IP 计数、拒绝／丢失诊断、历史合并及速率已进入 Rust。C++ 仅保留现有公共入口及读取 CaptureWindow 原子值的同步回调，不跨语言假定原子对象布局。停止先设置截止时间，消费线程退出后才释放回调上下文；计数锁不跨 ETW 停止／线程等待。
- 冻结 `0c97ff3` 的原事件和快照实现，受控时钟与合成元数据回放 12,000 次事件，共 **14,107** 项对照通过。新增原生隔离会话测试，确认退出所有者被回收、活跃及名称不匹配的会话保留；该测试在没有 ETW 权限时明确跳过，本机 Release／Debug 均实际执行通过。
- Portable LLVM x64 Release 完整构建及 CTest **50／50** 通过，含真实 WebView2 生命周期。Debug 构建所需目标并通过事件对照、核心网络持久化、物理报文／暂停和孤儿回收 **4／4**；其余未改行为复用此前有效回归结果。本批没有重新运行 Debug 全套。
- 默认与全部 features Clippy（`-D warnings`）、fmt 和 README 301 项校验通过；未增加 Cargo 依赖或更改依赖版本。修正初次 Clippy 的返回值处理与安全注释位置后复测通过。短时原生测试收到 IPv4／IPv6 双向计数，报告 ETW 丢失为零；不作为独立字节精度验收。
- UI、schema 9、配置及归档格式未改；没有新 Tag、Release 或安装包。继续迁移进程流量 ETW／归属、Raw Input、SMTC／前台应用、WinHTTP／更新和原生桌面。MSVC、Windows 10、独立抓包及长期运行等外部限制保持。

## Rust 网络接口观测迁移（2026-12-08，进行中）

- IP Helper 的接口、地址族及默认路由枚举，NLM 连通性读取，接口选择、速率基线、字节／链路累计和接口事件已进入 Rust。系统读取通过固定 windows-rs 0.62.2；物理接口与 VPN/TUN 仍不相加，NDIS 捕获暂为原有 C++ 适配。
- 冻结 `27a6ab7` 的原网络模型和选择函数，系统调用改接确定性测试夹具，NDIS 对象为桩。1,500 次合成采样及 3,000 组选择共 **9,000** 项检查通过。
- Portable LLVM x64 Release／Debug 均构建所需目标，相关 CTest **7／7** 通过：Rust 单元、网络对照、路由选择、核心网络持久化、物理报文／暂停、统计存储、故障恢复。复用上一检查点其余未改功能和 UI 的有效回归结果；本批未重新运行整个 48 项套件。
- fmt、默认及全部 features Clippy（`-D warnings`）、README 301 项和 52 个依赖许可文件哈希通过。26 个固定 Cargo 依赖的原声明与来源保留在许可证清单并随包复制。初次网络 oracle 编译缺少 Winsock 类型头，补齐测试夹具 include 后通过，生产代码不受该问题影响。
- UI 与 schema 9 未改，没有新 Tag、Release 或安装包。后续继续 ETW、Raw Input、进程／音乐／应用原生采集、WinHTTP／更新及原生桌面迁移。MSVC、Windows 10、独立抓包字节对照与长期运行仍未验证。

## Rust 核心服务迁移（2026-12-08，进行中）

- 核心 RPC、实时／历史合并、统计／音乐／应用导出、校园网请求、状态与沉浸视图、任务循环、故障重试和最终刷盘已实际进入 Rust。输入快照与覆盖时长、未交接缓存也由 Rust 持有。C++ 核心服务保留 Windows 线程、条件变量、原子门控和采集器／窗口消息适配，生产中不再执行旧 RPC 与存储循环。
- 新增冻结 `209ab29` 的处理器对照：核心查询 **587** 项；输入快照 **1,229** 项，包含 400 次合成观察和未交接缓存恢复。所有 oracle 只进测试；输入对照用受控时钟和合成事件，不采集其他应用的真实输入。
- Portable LLVM x64 Release 已构建并通过完整 CTest **47／47**，包含故障恢复、完整原生 WebView2、校园网窗口和前端生命周期；Debug 也已构建并通过完整 CTest **47／47**；最后补齐测试回调的异常边界后，两配置分别重跑输入交接对照通过。fmt 和全部 features Clippy（`-D warnings`）通过。
- `web/desktop`、schema 9、配置和归档格式未改；没有新 Tag、Release 或安装包。下一步继续迁移系统采集、WinHTTP／更新和原生桌面，不把当前混合实现作为全 Rust 版本发布。

## Rust 业务与持久化迁移（2026-12-08，进行中）

- 用户已要求重构所有功能，并在完成后发布 Release。已将应用／音乐时间线、排行榜和 Mihomo 差量、配置、协议校验、校园网规则与提醒、待写日志、SQLite 与月度归档、加密云备份后台服务实际迁入 Rust。UI 资源与 schema 9 保持原样。详见 [迁移记录](rust-migration.md)。
- C++ 的核心编排、Windows 采集器、WinHTTP、更新服务和原生窗口仍待迁移；本检查点不是全 Rust 完成回执，也没有创建新 Tag、Release 或安装包。继续沿用产品版本 0.9.1。
- 新增时间线 25,234 项、业务模型 35,147 项、校园网／日志 32,073 项、SQLite／加密兼容 1,319 项、配置契约 2,149 项对照检查；所有输入为合成记录。旧 C++ oracle 仅链接测试程序。PTDAV001 实现与旧版双向解密通过。
- Portable LLVM x64 Release 完整 44 项首轮通过 43 项；唯一失败定位为真实 Windows 锁屏状态刷新，修正测试后该用例单独通过；新增配置对照通过，共 45 个已验证测试用例。该测试调整独立提交 `cd1e786`，生产门控未改：取消退出必须保留监测意愿，锁屏期间仍暂停，解锁恢复采集。Debug 完整 CTest **45／45** 通过；最终 CMake／SQLite 构建依赖调整后，Release 重新构建并通过 Rust 单元、SQLite／加密、配置、恢复四项 **4／4**，复用其余未改行为的有效回归结果。
- Cargo fmt、默认及全部 features 的 Clippy（`-D warnings`）、全部 features 单元测试、28 个依赖许可文件哈希、PowerShell 解析和 README 301 项校验通过。最初直接 Clippy 缺失 gnullvm 链接器环境、完整构建缺少传递 Windows 库时失败，已补齐环境与链接库后通过。14 个固定 Cargo 依赖的原许可与 SHA-256 来源清单已保留并纳入封包。
- 本轮未验证 MSVC、非 Windows、Windows 10、真实高频设备完整字节对照或长期运行。旧版外部验收限制继续有效。正式发布仍需完成剩余迁移、完整功能与 UI 回归、封包和安装生命周期验证。

## Rust 原生核心迁移第一批（2026-12-08）

- 用户目标为整个项目迁入 Rust，并保持功能和 UI。当前完成鼠标聚合、键盘统计和链路／IP 报文解析的实际替换，桌面程序默认链接 Rust 静态库；**整个项目尚未完成重构**，核心服务、存储、系统采集、音乐、校园网、备份／更新与原生窗口仍有 C++ 实现。后续范围见 [Rust 迁移记录](rust-migration.md)。
- 使用固定 Rust 1.93.1、Cargo workspace 和 CMake 联合构建；bootstrap 仅写入项目 `build/tools/rust`，固定 rustup 安装器并校验 SHA-256。正常构建禁用 Rustup 自动安装，Cargo 使用 locked／offline。补齐静态标准库版权清单与封包复制规则。产品版本继续来自原有 CMake 版本源。
- `web/desktop`、Win32／WebView2 窗口代码、消息协议和 SQLite schema 9 未修改。五个 C++ oracle 文件与迁移前 `592964c` 对照，仅改命名空间和 include，且不进入产品链接。52 万组合成样本完成 1,313,633 项差异断言；原鼠标测试的 300 万样本继续通过。
- Portable LLVM x64 Release／Debug 均实际构建并通过完整 CTest **40／40**；最终 CMake 调整后重跑 Rust／C++ 对照和 Rust 单元测试 **2／2**。Cargo fmt、Clippy（`-D warnings`）、单独 Cargo test、PowerShell 解析、README 校验通过。额外的 1600×900 DIP、125% DPI 英文浅色原生自检通过并检查截图。短时合成鼠标回放在旧版和 Rust 版均精确计数，记录的私有内存增量为 0；不作性能优越性或真实硬件无丢失声明。
- 重构前基线实际为 37／38，既有校园网设置测试固定 `2026-11` 账期导致跨月失败；已单独提交测试修正，生产账期逻辑未改。所有新增回放为合成输入；截图、测试数据库、日志和工具链保持在忽略的 build 目录。
- MSVC、非 Windows 算法构建、Windows 10、真实高频设备、完整 IP 抓包对照和长时间运行未在本轮验证。不创建 Tag、Release 或安装包；当前混合实现不能称为全 Rust 版本。

## v0.9.1 补丁版（2026-11-26）

- 将版本源更新至 0.9.1。双语 README 指向新版本，已发布的 v0.9.0 功能说明和截图说明继续保留。安装包沿用 SQLite schema 9。
- 封包按仓库流程校验 Release、Debug、双语安装向导、隔离升级、旧布局和便携包。发布回执绑定源码提交与五个附件的 SHA-256。实机验证边界见 [v0.9.1 发布说明](releases/v0.9.1.md)。

## 实时 IP 观测与 Windows 后台启动修复（2026-11-26）

- 本机复现了已退出实例留下的 ETW 实时会话阻塞新会话。当时 ETW 启动和启用均成功，但没有收到可用事件。清理残留后，物理接口的 IPv4／IPv6 上传和下载计数恢复。新会话使用独立 ETW 写入模式，并在首次启动采集时回收已确认退出的 PulseTrace 会话。
- 网络页保留可用的接口总速率。实时分协议速率区分等待采样、采样不完整和真实零值，协议采集失败时显示单独的状态。历史数据、SQLite schema、刷新频率和采集内容保持原样。
- 后台启动复用现有托盘重试，最长等待 30 秒，仍无法添加图标时打开主窗。重复的后台启动直接返回，启动日志区分托盘就绪和主窗回退。设置页说明登录启动与启动时采集的关系。
- 隔离验证确认退出进程的测试会话被回收、活跃会话被保留，短时真机探测收到四个方向的计数且无 ETW 丢失。后台启动和重复启动的隔离测试通过。真实注销／重登、管理员登录计划任务和持续流量下的独立字节对照待复测。

## v0.9.0 发版前界面复核（2026-11-26）

- 修复深色顶栏合成背景和总览 IPv4 占比圆环排版。统一快捷时间文案与常规设置保存按钮。键鼠预计寿命超过 99 年时显示为 `> 99 年` 或 `> 99 yr`。
- 以暂停采集的独立合成数据目录重截总览、历史、十指负载和键盘热力图。原生 WebView2 视口为 1600×900 DIP，Windows DPI 为 125%。截图核对了顶栏深色背景、圆环文字间距和寿命显示。

## v0.9.0 正式版本（2026-11-26）

- 将单一版本源更新至 0.9.0，并同步双语下载说明和随包使用指南。SQLite schema 9 和采集链路保持原样。
- 正式发版由用户明确确认。按现有流程构建 Release 和 Debug、运行完整 CTest，并验证中英安装向导、隔离安装生命周期、旧布局和便携包。发布校验绑定源码提交、树与五个附件的 SHA-256，远端结果以各平台回执为准。

## v0.9.0 文档与截图准备（2026-11-26）

- 发布说明按中英双语记录从 `v0.8.0` 到 `b386c96` 的功能和验证边界。升级沿用 SQLite schema 9。双语 README 链接待发布的 v0.9.0 说明并保留 v0.8.0 下载链接。
- 用独立测试目录和暂停采集的 Windows x64 Release 自检刷新深色总览、浅色键盘热力图、十指负载、历史节律与年度墙、Zen Pulse 共五张图。截图使用合成分钟记录和演示波形。原生 WebView2 视口为 1600×900 DIP，125% DPI 对应 2000×1125 像素。保留其余历史图并标明版本。
- Release 构建、完整 CTest 38／38 和 README 校验 296 项通过。五张新增或更新的 PNG 已核对画面、尺寸和元数据。准备阶段沿用现有程序版本源，等待真机复核后再进行版本标记和正式发布。

## Phase D Zen Pulse 沉浸模式（2026-11-25）

- 主界面顶栏的脉冲按钮打开无侧栏深色画布。海蓝轨响应键盘与鼠标会话计数的变化，紫罗兰轨响应接口总速率及速率变化。按 Esc、双击画布或点退出按钮返回原页；全屏使用窗口所在显示器，退出全屏恢复原窗口位置与最大化状态。
- 角落显示本地时间、按本地日界计算的键鼠累计，以及已启用音乐统计时正在播放的 SMTC 曲目。桌面复用已有的一秒节拍推送内存汇总。今日累计在进入、恢复、跨日或会话变化时从已有 SQLite 汇总读取，之后按会话计数增量更新。
- 渲染同时受沉浸状态、WebView 文档可见性与 Win32 窗口可见性约束。退出或隐藏时取消帧、停止推送、断开观察器并释放画布缓冲。沉浸期间暂停普通页面刷新及设置状态查询。采集链路和 SQLite schema 保持原样。
- 原生 WebView2 自检使用 800×600 DIP、125% Windows DPI。通过 WebView 缩放模拟 125%／150% 像素比例并核对画布缓冲尺寸，覆盖全屏切换、Esc、双击及最小化时停帧和停推送。真实混合 DPI 双屏切换、真实 SMTC 展示与长期后台资源对照尚未复测。
- Portable LLVM Release 构建和完整 CTest 38／38 通过，包含新的脉冲模式生命周期测试和原生窗口自检。

## Phase C BGM Buff 音乐与效率（2026-11-25）

- 音乐页仅在启用音乐统计且所选时段、播放器有正播放时长时显示 BGM Buff。展开或切换筛选后按需计算，打开后可手动刷新统计。关闭音乐统计时，前端不发出关联请求，原生端也在读取数据库和实时快照前返回。
- 战歌榜在同一采集会话、UTC 分钟内关联音乐和键盘覆盖记录。以分钟内播放和键盘覆盖时长的比例估算重合时长，再用估算按键数计算平均 KPM。至少需要 5 分钟估算重合时长。软件专属配乐按收听时长选歌曲或歌手，再按估算前台重合时长排列应用，桥接只返回应用显示名与时长。
- 单日的小时或分钟按键趋势可选显示歌曲标记，默认关闭，可用悬停或键盘滑块查看曲目。标记保持已有分钟精度，随本地／UTC 选择显示时间。采用既有海蓝／紫罗兰 Token 和双语资源。
- 查询使用现有音乐分钟索引及键盘计数、前台应用的复合主键。实时快照替换当前会话已写入的相同尾部，SQLite schema 和采集链路保持原样。
- Release 构建和 CTest 37／37 通过。800×600 DIP、125% DPI 的原生 WebView2 音乐页自检使用合成记录，覆盖双语、深浅主题和播放标记交互。SQLite 内存基准使用 6 万条音乐分钟记录与 24 万条键盘／应用记录，核验现有索引。真实 QQ 音乐／网易云长时间播放与 150% DPI 尚未复测。

## Phase B 活动节律与环比（2026-11-25）

- 历史页 7×24 矩阵使用当前所选范围及本地／UTC 时区，最多读取 366 个自然日。颜色取每个星期和小时组合内、有观测的小时的平均键鼠次数。详情同时显示总次数与观测小时数，夏令时重复小时分别计入。
- 年度活动墙按自然年显示 365／366 天，可切换键盘、鼠标、有效活跃时长、接口流量及已启用的音乐时长。数据受各模块保留期影响，区分缺测、实测为零和未来日期。接口流量使用主库分钟汇总，月度网络归档仍可在原有视图查看。
- 总览对按键、点击、滚轮、监测时长和接口累计流量显示环比。日、周、月与上期相应的本地或 UTC 时段对齐，滚动及自定义范围使用等长窗口。缺少正数基线时隐藏百分比。
- 原生端只读既有分钟表和索引，在 SQLite 内聚合，再与当前会话的内存桶对齐。历史页缓存已完成的桶，可见时复用现有刷新节奏读取最近数据。桥接响应仅含时间桶和值，不改变 schema 或采集。
- Release 构建及完整 CTest 37／37 通过。800×600 DIP、125% DPI 原生 WebView2 历史页自检覆盖双语、深浅主题、方向键、年份与指标切换。SQLite 执行计划确认使用三个分钟索引，合成数据验证覆盖 45 万条计数记录、闰年、时区和缺测。尚未用真实全年历史或 150% DPI 复测。

## Phase A 输入洞察与时间快捷项（2026-11-25）

- 键盘页按 ANSI 物理键位展示十指与左右手负载。Space 计入双拇指共用，导航区、功能区和小键盘等未分配键位单列。纠错指数使用 Backspace 和 Delete 总次数除以字母与主键区数字击键次数。
- 鼠标页估算垂直滚轮里程，每 120 delta 按 3 毫米计，缺少 delta 的方向和时间桶使用事件数估算。键鼠寿命默认分别为 5,000 万次和 2,000 万次，额定次数保存在当前 WebView2 配置。剩余年限以所选范围内至少 7 天的观测跨度外推。
- 总览的折叠成就使用所选范围，覆盖 ANSI 104 全键、WASD、深夜活动和键鼠分级里程碑。深夜统计使用分钟或小时桶和当前选择的时区。单曲成就仅在用户展开或主动读取时查询已启用的音乐统计。
- 时间栏使用七个快捷胶囊，并提供日期、粒度、时区和查询控件。所有新增统计按现有聚合数据在前端计算。图表复用海蓝和紫罗兰主题变量。
- Portable LLVM Release 构建及完整 CTest 37 项通过。额外的 800×600 DIP、125% DPI 原生 WebView2 自检通过，覆盖双语、深浅主题和界面交互。单曲成就使用合成音乐聚合记录验证。

## 桌面配色、统计卡片与 Windows 自启（2026-11-25）

- Deep Ocean 与 Pearl Mist 统一海蓝和紫罗兰数据系列，暂停使用描边，恢复采集使用实心按钮。浅色键盘增加 Arctic 色带，热力图可切换线性／对数及 ANSI 104／TKL。今日、近 7 天、本月和全部快捷范围直接查询，本地／UTC 小时和天分桶沿用 UTC 分钟存储及 SQLite schema 9。
- 网络首屏改为接口、IPv4、IPv6 三张双向卡，趋势位于校园网详情上方。校园网低余额和低免费流量默认关闭，使用现有已确认快照，按门户、提醒类别及账期去重。无可识别账期时使用 24 小时冷却。原生 WebView2 在 1600×900 DIP、125% DPI 验证趋势可见。合成读数覆盖双阈值、临界值与去重，真实门户和 Windows 通知的显示仍待验证。
- 总览可按所选周期生成双主题 PNG。键盘、鼠标、有效活跃时长、网络分别可选，音乐元数据默认关闭。Canvas 在本地绘制，Windows 另存为写出 PNG，原生自检用合成数据验证落盘和文件签名。分钟粒度新增峰值 KPM／APM。
- Windows 自启读取 Run 和任务管理器批准状态。显式启用 Run 会清除 PulseTrace 的禁用标记，正常启动可校准已移动的便携版路径。设置可选择当前账户的登录计划任务，使用最高可用权限。启动早期在数据路径等阶段失败时输出简短的 `%TEMP%\PulseTrace-startup-error.log`。隔离测试验证注册表变更、任务定义和失败日志。真实管理员注册、重新登录与实际通知仍待手动验收。
- Portable LLVM Release 完整 CTest 37 项通过。兜底日志改为原子写入后重建并复跑自启、日志和原生 WebView2 3 项，均通过。README 校验 262 项通过。

## v0.8.0 发布准备（2026-11-11）

- 用户明确要求正式 Release；音乐统计作为新增独立功能升级至 0.8.0，更新版本源、双语 README 与发布说明。保留旧 Release、Tag 和附件，不覆盖已有版本。
- 按现有流程执行 Release/Debug 完整构建测试、隔离中英安装生命周期、旧布局与便携包检查；校验绑定干净源码提交、树及五个附件。源码和标签同步两仓库后，发布同一套安装 EXE、便携 ZIP 及 SHA-256 文件，验证两端源提交和附件一致。
- 保留 QQ 只读实测范围、网易云和真实播放/电源场景未完整验收、SMTC 循环识别局限及未签名限制；SQLite schema 9 升级前备份原数据。正式验证和发布结果以本版回执为准。

## 音乐播放统计（2026-11-11，开发版）

- 先编译并运行独立 SMTC 验证程序：本机 QQ 音乐存在会话，标题、歌手、Playing 状态及时间线可读；未发现网易云会话，不能据此判断其不兼容。仅通过系统 API 只读访问，不控制客户端，不输出歌曲或账号数据。
- 新增独立 MusicMonitor：C++/WinRT 事件唤醒 + 5 秒校验、250ms 合并通知；QQ / 网易云分别启用、默认关闭，连续有效播放阈值默认 30 秒。单调时间、相邻 Playing 状态、观测间断保护、暂停/切歌/拖动/退出/锁屏/休眠基线，以及多会话独立累计；只持久化分钟歌曲聚合。无可靠歌曲 ID 时保守使用标题/歌手/专辑/曲序/时长组合，身份不完整限定会话。
- 新增双语 Music 导航、KPI、当前会话、歌曲/歌手 Top 10、每日/周/月趋势、播放器筛选、可选合并及 CSV。复用日期范围、主题、图表调度及页面缓存，常规刷新复用 Music 卡片与图表节点。设置 → 监测保存启用项和阈值，README 标记开发版，不修改已发布版本或旧附件。
- SQLite schema 8→9 仅新增音乐表和索引，升级前沿用 Online Backup，旧统计保留。接入已有批量事务、幂等恢复回执、清理及加密 WebDAV 备份/恢复。固定 C++/WinRT 和 SDK Contracts 依赖及哈希，许可随未来安装包分发。
- Release 构建成功，完整 CTest 35/35 通过；音乐原生状态机/数据库/桥接 44 项检查，前端状态/筛选/合并/趋势/节点复用、加密归档恢复、双语 4353 项检查及 README 262 项检查通过。修正既有 README 测试仍期待旧窗口外框尺寸的问题，现有截图未修改。旧 Schema 夹具会保留新音乐表，新增迁移采用可重复创建并校验结构，相关旧版回归已通过。
- 原生 WebView2 在 800×600 与 1280×800 DIP、125% DPI 自检通过，遍历八页、中英和深浅主题，覆盖无数据/部分/完整合成音乐记录、错误状态、合并、32 次页面切换与两次关闭/重开；实际查看 Music 截图，无横向溢出。测试数据和截图均在忽略目录；未打开用户数据库。
- 独立音乐探针 15 秒短采样 CPU 增量低于进程计时分辨率，Private Bytes 约 2.53 MiB；不是完整应用或长期负载结论。网易云客户端、真实暂停/循环/拖动/多播放器及真实锁屏休眠仍未完整验收，由模拟状态机覆盖。SMTC 无 seek/loop 标志及稳定歌曲 ID，短循环/未观测到的循环可能少计，不能宣称精确听歌次数。异常退出不补算未观测时长，可能丢失尚未刷新的内存聚合。详见 [音乐说明](music.md)。本轮不创建 Release。
- 最终复核为临时暂停/锁屏/休眠保留会话身份绑定，仅重置计时基线，避免已达阈值的同一播放恢复后重复计次；缺失身份采用进程运行标识和会话序号，避免跨重启指针复用引发合并。接口失效后重新请求 SMTC。Release 再构建及音乐/恢复/云备份/产品/原生生命周期相关 6/6 回归通过；QQ 正式模块只读探针确认生成有效内存聚合，不持久化真实音乐记录。

## v0.7.6 发布准备（2026-11-09）

- 用户明确授权双源 Release，版本、双语 README 和发布说明升级为 0.7.6，包含更新接口限流恢复与错误提示修复，保留 schema 8、现有配置及历史；不覆盖旧标签和附件。
- 按现有流程执行 Release/Debug 构建测试、隔离安装生命周期、旧布局和便携包校验，验证回执绑定本版干净源码及附件哈希。保留 Gitee 直连失败、未签名及真实自动安装未验收等限制。

## 更新检查限流恢复（2026-11-09）

- 实际复现 GitHub 匿名 API 额度耗尽返回 HTTP 403，界面此前统一显示无法连接；Gitee 同时存在 WinHTTP 12029 连接失败。区分限流、拒绝访问和其他错误，保留来源诊断，固定来源失败时允许用户保存为自动来源并重试，不修改系统代理或保存认证信息。
- GitHub 限流时读取同一仓库的公开 Atom 版本订阅，限制体积、深度、命名空间及仓库地址并禁用 DTD。订阅不具备安装包校验和完整渠道信息，仅作版本提示；新版本及稳定渠道须到发布页面确认，不能授权自动下载安装。当前或旧版本不再额外获取无用的校验文件，新检查清除旧结果状态。
- Release 主程序构建成功，针对性 CTest 5/5 通过：63 项原生更新检查、双语错误/手动回退/显式来源重试/隐藏停止轮询、9 项更新提示生命周期、前端资源及 4198 项双语检查。首次新增界面测试未模拟切换语言后的重建，修正测试桩后复验通过。
- 实际联网复验时 GitHub 额度已恢复，成功读取 v0.7.5 并返回已是最新版本；Gitee 直连仍失败但不阻止成功来源。限流回退由受控传输夹具验证，未制造真实限流，未下载或执行安装器；本轮未做 Debug、完整套件、真实界面交互或新 Release，不覆盖既有安装包和用户数据。修复 EXE 位于 `build/llvm-release-v075/PulseTrace.exe`。

## 鼠标示意图与 v0.7.5（2026-11-09）

- 鼠标 SVG 改为对称圆润外壳及左右主键，统一滚轮/侧键比例、间距和细边框，移除滚轮文字与缺测虚线。无点击区域使用主题低对比度填充，保留真实点击热力、悬停/焦点详情和 Mouse5 前进、Mouse4 后退；不改采集、计算或 SQLite。
- 用户明确授权双源 Release；版本及双语 README 更新为 0.7.5，保留标明版本的 v0.7.4 截图和已有数据。按本次限定仅执行 Release 构建和产物检查，不执行完整测试、Debug、UI 回归、安装生命周期或长测，不将其标记为通过。
- 原构建 EXE 正在运行导致链接被占用，保留用户进程，改用独立 `build/llvm-release-v075` 构建成功。安装 EXE/便携 ZIP 生成成功；校验 67 个归档文件的哈希、x64 PE/版本、当前鼠标源码及无运行数据，生成五个发布附件。UI 实机效果及安装生命周期本轮未验证。
- 默认发布脚本要求双配置/生命周期测试，与本次明确范围冲突；仅在忽略的 build 目录使用限定检查的发布副本，回执如实记录未执行测试，不改仓库发布流程、不伪造通过标记。两源凭据与目标版本未占用已核验，附件及远程状态以实际发布回执为准。

## 全局文案精简与 README 截图（2026-11-09）

- Dashboard、Network、Keyboard、Mouse、App Usage、History 和 Settings 的重复统计口径、单位与技术说明移入 Tooltip 或默认折叠帮助；数据质量、缺测状态及删除、恢复和密码安全提示保留。校园网公式、原始读数、来源与诊断集中到默认收起的“详细信息”，刷新保留展开状态；保留免费额度进度、估算标签、同步时间及进位，不修改计算、数据库或采集逻辑。
- 双语 README 更新 Dashboard、Network、Keyboard、Mouse、App Usage 五张真实 v0.7.4 Release 截图，新增校园网 Demo；统一 1600×900 DIP、125% DPI，隔离空数据并暂停采集，Demo 仅使用内存合成读数。已逐图检查隐私及双语相对链接。任务栏功能在 v0.7.1 移除，仅保留原有效历史截图并标注；本轮 UI 改动未冒充已发布界面，不创建 Release。
- Release/Debug 构建成功；Release 完整 32 项测试中的云设置测试桩补齐帮助组件后复验通过，双配置各 11 项相关前端测试通过，含双语 4168 项检查。原生 WebView2 回归覆盖 800×600 至 1920×1080 DIP、中英、Deep Ocean/Pearl Mist、七个页面及校园网九种状态，验证折叠、刷新、进度 Tooltip、布局与导航。透明材质自检曾单次失败，同尺寸独立复验通过，未修改材质实现。未访问真实账号或改动用户数据，真实校园网与云服务不属此次文案回归范围。

## v0.7.4 发布准备（2026-11-09）

- 用户确认修复并明确授权推送发布；版本、双语 README 及发布说明升级为 0.7.4，包含校园网计费规则保存、草稿与已保存计算一致性和状态提示修复，保留 schema 8、用户配置和历史。不替换旧版本附件或移动已有标签。
- 按现有发布流程执行双配置完整构建测试、中英安装向导、独立 AppId 安装/升级/卸载/重装、旧布局与便携包验证；回执绑定本版干净源码提交、树及五个附件哈希。真实学校计费语义和长期外部验收限制保留于发布说明。

## 校园网计费规则保存修复（2026-11-09）

- 定位 v0.7.3 真实通信解析器仍使用旧字段白名单，拒绝新增计费确认、进位、范围及账期元数据；设置页使用编辑草稿计算，导致与使用已保存规则的 Dashboard/Network 不一致。补齐白名单并复用核心校验，非法日期、类型、进位及未知属性仍拒绝，失败保留旧规则。
- 设置计算及刷新缓存统一使用保存成功的规则；账期缺失或过期、原始单位待确认与真实页面结构失效分别提示，不放宽计费条件或显示虚假进度。不改 SQLite schema、历史及用户数据库；未保存配置需运行修复构建后重新确认。
- Release/Debug 构建成功，完整 CTest 各 32/32 通过，覆盖真实解析器保存及重启、失败不覆盖、草稿与概览一致性。Settings、Dashboard、Network 隔离原生自检通过，覆盖中英、深浅主题、800×600 DIP、九种概览状态及真实 WebView2 元数据通信；仅使用合成数据。
- 未重新验证真实学校账期、上下行、免费抵扣及资费语义，长期跨期仍属外部验收限制。本轮未发布 Tag、Release 或更新旧安装包。

## v0.7.3 发布准备（2026-11-09）

- 用户明确授权本轮双源 Release，版本、双语 README 与说明升级为 0.7.3，包含校园网字段识别及计费设置精简，保留 schema 8、旧规则和历史。不覆盖旧附件或移动已有标签。
- 发布准备流程执行 Release/Debug 完整构建测试、中英安装向导、独立 AppId 安装/升级/卸载/重装、旧布局与便携包验证；回执绑定干净源码提交和五个附件哈希。真实门户计费语义与长期外部验证限制列入发布说明。

## 校园网字段与计费设置精简（2026-11-09）

- 默认设置改为网页数据、手动配置、只读自动计算三组，仅预填余额和已用量；“流量(V4)”保留 IPv4 标签范围，不混入 IPv6。额外真实网页字段在默认折叠的高级识别中扩展，保留全部旧映射、手动值及安全公式，无公式编辑器，不改动 SQLite schema 8 或历史数据。
- 免费额度、元/GB 单价、1024/1000、按月/按年账期及起始日期自动保存；可选手动免费已用按账期失效。月末及闰日对齐，免费优先推算须显式确认同账期、协议及上下行口径，跨期重新确认。保留旧价经济基准、单一费率与余额用途确认，不完整时无法计算。
- 原有 Dashboard/Network 概览和进度保留，设置计算区域只读；无变化时复用 DOM，默认两项网页读数及双语、深浅主题响应式布局原生自检通过。Release/Debug 完整构建各 32/32 CTest 通过；最后文本调整后 Release 增量构建、设置/计算/双语测试及 800×600 DIP 原生设置自检复验通过。覆盖字段识别、全部旧点选路径、保存失败、单位、周期、余额/单价缺失与零值、缓存及重启恢复。
- 用户授权门户只读原生测试识别到 balance/used_bytes，两项内存规则回放通过，未点击网页控件或打开用户数据库，不公开真实数值。该测试不能证明账期、上下行、免费抵扣和最终资费语义，仍须校方说明或用户确认；真实跨期与长期断网/休眠恢复仍属外部验收范围。后续按用户明确授权准备 v0.7.3 双源 Release。

## v0.7.2 发布准备（2026-11-08）

- 用户明确授权发布 Release。版本、双语 README 和发布说明升级为 0.7.2，包含校园网单位、计费与历史一致性修复，不覆盖 v0.7.1 附件或移动旧标签。
- 按现有 prepare-release 流程执行双配置构建测试、隔离安装升级及便携包验证；验证回执绑定干净源码提交与附件哈希。门户计费口径及长期外部验收限制随发布说明保留。

## 校园网计量与计费一致性修复（2026-11-08）

- 修正此前按标准单位判断差异的结论：解析层固定将门户 MB/GB 按十进制归一化，显示与免费额度、单价又混用 GB/GiB，不能代表学校自定义的 1024 计费口径。本轮校园网默认采用 1024，可持久切换 1000；显示统一为学校 GB，显式 IEC 单位始终保留其字节定义，其他网络统计不变。
- DOM 读取保留原数值、单位、采集进位和来源；核心校验并从原值计算，SQLite schema 8 只扩展 measurement 元数据，不改写旧历史。沿用迁移前 Online Backup、事务和完整性检查；有可靠源单位的旧快照读取时恢复原数值，无单位的旧记录待确认。切换进位从原值重算，不重复转换，失败保留最近有效记录。
- 原元/GB、元/GiB 单价的金额及标准字节基准保留，设置显示等价学校元/GB，实际编辑才采用新基准；云加密归档同步保留这些非敏感计量设置。资金可用须明确确认单一费率及可消费余额，不再次扣除已反映在余额中的费用；免费优先推算须确认本账期与相同流量范围，跨月重新确认。缺少必要数据、周期或计费规则时不生成派生合计。
- Dashboard/Network 共用原始读数重算和可信校验，分段仅表达免费已用与免费剩余，以免费总额度作分母；总已用、免费已用、免费剩余与估算购买能力分别标识。矛盾、过期或失败数据不展示虚假百分比，缓存、同步时间与进位可见，不增加后台任务或整页重建。
- Release/Debug 均构建成功，各 32/32 完整 CTest 通过；随后增补范围、旧价编辑、零余额、原值刷新、重启与云备份计量配置测试，双配置相关复验通过。覆盖 1000/1024、MB/GB/IEC、单价缺失/零值、余额缺失、额度耗尽、跨周期、schema 7→8、历史重开、认证失效与双页一致性。原生 Network 中文深色 800×600 DIP、Dashboard 英文浅色 1280×800 DIP、Settings 中文深色 1600×900 DIP 两次关闭重开自检通过；已查看合成无数据、部分及完整数据截图，卡片节点保留、进度实际宽度及无水平溢出通过。截图与测试库只留忽略目录。
- 对用户授权门户及其同源脚本作只读访问，确见 1024 换算逻辑；未访问脚本引用的其他域、修改用户规则或数据库。但该证据不能证明“流量(V4)”的 IPv4 限定、账期、上下行范围、免费扣除状态及最终计费口径，需用户依据校方说明确认。真实账期重置、锁屏/休眠/断网长期恢复与独立计量对照仍属外部验收限制。本轮不创建 Tag、Release 或安装包。

## 校园网原始单位显示（2026-11-07，开发分支）

- 核对截图差异来自门户 MB 与界面 GiB 的标准换算和一位小数显示，未发现该例字节计算错误。门户读取值保留源单位，并为已用流量标出换算结果及十进制/二进制单位说明；设置概览与 Dashboard/Network 共用显示逻辑，计算和历史数值不变。
- DOM 识别和确认读取携带单位标记，核心只将字节字段的合法单位白名单存入现有快照 details；没有新增 schema 或保存页面文本。旧快照兼容，下一次成功同步补齐源单位；非法元数据拒收并保留上次有效数据。
- Release/Debug 构建及各 14/14 相关 CTest 通过，覆盖 MB/MiB、单位持久化、原值/换算显示、仅单位变化时卡片刷新、零/缺失/手动/旧快照。原生 Network 中文深色 800×600 DIP、Settings 英文浅色 1600×900 DIP 自检通过，已查看合成完整数据截图；4023 项双语检查及本地资源加载通过。真实学校是否以 MB 表示 MiB 尚无官方计费口径证明，不擅自更改倍率；未访问真实已登录门户或改写用户数据库，未发布新版。

## v0.7.1 发布准备（2026-11-07）

- 用户明确授权推送 Release。新版本包含自动网卡选择/ETW 重试修复及任务栏网速移除，保留系统托盘、用户统计和旧配置。版本、双语 README 与发布说明同步为 0.7.1；不覆盖 v0.7.0 附件或移动旧标签。
- 本机已验证两源发布凭据可用，目标版本尚未使用。按现有 prepare-release 流程重新构建、测试和验证安装包，报告绑定干净源码提交；真实抓包精度、实机故障注入及外部服务验收限制在发布说明中保留。

## 移除任务栏网速组件（2026-11-07，开发分支）

- 移除独立组件、IPC、每秒更新、设置页签/预览、构建与打包依赖；系统托盘、关闭到托盘及后台监测保留。七类设置沿用双语/主题/响应式布局。旧 taskbar 配置键继续兼容保存，不迁移或删除用户统计。
- 安装器仅清理旧组件 EXE 和旧前端脚本；两种旧布局（空目标、已有数据）隔离升级均验证旧组件清除、原数据及设置保留、旧写入者安全退出与卸载保留数据。发布包验证支持指定报告位置，避免覆盖已发布版本的验证回执。
- Release/Debug 构建和各 32/32 完整 CTest 通过；便携包自检发现残留八分类断言，改为七分类后，800×600 DIP 原生 Settings 双语/双主题/七分类/两次关闭重开、63 文件校验清单和七档图标通过；修正后双配置增量构建及各 6/6 前端回归通过，已查看真实窗口截图。
- 本轮只生成隔离本地验证包，未覆盖正式安装或已发布附件，未创建 Tag/Release。现有已安装版本仍需用户升级至包含这些修改的后续构建。IPv4/IPv6 的独立抓包计量对照、全部网卡组合及 ETW 故障自动恢复的实机故障注入仍待外部验证。

## IPv4/IPv6 实时监控恢复（2026-11-07）

- 复现自动选择首个已连接物理接口会选中无默认路由的有线接口，实际流量走另一 WLAN。自动模式优先有默认路由的物理接口，比较路由与接口 metric 之和，同等成本保留当前接口；显式选卡、TUN 隔离与旧历史不变。
- ETW 启动失败不再永久锁死同一接口，30 秒限频重试；消费者意外退出先收尾再恢复，失效速率保持未知。暂停/恢复可立即重新尝试。
- Release/Debug 完整构建及各 5/5 网络相关 CTest 通过，包含 9 项合成选卡断言、暂停/持久化、报文解析与月库。新增测试初次因未静态链接缺少运行库，修正后两种配置均通过。真实被动短测已收到 IPv4/IPv6 双向观测，未主动生成流量，不保存通信内容或公开个人流量数值。仍未完成独立抓包计量对照与全部网卡/代理组合验收。

## v0.7.0 已发布及发布脚本编码修复（2026-11-07）

- GitHub/Gitee 已发布 v0.7.0 正式版，标签均指向 `d1ded8d8c28b1c8466853dfec0b7a604f774de68`；安装版、便携版及三份校验附件共五项一致，Gitee 附件已逐项下载验证 SHA-256。GitHub 已设为 Latest。发布说明内容、版本、源码及正式版状态复核一致。
- 发布准备实际完成 Release/Debug 各 32/32 CTest、中英安装向导、独立 AppId 安装/运行中升级/卸载保留数据/重装、旧布局迁移和便携包 69 文件清单/800×600 DIP 启动/七档图标验证。回执见本地 build/release 的 validation、publish 和 package-validation 文件；既有用户安装及数据未改动。
- 最后核对发现 Gitee 无 charset 的 JSON 被 Windows PowerShell 误解码，随后正式版状态 PATCH 将乱码写回说明。线上说明已用原始 UTF-8 JSON 修正；发布脚本改为显式 UTF-8 读取及 JSON 字节写入，新增离线中文编码回归。此后续修复仅影响发布工具和测试，不替换已验证附件、不移动 v0.7.0 标签。
- 发布工具修复后双配置增量构建、10 项发布收尾/编码测试及 12 项只读发布计划测试通过。

## v0.7.0 发布准备（2026-11-07）

- 用户明确授权推送 Release。版本由未公开的 0.6.2-rc1 升为 0.7.0，包含校园网概览/点选修复、任务栏排版、页面精简、八类设置及加密 WebDAV；中英 README、随包文档及发布说明同步更新，不覆盖既有版本附件。
- Release/Debug 版本构建和各 2/2 更新相关回归通过；发布准备脚本将重新执行双配置完整测试、中英安装向导、独立 AppId 安装/升级/卸载保留数据及便携包验证，并把结果绑定干净源码 commit/tree。发布回执和包哈希仅留 build/release。
- Gitee 发布令牌按用户要求通过当前 Windows 用户 DPAPI 在本机保存，不写入仓库、普通配置或日志。真实坚果云/校园网、其他硬件与长期验收限制已列入 v0.7.0 发布说明；发布状态以实际远程 Release 和校验回执为准。

## 键位排名的即时刷新状态（2026-11-07）

- 修复 details 开合事件尚在浏览器队列、统计重绘已开始时使用旧缓存状态的问题：创建替代排名前读取当前已挂载控件的 open 属性，保留用户刚完成的展开/收起；纠正摘要分隔符与无数据占位符。
- Node 与原生 WebView2 自检均覆盖未派发 toggle 的展开/收起，以及完整排名不截断。Release/Debug 构建及各 8/8 相关前端/导航/双语测试通过；800×600 DIP 原生 Keyboard 自检及两次关闭/释放/重开通过，无数据或 schema 修改。

## 八类设置与加密 WebDAV 备份（2026-11-07，开发构建）

- Settings 改为常规、监测、任务栏、校园网、云备份、数据、更新、关于八类导航，仅显示当前类别；高级设置默认折叠。保留既有设置及未知配置扩展，统一控件、保存反馈和响应式布局；隐藏类别停止状态轮询，缓存页恢复时续查。
- 新增默认关闭的坚果云 HTTPS WebDAV：连接测试、唯一名称上传、下载哈希校验、备份记录、云端列表、至少一小时的自动备份和持久请求预算。Windows DPAPI 保存账号及第三方应用密码；主 WebView2 禁止密码保存/自动填充，运行时不支持时禁用凭据输入。
- 复用 SQLite Online Backup 及核心队列生成主库/月库一致性快照，仅归档必要统计和非敏感配置白名单。云归档强制 AES-256-GCM/PBKDF2-SHA256 加密，网络独立工作线程执行；失败保留原库与本地加密归档，不上传 Cookie、缓存或凭据。
- 恢复先下载、验签、文件哈希及 schema 检查，输入 RESTORE 并经原生确认后，于下次启动取得独占锁、尚未打开 SQLite 时执行；自动保存原数据，持久事务记录支持中断回滚，处理替换库 WAL，恢复后暂停采集。取消/正常退出清理对应临时校验快照。归档上限 128 MiB/512 文件，无实时双向同步。
- Release/Debug 完整构建及各 32/32 CTest 通过；后续相关增量复验各 12/12、最终云端模块/表单各 2/2 通过。覆盖 DPAPI、加密篡改/错口令、真实核心快照链路、标准 DAV 方法、认证/空间/限流/中断/校验失败、取消、数据完整性、未来 schema 拒绝、配置兼容及恢复回滚。
- 实际 WebView2 Settings 自检覆盖中文深色 800×600 DIP、英文浅色 1600×900 DIP，八类布局及禁止密码保存检查通过；截图仅留 build。隔离后台约 10.8 秒、18 样本，CPU 累计 0.0625 秒、峰值 Private Bytes 8.285 MiB、19 线程，退出无已知子进程残留；仅为短时默认关闭云备份样本，不代表长期上限。
- 未提供真实坚果云凭据，因此实际服务端连接/上传/恢复、异机恢复、长时间/大数据量运行仍需外部验收；当前任务栏嵌入位置被其他项目占用，未宣称实际嵌入或 TranslucentTB 验收通过。未改用户数据库、创建 Tag/Release 或替换既有安装包。详见 [云备份说明](cloud-backup.md)。

## 网络与键盘页面精简（2026-11-07）

- 网络页不再挂载应用/域名流量排行，不再周期查询排行或等待其焦点状态；IPv4/IPv6、趋势、月度热力图、校园网及归档保留。原排行数据表、配置和后台 API 未删除，旧历史不丢失。
- 键位使用排名默认折叠，摘要显示最高频键及次数；展开后分页查看全部排名，不再截为前 50 项。沿用披露状态保存机制，实时重绘不重置开合，ANSI 104 热力图保留。
- Release/Debug 构建、相关前端/导航/双语/WebView2 检查通过；更新排行回归为验证页面不再自动刷新排行，原筛选/隐私检查仍通过。800×600 DIP 原生 Network 与 Keyboard 自检通过，验证排行已移除及折叠状态可保持。未修改 SQLite schema 或删除历史。

## 任务栏紧凑双行（2026-11-07）

- 将箭头与数值的左右分散对齐改为固定 3 DIP 间距；数字按当前字体最大数字宽度绘制，两行起点一致。窗口按字体、字号、单位、精度与 DPI 测量，速率变化不改变窗口尺寸；极大数值采用科学记数法并保留所选单位与精度。
- 保留透明 BGRA 合成、Win32 嵌入、位置及颜色配置；空间不足仍安全退回托盘，不覆盖任务栏其他项目。浮窗与嵌入均使用测量尺寸。
- Release/Debug 构建与各 1,162 项几何/IPC/透明度/GDI 资源检查通过，新增四字体、8/10/12 点、100–250% DPI、全部单位及极大速率无裁剪验证。原生嵌入自检受现有任务栏已占用区域阻挡，未宣称真实屏幕嵌入或 TranslucentTB 新版本验收通过。

## Dashboard / Network 校园网概览卡片（2026-11-07，开发构建）

- 两页共用独立概览卡：左侧余额、免费剩余和总可用三个带图标指标，右侧已用/免费剩余/估算付费可用的分段构成、图例与总量；总量不重复作为第四段。显示最后成功同步时间、同步/认证状态及弱化的数据来源，兼容 Deep Ocean、Pearl Mist 和中英双语。
- 概览只读取已保存规则，不采用设置页尚未确认的候选/草稿。复用既有解析及 GB/GiB 计算，付费可用须有可信可消费余额和正有限单价，且明确标记为估算；总量只有免费与付费两项完整时才相加。旧自定义公式在设置中仍兼容，概览仅认可明确的内置计费关系。缺失显示无法计算，失败保留最后数据；无最后数据时提示先登录/确认。
- 分段图只表达已知数据构成（含估算），不显示套餐使用百分比；免费额度百分比仅在对应原始额度/使用量可信且同步/认证状态正常时显示。补齐未启用、无字段、部分、完整、登录失效和同步失败状态；零值不当作缺失。
- 校园网变化不再触发 Dashboard/Network 整页重建，卡片外层节点保留、数据未变时内部节点也复用；缓存页恢复时刷新该卡。没有新增图表实例、动画或轮询。进度宽度使用 CSSOM，避免现有 CSP 拦截 style 属性导致空进度条。
- Release/Debug 实际构建并各 **17/17** 相关 CTest 通过。新增状态/来源/估算/零值/单位/未确认草稿与节点复用测试，另加强仅校园网数据变化不重建 Dashboard 的刷新测试。原生 WebView2 自检验证六种状态、分段实际宽度、无水平溢出及外层节点身份。
- 已查看合成界面截图：中文深色 Dashboard 1280×800 DIP、英文浅色 Network 1600×900 DIP 和 800×600 DIP，三类数据状态均验证，当前 DPI 125%。没有访问真实账户或改动数据库；其他 DPI/刷新率、长期资源开销未额外实测。未更新此前候选安装包、创建 Tag 或 Release。

## 点选修复的本地候选包（2026-11-07）

- 用户仍遇到“已用免费流量”点选请求超时。核对本机已登记安装目录，EXE 的 SHA-256 与 v0.6.1 原发布程序一致，不含 `053e30c` 的全字段协议修复；当前进程路径因权限限制无法读取。前两轮只更新源码/开发构建，没有更新用户安装包，不能把开发测试通过当作用户已升级。
- 将候选版本明确区分为 `0.6.2-rc1`，生成 `build/release/PulseTrace-Setup-v0.6.2-rc1-x64.exe` 与 `build/release/PulseTrace-v0.6.2-rc1-x64.zip`。旧 v0.6.1 安装包、便携目录及线上附件不变；尚无新 Tag 或正式 Release。
- Release/Debug 构建成功且相关 CTest 各 **16/16**。新 ZIP 的 67 文件清单、版本、800×600 DIP 解压后原生主界面自检（含 11 字段真实 RPC）、7 种图标尺寸均通过，包内 EXE 与当前 Release 构建哈希一致。
- 中英安装向导与独立 AppId 安装/运行中升级/卸载保留数据/重装回归全部通过，只使用合成历史数据，不替换现有正式安装或读取其统计。既有安装文件的哈希仍为旧版，需从托盘退出后运行新安装包、保留原目录和 `data` 才生效。
- 校园网真实数值点击、流量统计口径、官方接口及长期认证恢复的外部验证限制不变；本轮没有新增门户识别逻辑或数据库迁移。

## 实际校园门户验证与分列识别修复（2026-11-06，开发构建）

- 按用户指定地址实际访问，发现动态页面将字段名和数值分列，原通用 DOM 路径没有生成候选。增加同一视觉行的临近可见数值建议，保留低置信度及明确确认，不绑定学校地址或脚本变量。
- Release/Debug 隔离 WebView2 实测均识别出余额并通过内存规则重读；全部 11 字段经协议解析均可打开并进入点选状态，随后取消。未输入凭据、点击网页数值/登录/注销、保存真实规则或打开现有用户数据库。
- 模糊的流量标签不能证明统计口径，未自动映射为已用/免费/剩余；免费额度、账期、官方接口及长期认证恢复仍待验证。实测入口仅显式 `--live-url` 启用，默认 CTest 只访问合成门户，输出不含账户数值。
- 两种配置构建且相关 CTest 各 **16/16** 通过；合成回归覆盖分列、DOM 顺序变化及隐藏/邻行/远距误配。详见[实际门户验证记录](campus-navigation-validation.md#实际门户只读测试2026-11-06)。没有新建 Tag、Release 或安装包，已发布 v0.6.1 尚不包含这两轮开发修复。

## 校园网全部字段桥接修复（2026-11-06，开发构建）

- 定位“余额可点、新增字段超时”的实际根因：前端已有 11 字段，`campus_pick_field` 消息白名单仍只有旧 6 字段；参数校验失败回包使用空 request_id，前端无法关联错误，只能等待超时。此前窗口修复及直接调用 Host 的测试未覆盖这条解析链路。
- 点选、映射协议及规则验证共用 11 字段列表；对通过大小/深度/重复键校验且信封有效的请求保留 request_id，使参数错误立即返回。畸形 JSON、重复或非法 ID 仍不回显猜测 ID；未知字段继续拒绝，不改变认证边界或数据库 schema。
- 用 v0.6.1 发布程序复制出的隔离副本加同一桥接自检脚本，实际复现 free_quota_bytes 超时（退出 2）；换为修复版 EXE 后同测通过（退出 0）。源发布目录及线上附件未修改。
- Release/Debug 实际构建且相关 CTest 各 16/16 通过。新增全部按钮路由、全部字段解析/门户显示/就绪、有效错误关联及畸形消息回归；原生主界面自检通过真实 WebView2 RPC 检查 11 个字段和非法字段即时拒绝，禁用监控状态下不访问任何外部网站。未读取用户数据库或真实校园网账号。
- 本轮为开发修复，尚未创建新 Tag/Release 或安装包，已发布 v0.6.1 保留原样。

## v0.6.1 已发布（2026-11-06）

- 发布源码提交/Tag `v0.6.1` 指向 `a271d79f1fae32c645973bba7a85727647ec5429`（`build: prepare v0.6.1 release`），包含校园网点选自动打开、窗口恢复、加载等待及邻近反馈修复。[GitHub Release](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.6.1) 与 [Gitee Release](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.6.1) 均为正式版，GitHub latest stable 已核验。
- Release/Debug 实际构建且各 29/29 CTest 通过；安装向导、中英独立 AppId 安装/升级/卸载、旧布局迁移及便携包回归通过。便携清单 67 文件、800×600 DIP 原生自检及七种图标尺寸通过；未替换用户正式安装或数据库。
- 两端五个附件名称、大小和 SHA-256 一致；GitHub 服务端 digest 核验，Gitee 逐个下载复核。两端分支、标签和发布源提交已读取核对；旧版附件及标签保留。
- 安装包 SHA-256：`26b1b2212865e55b669672f05adf16a8d0e7d2073a4a979acdbc6f9daf36cfc5`；便携 ZIP：`557e646a26bfa6a84565341d8daf1e976a59b0c96afce50aa319e01ce9d2c785`。
- 真实高校/学校官方接口、真实 OS 转换、长期后台资源及其他 DPI/刷新率仍待外部验收，已在中英发布说明记录；安装包未提供发行者代码签名，保持手动安装。发布凭据未写入项目文件或日志。

## 校园网点选入口修复（2026-11-06，开发构建）

- 定位 v0.6.0 点选入口：门户不存在时直接拒绝，加载期在显示窗口前检查 ready 并抛错；反馈在长列表底部，用户难以看到。现在自动打开已配置门户、恢复/置前窗口并移入 WebView 焦点，加载后再安装最新字段的点选请求，复用已登录页面且不重载。
- 点选提示及错误显示在对应按钮下方；等待配置保存完成后再打开，避免读取旧地址。关闭门户取消点击拦截，登录表单不进入点选，选择期间定时刷新不打断操作。
- Release/Debug 构建且相关 CTest 各 14/14 通过；最后增加配置保存等待后两配置相关 3/3 再次通过。真实 WebView2 本地门户覆盖初始化前请求、快速切换字段、隐藏/最小化/已关闭窗口恢复及不增加网页请求；前端覆盖邻近提示、原生就绪反馈、失败保存与失败点选。未访问真实学校账号，未修改用户数据库。
- 本轮仅提交开发修复，不更改 v0.6.0 Tag、已发布安装包或用户当前安装。

## v0.6.0 已发布（2026-11-06）

- 发布源码提交/Tag `v0.6.0` 指向 `059dfbb2540c77c47a81e11595bcefaaf773f860`（`build: prepare v0.6.0 release`）。[GitHub Release](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.6.0) 与 [Gitee Release](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.6.0) 均为正式版；GitHub 已核验为 latest stable。
- Release/Debug 实际构建且各 29/29 CTest 通过；安装向导、中英独立 AppId 安装/升级/卸载、旧布局迁移及便携包测试通过。便携清单 67 文件，800×600 DIP 原生自检和七种图标尺寸通过；测试未替换用户正式安装或数据库。
- 安装版、便携 ZIP、两个校验旁文件和 SHA256SUMS 共五个附件上传到两端，名称/大小/SHA-256 一致。GitHub 使用服务端 digest 核验，Gitee 逐个下载复核；两端分支及标签提交已读取核对。
- 安装包 SHA-256：`1737752c9b66d5e6742524ca16179fe5965d39950b248b56bd541858539a4494`；便携 ZIP：`8da9823d5c7e073e0a00d1464aa8860f5956fa4bb30b3002e32cc27d65124ad4`。
- 真实高校认证/学校官方接口、真实 OS 转换、长期后台资源及其他 DPI/刷新率仍待外部验收，已在中英 Release 说明明确。不提供发行者代码签名，不自动执行下载的安装包。发布凭据未写入项目文件或日志。

## 校园网后台同步与恢复补全（2026-11-06，开发构建）

- 已启用并确认规则后，门户关闭及主窗口到托盘改为隐藏门户并继续同步；正常应用重启恢复隐藏门户。禁用校园网或改变授权范围会释放旧门户。默认关闭时不创建可选浏览器；该功能使用一个额外的隔离 WebView2，页面切换资源数据不包含其后台开销。
- 锁屏/休眠分别追踪，重叠状态全部恢复后重新获取；导航/环境失败保留重试定时器，进程异常可重建。初始化及旧浏览器回调受生命周期代次保护。后台认证失败状态在重开主界面后仍可显示，旧门户候选不能污染新门户。
- 明确禁用 WebView2 密码自动保存及通用表单自动填充；配置、应用 SQLite、日志均不保存密码/Cookie/Token，浏览器会话由 WebView2 管理。原数据库 schema 和有效快照保留。
- Release/Debug 实际构建，相关 CTest 各 14/14 通过；最后生命周期/失败重试调整后两配置原生门户及后台集成各 2/2 再次通过。新增普通应用隔离集成测试覆盖启动隐藏同步落盘、禁用后零请求和过期登录保留快照；原生测试覆盖快速开关、关闭后的定时器消息、锁屏/休眠消息交叠及断开请求后恢复。没有操作真实 OS 会话/电源。
- 官方学校接口、真实高校认证、真实系统转换、长期后台资源和其他 DPI/刷新率仍未验收。不创建 Tag、Release 或发布安装包。

## 页面切换复用与回归（2026-11-06，开发构建）

- 切页立即展示目标内容，按七个页面保留 DOM/图表观察器/数据及草稿；配置/语言变化使旧缓存失效。未变化的数据刷新不重建页面；滚动在内容替换同一任务恢复，公共导航与工具栏保留，内容区 150 ms 淡入尊重减少动态效果。
- Release/Debug 构建成功；Release 28/28、Debug 相关 15/15 CTest 通过。最后加载提示与图表复用/错误上报自检调整后，两配置相关 9/9 再次通过。原生自检每轮七页共 28 次切换、21 次复用，验证草稿、筛选、图表重挂载绘制及无空 DOM 帧。
- 隔离实测 DOM 切换均值 3.37 ms、P95 5.20 ms；约 18.87 s / 44 点进程树采样 CPU 均值 0.83%、Private Bytes 峰值 414.66 MiB。含启动、布局自检和退出，不代表稳态开销或 GPU FPS，没有同条件旧版对照。详见 [回归记录](campus-navigation-validation.md)。
- 真实校园网、官方 API、系统锁屏/休眠、长期同步和其他 DPI/刷新率仍未验收；不创建 Tag、Release 或发布安装包。

## 校园网设置简化（2026-11-06，开发构建）

- 设置收敛为基础、五项概览、计费和默认折叠的高级设置；去掉重复字段模式/公式输入，兼容已保存的旧规则。候选自动预填，必须明确确认；计费参数自动保存不会确认未核对的网页候选，保存失败会阻止打开门户。
- 单价支持 GB/GiB，旧配置默认 GiB；免费额度优先消耗及账户余额用于流量需勾选确认。新增中英翻译、真实快照来源、同步/认证失效状态，不改变数据库 schema。
- Release/Debug 重建且相关 CTest 各 14/14 通过（含新增设置确认/失败流程）。800×600 中文 Deep Ocean、1600×900 英文 Pearl Mist 原生自检通过并实际查看校园网截图；每次自检还遍历双语、双主题和七个页面检查横向溢出。已修复截图发现的中文管道转码问题。
- 未验证真实高校认证、官方接口、长期同步及其他显示器 DPI；本机自检使用隔离目录，未读取用户数据库。未创建 Tag、Release 或发布安装包。

## 校园网可靠性修复（2026-11-06，开发构建）

- 修复普通剩余/套餐总量被当作免费额度、总已用被重复计费；缺少免费字段或账期时保持未知。修复千位分隔和小写二进制单位、隐藏字段、登录页及过期异步扫描校验。
- 支持全部 11 个映射字段同步；重新识别前立即加载已保存规则；定时同步重新请求已配置的无查询参数 GET 地址，避免只读缓存 DOM，不重放登录 POST。
- Release/Debug 均构建成功；Release 27/27 CTest、Debug 相关 13/13 通过。最后增加规则代次防护后，Release 重建且校园网 4/4 回归通过。真实 WebView2 本地门户验证规则切换和服务端余额变化重新获取。未修改数据库 schema 或真实用户数据。
- 未接入真实高校账号及学校官方 API；真实认证、长期同步和系统锁屏/休眠仍待外部验收。未创建 Tag、Release 或新发布安装包。

## 校园网字段计算与页面切换优化（2026-11-06）

- 校园网字段扩展为余额、免费总额度、免费剩余、已用免费、可消费余额、付费已用、总已用、剩余、额度、费用和计费周期。每个字段支持自动识别、网页映射、手动输入、受限公式及不使用，旧选择器规则自动归一化为自动模式。
- 手动配置和公式保存在按门户规则中，不参与网页扫描覆盖。公式只解析数字、字段名、括号和受限函数；新增免费剩余、资金可用流量、总可用流量、真实/估算费用及可信进度计算，单价为零、缺字段、循环引用或除零时保持未知。
- 手动流量可按账期设置重新确认；支持 B/KB/MB/GB/KiB/MiB/GiB。门户真实值、手动值、公式值、本地计算值分别标注。
- 页面切换根因是渲染前先清空共享内容区。现在页面内容先在离屏容器完成构建和事件绑定，再单次替换内容区，并恢复各页面滚动位置；WebView2、侧边栏和顶部公共组件不重建。
- 新增自动识别模式、三种 DOM、手动/公式、单位、账期、零单价、除零、循环引用、旧规则兼容、门户快照和原子页面替换测试。Release/Debug 实际构建且各 27/27 CTest 通过；真实 WebView2 模拟门户及 1600×900 Settings/Dashboard/Network 自检通过。
- `v0.5.0` 发布提交/Tag 为 `90db099715984060cdf11f41493b7fb3b074cce4`；[GitHub Release](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.5.0) 与 [Gitee Release](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.5.0) 均为正式版。五个附件已上传，Gitee 附件逐个下载复核 SHA-256。
- 安装包 SHA-256 `ac87b1869dd78903b35c79955e606c260e9a91f1af1e5fd8c84e88ca70d61634`；便携 ZIP SHA-256 `2275c6ca3ee58edf037f12adeebb41f3c171d20eaf24cd8bd6ad1c2289e9abde`。发布工具后续修复 `e44dbe8` 已要求 Gitee 更新携带 tag_name/name/body，当前双仓库 main 指向该提交。

## 0.4.0 通用校园网门户（2026-11-06）

- 新增可选 Campus Portal 模块：默认关闭；独立 WebView2 登录窗口、配置域名导航限制、权限拒绝、锁屏/休眠恢复和窗口关闭释放。配置与规则只保存门户地址、允许域名、选择器、单位、刷新间隔、单价和状态，不保存密码、Cookie、Token、完整页面或查询参数。
- 通用 DOM 引擎支持中英文关键词、表格、邻近字段、aria/class/id、动态页有限重试、置信度与冲突提示；字节统一聚合为原始字节，金额与计费周期分开。低置信度结果必须由用户确认，改版时旧映射不会被自动覆盖，并支持网页元素点选。
- 规则按门户保存，支持更新和删除。Dashboard/Network 显示真实门户字段、未知状态、门户费用与本地估算；Schema v7 保存结构化快照，v6→v7 迁移前一致性备份，清除数据会同时清理门户快照。
- Release/Debug 实际构建且各 25/25 CTest 通过。新增 13 项 C++ 存储/迁移/协议检查、三种模拟 DOM 及单位/歧义/登录空页/手动点选/改版测试，并通过真实 WebView2 + 本地模拟 HTTP 门户完成加载、六字段识别、候选回传和手动选择。
- 未访问真实高校账号；真实学校登录、验证码、MFA、改版、长时间刷新、门户计费一致性及其他 Windows 环境仍需用户授权后人工验收。自动刷新仅在用户打开的门户窗口存在时运行，关闭窗口后不保留后台 WebView2。
- 发布提交/Tag 均为 `0912f7271559026c33ca69cff8744250540ada60`；[GitHub Release](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.4.0) 与 [Gitee Release](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.4.0) 均为正式版，五个附件已核验。安装包 SHA-256 `2dffacdb8182a3a8b27701f518013765cf43ba86e4f4e458008611bd362d2518`，便携 ZIP SHA-256 `7a773dd634f39c5728b33d34bb2d02cb7bd7c909911ef8edfda6e0fd7560ae04`。
- Gitee 公共 API 发生限流后，使用已配置令牌的认证头完成 Release 与附件上传并逐项下载核验；后续提交 `0f64ece` 已让发布脚本默认改用认证头，避免令牌进入 URL。当前双仓库 `main` 指向该发布工具修复，`v0.4.0` Tag 保留经验证的应用源码提交。

## 0.3.0-rc5 发布准备（2026-11-06）

- 用户要求发布包含会话恢复与持久化修复的安装包。因 rc4 已发布且附件不可覆盖，版本递增为 rc5；包含 rc4 之后的发布脚本修复与 `e5511df` 持久化修复。
- 安装器注册标识改为可由构建参数覆盖：正式安装保留原 AppId，生命周期自动测试使用独立 AppId，避免替换当前机器上已安装的 rc4 及其数据。交互向导测试只打开和取消私有安装器进程，不写入正式注册。
- Release/Debug 实际构建且各 22/22 CTest 通过；双语向导、独立 AppId 安装/运行中升级/卸载保留/重装、旧外置数据迁移与非空目标保护、63 文件便携清单、800×600 DIP 自检及七种图标尺寸通过。首次安装器回归发现升级夹具残留 v6 回执表，修正为真正 v1 夹具后完整重跑通过。
- 发布源码及标签提交为 `0c1598be6775fc0d244187dbf02d9db98b893991`，[GitHub](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.3.0-rc5) 与 [Gitee](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.3.0-rc5) 均已发布预发布版及四个附件。首次 GitHub 上传发生网络中断，重试成功；最终两端分支和 Tag 提交一致，附件名称、大小和 SHA-256 已复核。
- 安装包 `build/release/PulseTrace-Setup-v0.3.0-rc5-x64.exe` SHA-256 `5c435a0506c2ea089eea9a41f0daede8c361ad6e9f193e49b810807b971ba119`；便携 ZIP `build/release/PulseTrace-v0.3.0-rc5-x64.zip` SHA-256 `c7fd2ab853eee6e8db197969236d2a51b2f650fcdbff48f2ed9434473cbc23d5`。
- 当前机器正式安装仍为 rc4，未自动升级或修改其 `data`。真实锁屏、休眠、注销、重启及长时间硬件验收仍未执行。

## 会话恢复与持久化紧急修复（2026-11-06，开发构建）

- 暂停其他开发。独立夹具先复现：5 ms 的 UTC/单调时钟偏差产生 60,005 ms 分钟桶，触发应用时长约束；SQLite 外部写锁使旧 worker 永久关闭监测。保存失败取消退出时，旧代码已停止核心。旧日志缺少 SQLite 原始码，不能断言用户当时的具体磁盘故障。
- 修复单调时间分桶，保留原约束。跨模块原子事务、幂等回执及 pending 聚合快照确保失败保留数据、恢复后补存。主库、归档、恢复、查询及采集异常分别显示；设置和重试可用。输入交接队列保留挂起前的未交接桶，水平滚轮净量为零也保存。
- Schema v5 → v6 仅新增提交回执，迁移前 SQLite Online Backup，原数据保留；清空操作写回执墓碑，避免残留快照复活。降级使用兼容备份。本轮未改版本、Tag、已发布安装包或用户安装。
- 独立 Raw Input 窗口处理会话/电源/结束会话，按需恢复注册且保留计数。唤醒重建网络差分基线；应用使用通知在既有定时器内重试初始注册失败；暂停响应前排空已接受网络缓冲，避免暂停后快照变化；失败退出取消后保持核心运行。数据目录文件锁阻止其他登录会话/副本同时写同一目录。
- Release/Debug 实际构建，各 22/22 CTest 通过；新增恢复 133 项、前端故障 17 项、应用使用 62 项、原产品 91 项及全部既有测试通过。覆盖 BUSY、受控 READONLY/FULL/IOERR、异常终止重放、备份迁移、取消失败退出与路径故障恢复。详见 [恢复说明](persistence-recovery.md)。
- 用户库只读 quick_check=ok、schema=5，主文件前后字节未变。可恢复已提交 SQLite/WAL 和完整 pending 快照；旧版已丢失的内存数据不可追溯，尚未落盘尾部及主库/快照同时不可写仍可能丢失。
- 未执行真实锁屏、休眠、注销或重启；自动化只给测试自身窗口发送消息。下一项为隔离目录的真实 OS 转换、长时间硬件验收。部署前备份，本轮不自动替换已安装 RC4。

## 0.3.0-rc4 已发布：默认安装目录（2026-11-06）

- 用户明确授权将新安装默认目录改为 D:\Program Files (x86)\PulseTrace，并重新发布；按现有不可覆盖已发布附件的规则递增为 0.3.0-rc4，保留 rc3 及其历史附件。程序继续为 x64，升级沿用原安装位置，data 跟随实际安装目录；D 不存在的回退、权限检查及中英双语逻辑不变。
- 发布源码 c4328895b15a97c5ac482620129783e28be6e98f，GitHub/Gitee 的 v0.3.0-rc4 标签均指向它。[GitHub](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.3.0-rc4) / [Gitee](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.3.0-rc4) 均已发布，四个附件及版本/提交/更新说明已核对；GitHub 使用服务端 SHA-256，Gitee 上传后逐个下载核对 SHA-256。旧 rc3 附件未覆盖。
- Release/Debug 实际构建且各 20/20 CTest 通过；中英文真实向导确认新默认路径、返回重选、data 预览及取消。隔离中英安装/运行中升级/卸载保留/重装、程序只读与 data 可写、旧外置数据迁移及已占用目标保护通过。便携 ZIP 的 63 项文件清单、800×600 DIP 真实界面及图标测试通过。不修改用户当前安装或数据库；受保护默认目录的提升权限安装、D 盘缺失和其他系统仍非本轮实际环境验收。
- 本地安装包 build/release/PulseTrace-Setup-v0.3.0-rc4-x64.exe（SHA-256 c50c007e8b98b113e9ecd9296f5ed561dc2f23d4f9db82adef8b4663bfc31257）；便携 ZIP build/release/PulseTrace-v0.3.0-rc4-x64.zip（7d18a77d15bc46cb0545bc2b632afdffd70b7aed2649925f8d0673aebd0acb79）。绑定源码/资产的验证报告及发布回执留在忽略目录 build/release，不提交构建产物或个人数据。
- Gitee 首次在附件上传及哈希通过后，对已为 true 的预发布状态再次 PATCH 返回 406；公开 API 复核实际发布状态/源码/中文说明和附件均正确，原始错误保留于回执，最终核验记录为 publish-v0.3.0-rc4-verified.json。发布脚本改为先验证身份与当前状态，仅必要时写入并再次读取确认；9 项离线回归、12 项只读发布计划测试及真实 Gitee 无令牌只读确认通过。此次脚本修复不替换已发布附件或移动标签。

## 月度归档恢复性能优化（2026-11-06）

- 以隔离 14 天/两个月库/60,480 counts 行及 20,160 条协议记录为基准先测，再将恢复期间的月库连接改为最多复用一个、JSON 改为每月完成后发布一次。普通保存路径不变，事务及绝对 UPSERT 不变，不新增线程。
- 同条件三轮均值：首次恢复墙钟 2301.44→668.21 ms、进程 CPU 时间 2244.79→604.17 ms；重复恢复 3349.38→607.32 ms、3333.33→604.17 ms。重复恢复 IO WriteTransfer 40,312→2,371 B；不是物理磁盘写入。完整方法、内存口径及范围在 performance.md，原始证据仅留 build/archive-perf-1793927863644。
- 新增可显式运行的 monthly_recovery_benchmark，不进入默认 CTest/安装包；每次都核对汇总相等。故障及重试测试验证跨月失败保留前批、重复恢复不重复、已从主库清除的历史月仍发布。Release/Debug 构建及各 20/20 CTest 实际通过，月库共 36 项；首次新增目标先补 CMake 配置再编译，未忽略构建错误。
- 已完成本次代码审查定位的两项可复现问题，现有界面及配置未重做。后续优先在可提供的受控权限/设备条件下完成下列外部验收；当前不自动修改系统、用户安装、驱动、Clash 或发布签名，也不创建 Release。

## IP 统计来源与口径隔离修复（2026-11-06）

- 恢复时工作区干净，已实现的界面、任务栏、更新提示和 README 不重复开发。独立夹具复现了真实缺陷：CoreService 在 SQL 已按来源/口径分组之后，再按时间桶/接口合并；月库跨月累加也未验证来源一致性。
- 查询和实时快照去重均保留时间桶、接口、来源、字节口径。趋势直接取带身份的 protocol_samples，拒绝不同来源/口径混合及无有效观察的桶；不再从丢失来源的通用计数反推曲线。
- 单日、单月及跨月汇总在口径不兼容时返回 has_ip=false、incomparable_bases，四项 IP 字节为 null；网卡总量及原始分项记录保留。仅拒绝包的诊断记录不会改变有效字节的口径。月度 JSON 缓存格式升为 2，旧缓存从原 SQLite 重建，不改数据库 Schema、不删除数据。日历与月库界面区分口径异常和无观察，两种语言复用现有提示。
- 新测试先实际复现失败，再验证修复。Release/Debug 完整构建及各 20/20 CTest 通过；新增前端断言后两套相关 CTest 各 3/3 再通过。前端累计 18,897 项、产品 91 项、月库 31 项，覆盖分钟/小时/日、同桶异源、跨月异口径、原始记录保留及旧缓存重建。真实 Release Network 自检通过七页、双语双主题、消息桥及两次关闭/释放/重开，最终核心/SQLite/托盘和 WebView2 进程组正常退出；证据仅留 build/protocol-ui-1793927731443。
- 未变更采集算法、用户配置、SQLite Schema、WebView2 生命周期及产品布局；物理 IP 抓包独立对照、权限、其他系统/真实多屏/长时间硬件验证仍受外部条件限制。后续归档恢复已按上节完成隔离基准与优化。

## 上轮已完成：界面、任务栏及 README

- 已按独立任务提交并同步：鼠标可视化、全部历史默认范围、网络自然月热力图、每次打开界面更新提示、极简启动、Network 概览/折叠/分页、任务栏样式和安全偏移、Settings 六组。源版本保持 0.3.0-rc3，未覆盖已发布候选版附件。
- 当前 Release/Debug 均实际构建并通过各 20/20 CTest，后续相关增量修改分别重测；鼠标/Network/Settings 的实际 WebView2、自定义日历 61 秒静置、更新弹窗受控元数据、折叠及分页、单位保存/换算均通过。Network/Settings 五档 DIP 尺寸、双语双主题通过；任务栏资源/模拟 DPI 共 202 项，两套构建通过。真实任务栏可见/父窗口/透明背景对照/命中通过，测试实例安全退出，用户已有实例未操作。
- README 中英同步，六张用户明确要求的产品图使用当前 Release、独立空数据及暂停模式；仅这些经过检查的公开产品图进入仓库，原始桌面/诊断截图、数据库、配置、进程样本和日志仍留在 build。鼠标只调整已有自检的截图滚动位置，不改变正常界面。
- 新性能样本在刷新竞态修复后重测，对应 d414ecf，三组各 45 秒；后台/窗口（含 WebView2）/任务栏 CPU 0.039/0.111/0.022%，Private Bytes 8.54/262.10/9.20 MiB，完整口径在 docs/performance.md。程序清单 11.07 MiB 不含卸载器/Runtime/data，当前完整安装体积未测。未宣称优化收益或长期内存上限。
- 剩余均为外部或人工验收：Windows 10/其他版本、真实多屏和其他系统 DPI/刷新率、TranslucentTB 各模式、Explorer 真正重启、锁屏/睡眠/注销及长时间硬件输入/网络对照；ETW 全进程权限和物理 IP 独立参考未解决；发布者签名未配置，下载仍手动安装。未来正式打包需明确发布授权并使用新版本，保留当前 RC3 标签/附件和用户数据。


## 范围/页面切换的异步响应修复

- 新增视图代数，页面、已提交范围或月份变化后丢弃旧查询结果及其错误；进行中的显式刷新合并为一次后续刷新，不丢失用户最后一次查询。无数据库或采集变更。
- 新增可控延迟的真实 refresh 函数测试，验证旧数据不绘制、最新查询被执行，以及旧失败不覆盖新结果。测试夹具初次遗漏 DOM 查询 stub，已修正并重测，未删失败断言。Release/Debug 构建及各 20/20 CTest 通过。

## Settings 分组

- 现有设置按常规、监测、任务栏、数据、更新、关于六组排列，提供跳转入口；应用使用高级选项及诊断可折叠。语言、主题、自启动、采集/保留、任务栏样式、备份/导出/清理、更新源和版本功能均保留。数据备份反馈移到数据组，各组保存反馈就近可见。
- Release 构建及 19/19 CTest 通过；五个指定 DIP 尺寸的真实 Settings 自检（含七页、两主题、两语言、六组及样式保存）通过，截图 build/settings-responsive-1793910822063 已检查。没有数据库/监测/安装器改动。
- 后续：最终 Debug 回归、当前 Release 开发构建性能实测，以及 README/安全截图同步；不重新发布或覆盖 RC3。

## 任务栏网速样式与定位

- 新增四种系统字体、8–12pt 字号、自动/B/s/KiB/s/MiB/s、0–3 位小数、上传/下载箭头色和 DIP 偏移，设置实时预览并在改变时保存，可恢复样式默认值；旧配置补默认值，不改监测启动策略。数字按固定单位实际换算、右对齐，宽度只依赖样式而不依赖流量位数。
- 原有任务栏子窗口、逐像素透明、点击与托盘生命周期保持。IPC 升级为 v4，主程序和 helper 必须配套部署。位置越界/遮挡拒绝嵌入，悬浮位置限制在工作区；不调整 Explorer。几何未变时不重复 SetWindowPos。GDI 字体/位图/DC 随样式变化正确恢复和释放。
- Release/Debug 构建及适用 CTest 通过；新增配置夹具起初遗漏目录创建导致测试失败，已修正并重测。两种构建各 202 项几何/IPC/透明/五档 DPI/GDI 检查，另有原生/前端单位换算及配置重启保存、非法参数拒绝测试。真实 Settings 800×600/1024×768 DIP 及单位修改不重启采集验证通过。
- 独立后台实例使用真实网速、Consolas/KiB/s/两位精度/水平 -180 DIP：真实 Shell_TrayWnd 父子关系和屏幕可见验证通过，透明背景与底层任务栏 18/18 像素一致、文字交互命中通过；证据 build/widget-style-live-1793910518615。旧用户进程未操作，25 秒后测试实例及 helper 自行安全退出。实际 DPI=125%，未切换系统主题/多屏或 TranslucentTB 模式，仍需人工覆盖。

## Network 信息分层与详情收纳

- 顺序为所选范围累计概览、当前接口 IPv4/IPv6 四项、明确标注的实时速率、趋势/月度日历、排行，最后为月度归档/接口/连接/诊断折叠区。四项固定 4 列或 2×2，统一卡片高度；未改 Dashboard。
- 新增共享折叠状态和每页 25 行表格；排行默认展示前五条，余项可展开，“全部”每页最多 100 条。过滤、分页和展开状态保留；相同排行结果不重复重建 DOM，重要异常及质量摘要始终可见。
- Release 19/19 CTest 通过；17 项排行过滤/分页测试及实际 WebView2 折叠重建、翻页和 DOM 行数上限通过。800×600、1024×768、1280×800、1600×900、1920×1080 DIP 均跑过七页、双主题和双语渲染；截图 build/network-responsive-1793910151102 已检查，当前实际 DPI=125%，其他硬件 DPI 仍待验证。

## 极简启动及本轮回归

- Win32 初始化绘制与 WebView2 本地首屏统一深海蓝，中央仅显示 PulseTrace；移除原加载说明，无动画、无计时延迟。成功进入真实 Dashboard，失败仍显示现有诊断及托盘重试机制。临时 GDI 字体在绘制后恢复并释放。
- Release/Debug 实际构建并各通过 19/19 CTest；原生启动绘制最终修改后两种配置再次通过 WebView2 生命周期测试。隔离副本缺少 WebView2Loader.dll 的真实失败测试正常提示并安全关闭核心。不同显示硬件上的启动闪屏仍需人工观察。
- 已完成鼠标可视化、全部数据默认范围、Network 月度热力图、界面打开更新提示和极简启动。接续用户新要求：Network 信息分层/折叠分页、任务栏字体/单位/位置设置、Settings 分组与 README/真实截图更新；保留现有 Dashboard。

## 界面打开时的更新提示

- 首次打开和托盘重开/恢复可见时通过现有异步 UpdateService 检查；复用已有进行中的检查，下载期间不发起新检查，无新采集任务或线程。仅发现新版弹出详情，网络失败不打断界面；隐藏/销毁取消前端轮询并忽略旧响应。
- 同一轮检查只显示一次，立即更新使用原有下载、SHA-256/PE/签名验证；未配置可信签名的安装包仍只允许用户手动安装，不增加静默执行路径。
- Release 19/19 CTest（新增更新提示生命周期测试）通过，9 项并发/隐藏/重开/无更新/离线测试通过；真实 800×600 DIP WebView2 受控元数据弹窗显示、文本转义、尺寸及取消/释放通过，未触发下载或公网更新安装。实际新版本发布后的提示/安装链路仍需随下一次发布验收。

## Network 月度流量热力图

- 新增只在 Network 显示的自然月日历热力图，每列一周、每行星期，支持全部接口字节/IPv4/IPv6及上传/下载/总量。使用已有月度 SQLite、固定归档时区和 SQL 聚合；不将主库、TUN 与物理出口重复相加。
- 不存在的月档只返回缺失日，不创建空数据库；已观察零值、部分时段、丢失和不兼容统计口径分别处理，Tooltip 给出准确 B 值。仅显示已持久化数据，随刷盘更新，缓存避免每次前端刷新重查。
- Release 构建及 18/18 CTest 通过；新增闰年/日历位置/跨月/重试去重/缺失及零值/部分覆盖测试。真实 WebView2 Network、双语双主题七页布局及两轮托盘关闭重开通过，截图留在 build/traffic-calendar-ui-*。物理 IP 采集独立对照限制保持原状。

## 全部数据默认范围

- 六个统计页面首次进入均选择全部数据，页面间保留各自已选范围；月度累计默认全部月份。from=0 作为受验证的全部历史查询标记，自定义范围仍限制 366 天，查询结果容量保护不变。
- 根据保存历史跨度自动选择分钟/小时/日粒度，应用使用时长在 SQL 端聚合并正确叠加未刷盘快照；未修改 Schema、原始计数、保留策略或采集逻辑。
- Release 18/18 CTest 通过，新增旧历史范围、协议验证、应用使用聚合和图表粒度边界测试。实际 --self-test-picker 完成 61 秒静置、实时刷新、月份/时分修改、暂停恢复、取消/确认/Esc 和两轮关闭重开。首次验证暴露新增自检局部变量遮蔽，已修复并完整重测通过。最终 Debug 回归随本轮后续记录。

## 鼠标可视化

- 新增二维 SVG 鼠标与真实点击占比排行，复用 Arctic 连续映射；Mouse4=后退、Mouse5=前进，未修改 Raw Input。零次数与无观测分别渲染。两主题和中英即时切换均使用同一数据源。
- 新增聚合/占比/缺失状态测试；Release 构建及 18/18 CTest 通过，实际 WebView2 鼠标页、七页双语双主题无溢出、托盘关闭重开自检通过。截图仅留在忽略的 build/mouse-visual-verified-*，未提交。
- 后续：全部数据默认范围、Network 月度日历热力图、界面打开更新提示和极简启动。

## v0.3.0-rc3 双源发布

- 发布源提交 `4469489a6b13a7608731ce017bfe0d301c82b3d9`，两端 `v0.3.0-rc3` 标签均指向该提交；[GitHub](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.3.0-rc3) 与 [Gitee](https://gitee.com/zhangchenxuv/pulse-trace/releases/tag/v0.3.0-rc3) 均为候选版，安装 EXE、便携 ZIP 及两个 SHA-256 附件已上传。GitHub 服务器 digest 匹配；Gitee 四个附件已独立下载核对 SHA-256。
- Release/Debug 各 18/18 CTest，中英真实向导启动/返回/取消、安装/运行中升级/卸载保留/重装、旧版独立目录迁移（含非空目标保护）、55 文件便携清单、解压运行和七种 EXE 图标尺寸通过。绑定源树及附件哈希的记录在 `build/release/v0.3.0-rc3-public/validation-v0.3.0-rc3.json`。
- 发布测试发现旧版夹具只降低主库版本、却残留新表及 v5 月档；已修正所有受控数据库的真实 v1 结构，并将验证改为只读，保持源库哈希不变。故障记录保留；一个暂停且数据库已无占用的隔离旧测试进程在一致性备份后清理，用户实际运行实例未操作。最终完整发布验证通过，未放宽生产迁移保护。
- GitHub 一度返回服务端 commit_refs_rules 拒绝，有限重试后正常推送；Gitee multipart 表单内的令牌不被上传端点识别，改用已实测的 OAuth query 鉴权完成续传。发布工具同步修复鉴权并对异常日志脱敏。凭据仅在进程内使用，未保存到源码、配置或文件。
- 安装包 SHA-256 `b0642ce7fa1c2db999900c6da73e46e6fbf1e48d1686d6e0d770323007d235e5`；ZIP `758c6d25a25369c16f99e753b4a01a58801ae65589ef965f2f26503e4efa0442`。安装身份签名、其他系统/DPI、多屏、真实锁屏/睡眠/长期运行和网络独立对照仍待验收，详见 [发行说明](releases/v0.3.0-rc3.md)。

## 托盘注册恢复（2026-11-05）

- 回归曾实测“Tray unavailable; keeping window visible”，同一时段观察到 Explorer 重启。代码只有一次 NIM_ADD，失败后不重试；重复注册也会把原成功状态改为失败。现在先 MODIFY、后 ADD，缺失时每五秒重试，关闭到托盘前立即尝试恢复；退出阶段不重新添加图标。没有改变监测、数据路径或窗口关闭的安全回退。
- Release/Debug 实际构建并各通过 **18/18 CTest**（`build/tray-recovery-{build,ctest}-{release,debug}.log`）。原生自检真正删除本实例图标并恢复、重复注册，再验证隐藏/浏览器退出/重开及完全退出；没有重启 Explorer 或删除其他程序图标。
- 当前已完成静态交互精简、Pearl Mist、应用使用统计、已测格式化优化与 DPI 重绘修复、托盘恢复。剩余为外部验收/权限：受控前台激活、真实锁屏/睡眠/注销与多屏/其他 DPI、长时间和真实输入硬件、ETW 全进程权限、独立物理流量对照、可信安装签名及 Gitee Release API。普通 Git 同步正常；本轮不创建 Tag、发布 Release 或覆盖已有安装附件。

## 性能与 DPI 接续（2026-11-05）

- 测量后保留双语数字格式缓存：20,000 次格式化七轮中位数 504.27→15.73 ms，校验和相同。共享轻量尺寸观察器处理 DPR 更新、隐藏/恢复和待执行帧回收；不改变采样、统计或图表数据。第一版统一 RAF 延迟方案未验证收益，已撤回。
- 实际执行前/后/最终五场景资源测量、窗口交替与单项复测。最终窗口 CPU 0.104%、Private Bytes 246.27 MiB（含 WebView2）；前值 0.113%、242.31 MiB。短测波动明显，不宣称整体 CPU/内存降低或物理磁盘优化；滚动 RAF p95 8.4→8.5 ms，不等于 GPU FPS。数据、方法及所有限制见 [performance-continuation.md](performance-continuation.md)。
- Release/Debug 构建、18 项 CTest 回归；Release 曾因 Explorer 同时重启而托盘不可用，独立复测通过，保留失败日志。最终 40 项渲染检查及前端相关 8 项在两种配置再次通过；退出无观测子进程残留。托盘注册恢复已在后续独立修复，见上。

## 应用使用统计（2026-11-05）

- 新增独立 AppUsageMonitor：前台 WinEvent、会话/电源通知和每秒检查；单调时钟结算，输入空闲阈值默认 120 秒，停留/活跃分列。创建时间与存活进程句柄检查、同 EXE 聚合、未知归属、排除应用、暂停/锁屏/睡眠与异常时钟缺口处理。只保留分钟聚合，无标题、文档、URL 或切换日志。
- Schema v5 Online Backup + 事务迁移，旧数据/月档/未知配置保留；批量 UPSERT、独立保留期、CSV、全局清除与退出重试。双语使用统计页、Top 10/分页全部、活跃/停留排序、日/小时明细、今日和最近七天趋势；时间筛选新增本周/本月。设置支持启停、阈值、排除列表及图标。
- Release/Debug 实际构建及各 17/17 CTest 通过（`build/usage-{build,ctest}-{release,debug}.log`）；52 项新增时间模型/存储/真实桥接检查、8 项前端聚合检查、2,763 项双语检查。旧排名迁移夹具曾保留不属于 v3 的新表导致失败，已修正夹具后完整复测通过，没有放宽实际迁移保护。
- 原生七页×两语言×两主题、使用页布局、日期编辑、关闭到托盘/浏览器释放/重开通过；1024×768、1280×800 DIP 截图已检查，真实前台应用和图标确实显示（隔离 `build/usage-live-ui-1793892192022`）。不公开这些记录或截图。
- 外部限制：受控双应用工具被 Windows 拒绝前台激活，失败保留，未宣称完整归属验收。真实锁屏/休眠/注销、多进程/PID 复用压力及长时间资源仍待人工验证。详细行为、复测工具和限制见 [app-usage.md](app-usage.md)。接续性能任务先建立同条件基准，不发布未经验证的安装包。

## Pearl Mist（2026-11-05）

- 现有 `light` 偏好升级为 Pearl Mist 奶白/浅紫灰主题，`dark` 保留 Deep Ocean；无需配置迁移或改数据库。主题选择即时生效并单独持久化，跟随系统逻辑保留；原生标题栏和 WebView2 背景同步。任务栏材质逻辑未修改。
- 图表、日期控件、表格和所有页面复用主题变量，Arctic 算法不变；文字/交互最小对比度 4.69:1（18,870 项前端检查），2,608 项双语检查通过。
- Release/Debug 构建和各 15/15 CTest 通过。两语言×深浅主题六页原生布局及切换不改变监测 session 检查通过；实际 1280×800 DIP/125% DPI 截图已查看，位于 `build/pearl-ui-1793891439155/{light,dark}/logs/selftest-window-dashboard.png`，不提交私人测试目录。更多 DPI、Windows 系统主题实际切换仍待人工验收。

## 恢复开发与待办（2026-11-05）

- 已核对干净工作区与实际源码：透明任务栏、双语、日期选择器、安装目录迁移、流量排行均已实现；不重复开发。独立抓包、更多 DPI/系统、长时间硬件验收及 Gitee Release API 权限仍属外部限制。
- 静态界面文字采用组件级不可选择样式，输入/日期编辑、下拉框、表格、代码和显式可复制区域保留选择；删除顶部英文副标题与侧栏隐私短句的节点及专用留白，详细隐私说明保留。
- Release 增量构建、现有 15 项 CTest（删除副标题后同步移除其失效色彩 token 断言，失败项复测通过）；原生 800×600 DIP WebView2 自检通过两语言/深浅主题六页布局、编辑选择、日期点击与输入、选择控件及关闭/释放/重开。证据 `build/static-ui-1793891260275`，不提交截图或数据。真实鼠标拖选及原生下拉弹出视觉仍需人工检查。
- 此段为恢复时核对结果：当时 AppUsageMonitor 和 Pearl Mist 尚缺，现已接续实现，见上。剩余性能优化需先建立同条件基准，禁止把已有资源测量当优化成果。

## README、许可与实测（2026-11-05）

- 中英 README 同步精简为七部分，增加 Codex/GPT-6 可核实说明、自有材料 MIT 与第三方许可范围；补齐 MinGW-w64 静态运行库的原始声明及便携/安装分发入口。未改 C++ 核心，复用 `14f4f1f` 的 Release/Debug 各 15/15 CTest；本轮实际编译 Inno、隔离安装、校验许可文件并安全卸载，不发布新 Release。
- 三组真实 45 秒 Release 测量：整机 CPU 0.031%/0.095%/0.049%，Private Bytes 8.30/261.07/9.38 MiB，分别为后台托盘/打开界面含子进程/后台任务栏。工作集分列，未混用。安装程序文件实际 17.39 MiB，首次 UI 后隔离 data 10.72 MiB。细节及边界见 [performance.md](performance.md)。
- 三张原生页面统一 1600×900 DIP 与一张真实嵌入组件局部截图，均为当前 Release 构建的空目录暂停状态，已检查无个人内容；用户本轮明确要求发布这些审查过的截图。原始运行数据/日志留在忽略的 `build/readme-review-1793880016626`，只提交资源汇总和四张 PNG。中英相对链接、数值一致性、PNG 元数据与许可分发检查见 `tests/readme_docs_tests.cjs`。

## 最新开发：应用与连接域名流量排行（2026-11-05）

- Network 页加入中英双榜、来源/协议族/排序/搜索/前 5、10、20、全部及当前采样速率；只用真实数据，无演示填充。Mihomo 与域名记录均显式启用；Windows 进程 ETW 为可选来源。原物理接口统计独立，不累加三个来源。
- 后台两秒回环 API 采样、DPAPI 凭据、暂停与在途样本失效、PID 生命周期检查、稳定 EXE 聚合、未知域名、重置/缺口/关闭尾量质量标记；Schema v4 在线备份迁移和批量 UPSERT，保留旧数据及月档。清除同步丢弃对应待重试快照，防止退出时恢复已清除的数据。
- Release/Debug 实际构建、各 15/15 CTest，通过 85 项排行模型/数据库/回环 HTTP 检查、16 项前端筛选检查、2,598 项双语资源检查；全部原键鼠、物理网络、月档、更新、WebView2 回归保留。最终日志 `build/ranking-ctest-{release,debug}-verified.log`。此前 Debug 的原生“关闭立即隐藏”断言有一次失败，独立及全套复跑均通过；保留 `build/ranking-ctest-debug-final.log` 和 `ranking-debug-desktop-recheck.log`，未改写生命周期来隐藏失败，仍需留意真实窗口交互时序。
- 已安装的 Mihomo v1.19.33 独立回环实例验证 TCP/UDP IPv4/IPv6、两个 node 进程同路径聚合、DIRECT、域名与未知目标；没有读写现有 Clash 配置/凭据或更改 TUN/代理/路由。真实 Network 页两次释放重开、安全退出通过。TCP+UDP 参考 295141/426262 B，观测 295141/385302 B，下载未观测尾量 40960 B；保持采样不完整，未宣称完整准确。
- 六页面×两语言×深浅色、排行 app/domain×All/v4/v6 RPC/DOM、五种尺寸 800×600、1024×768、1280×800、1600×900、1920×1080 DIP（当前 125% DPI）及额外浅色 Network 窗口均通过。截图/结果：`build/ranking-ui-final-1793878909665`；真实采样 UI：`build/mihomo-ranking-controlled-1793878599476/ui/logs`；UDP 证据：`build/mihomo-ranking-controlled-1793878741399/summary.json`。截图、凭据、数据不提交。
- 十秒 64,735 快照×32 连接压力重放计数相符，热身后/结束 Private Bytes 均 1,212,416；约 12 秒独立 provider CPU 0.13% 单核、Private Bytes 峰值 2,514,944。范围和口径见[使用与实测](traffic-rankings.md)，不把压力 CPU 或短测当长期后台承诺。
- 补充真实双应用：Node 的两个进程保持一个身份，同时 PowerShell 独立为第二个身份；TCP/UDP 双向传输和原生双榜查询/关闭重开通过。证据 `build/mihomo-ranking-controlled-1793879557540/summary.json`，脚本支持 `--multi-app`。
- 外部限制：当前 ETW StartTrace=0、EnableTraceEx2=5（拒绝访问）；没有自动提权辅助服务，不宣称 Windows 全进程字节采集验收。更多应用/共享服务、QUIC、现有 Clash TUN 开关/实际代理出口、独立抓包、高吞吐和 24/72 小时仍待验收。未扫描控制端口、读取第三方凭据或自动产生公网测试流量。
- 本轮只交付开发构建 `build/llvm-release/PulseTrace.exe` 和源码提交双仓同步，不创建 Tag/Release，不覆盖已发布 RC2 附件。后续任务优先处理已获授权环境中的 ETW 采集参考与短连接尾量能力，避免将 Mihomo 采样下界当物理计费。

当前：**0.3.0-rc2 / Windows x64 候选版**（2026-11-05）。任务栏实际可见性、中英双语、安装目录/data 统一和安装器启动修复已按功能提交。用户已明确授权本版双源 Release；实际发布结果以发布回执和远程附件核验为准。

## 最新：透明任务栏修复

- 移除整面背景填充与窗口级透明度，改为缓存的预乘 BGRA/ULW_ALPHA；默认背景 Alpha=0，文字独立抗锯齿和不透明度。保留真正任务栏子窗口、字形点击和右键菜单；透明 padding 透传。
- 中英设置增加可选 Alpha=32 淡色回退，旧配置默认完全透明；配置切换不重启采集。NetworkMonitor、SQLite 和 WebView2 生命周期没有修改。
- Release/Debug 构建及各 13/13 CTest，148 项图形/IPC/GDI 检查通过；最终排版微调后另行重建两种配置、复测 148 项及真实活动网速窗口。TranslucentTB 运行时背景 18/18 对照一致，文字 16/16 匹配，打开/菜单/托盘/退出通过。
- 本轮只提交同步源码，不覆盖已发布 RC2 附件。真实截图、资源数值与人工模式/DPI/Explorer 验收范围见 [透明任务栏验证](taskbar-alpha-validation.md)。

## 上一项发布结果

- GitHub 已发布 [v0.3.0-rc2](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.3.0-rc2)，预发布状态，4 个安装/便携/校验附件均核验成功。
- 发布提交 `fd84970e9c3fc642b75c96352b0bb885447da271`；GitHub/Gitee 的 `v0.3.0-rc2` 标签均指向它。Gitee Git 推送成功，但 Release API 凭据验证返回 401；没有创建 Gitee Release，也没有将凭据写入仓库。
- 发布文件与回执在 `build/release/v0.3.0-rc2-public`。当前透明修复的源码在该发布提交之后，不属于上述附件。

## 双源发布准备

- 发布包含已验证的安装器启动修复；不会使用旧的错误安装包。安装器、ZIP 和校验文件单独汇集在 `build/release/v0.3.0-rc2-public`，排除用户数据和原始测试证据。
- 发布脚本可指定附件目录、独立重试一个来源；缺失某一来源的 API 凭据不阻止另一来源完成。仍要求干净源码、对应标签、绑定提交的测试记录和附件哈希，不覆盖已发布版本。
- 发布计划新增 12 项隔离检查，通过来源选择、自定义附件目录、校验和拒绝、无 Git 引用修改等验证。产品代码和安装脚本与 `3e0f92f` 一致，复用该提交的 Release/Debug、向导和迁移验收；重新校验本次 ZIP 和公开附件哈希。
- 发布身份和外部环境限制继续写入版本说明；候选版不宣称计费级网络准确性或全部 Windows/权限组合验收通过。

## 安装器启动修复（2026-11-05）

- 复现旧包无 `/DIR` 启动的 `50:91` 异常；日志定位 `ShouldSkipPage(PageID=1)` 在欢迎页前无条件展开 `{app}`。此前带 `/DIR` 的静默测试没有覆盖该入口。
- 区分默认目录计算、向导当前目录和准备安装后的目录快照；取消恢复使用保存的解锁目录。保留 D 默认目录、data 子目录、中英向导及一致性迁移，不修改监测核心或用户数据库。
- 修复包重新编译，中英真实向导启动/返回/重选/取消，以及中英安装/升级/卸载保留/重装、旧版外部数据迁移均通过。默认 D 路径普通账户权限拒绝已实测；提升安装仍未验收。
- Release / Debug 构建与各自 13/13 CTest 通过；安装包四个运行时二进制与当前 Release 哈希一致。所有测试仅操作隔离数据，测试安装注册已清理。
- 新包：`build/release/installer-startup-fix/PulseTrace-Setup-v0.3.0-rc2-x64.exe`。详见 [根因、测试与复测命令](installer-startup-fix.md)。后续正式发布准备会先执行无 `/DIR` 的真实向导回归。

## Git 工作流程（长期要求）

- 规则保存在根目录 `AGENTS.md`。每项独立修改验证后，使用英文 Conventional Commit，推送同一 SHA 到现有 GitHub/Gitee 分支。
- `tools/sync-remotes.ps1` 默认只读；显式 `-Push -ExpectedCommit <SHA>` 执行普通推送并核对两个实际远程 SHA。遇到分叉或认证失败保留已有成功结果，不强推、不改写历史。
- 同步脚本已有 27 项隔离测试，涵盖空仓库、远程分叉、部分失败、有限网络重试及远程 SHA 不符。`.gitignore` 排除个人数据、日志、WebView2 配置、凭据和发布二进制。
- 本轮整理此前已验证的代码；新增拆分提交仅做必要的独立构建检查，复用既有长时间、截图与安装回归记录。
- 整理后 Release / Debug 增量构建通过，各 **13/13 CTest**；更新服务、任务栏组件和安装迁移的独立暂存快照也实际构建通过。日志位于 `build/git-final-*` 与 `build/git-review-*`，不提交源码仓库。

## 当前结果

- 已复现根因：普通 GDI 子窗口自身能绘字，但不出现在 Windows 11 任务栏合成画面。使用 layered child、兼容清单和正确的 Segoe UI Variable Text 字体后，真实任务栏可见；最终文字采样 16/16 匹配。状态不再把 SetParent 等同于显示成功。仍是真正 Shell_TrayWnd 子窗口，安全回退悬浮或托盘。
- 实际上传/下载数字已在两张任务栏截图中变化；读取现有 NetworkMonitor 快照，没有模拟或另起采集。暂停显示暂停，不显示虚假零速率。可见性检查只读取自己的小矩形，成功后每 5 秒复核，不保存画面。
- 375 个中英资源，2,208 项覆盖检查；Web 六页、日历、更新、托盘、网速菜单和 Native 主要错误本地化。Settings 语言切换保留同一 session 和采集状态，不重启核心；配置跨版本保留。
- 安装器/卸载器 English + 简体中文，全部自定义步骤本地化。默认 D:\Program Files\PulseTrace，升级保留原路径；用户只选一次安装目录，data 固定跟随。D 不可用时有替代默认路径，复制前检查文件系统和权限。
- 仅对本安装树设置 ACL：程序只读执行、原用户 data 可修改；Inno .dat 卸载记录为必要的单文件写入例外。没有改父 Program Files ACL，没有 Everyone 全控或自动启用自启动。只迁移原有且属于该安装路径的启动项数据参数。
- 旧版外部目录有一致性备份、写入进程安全退出、迁移/验证及原目录保留；目标非空默认保留目标，不合并覆盖。普通卸载保留 data；重装恢复历史。所有测试使用隔离数据。

## 实际验证

- Release / Debug 均完整构建并通过 **13/13 CTest**。包括原有键鼠、网络、协议、月库和 WebView2，以及 37 项路径/迁移/备份/原生语言检查、49 项更新检查、2,208 项双语检查。随后仅修改字体、像素读取开销和安装维护细节，已重新构建两种配置并执行对应可见性/安装回归；不为文档重跑长测。
- Native WebView 自检覆盖六页×两种语言×深浅主题，语言切换前后 session/monitoring/input_ready 保持。中英日历实际截图保留在 build/llvm-release/data/tests/desktop-smoke/logs。
- 五种 DIP 尺寸均通过：800×600、1024×768、1280×800、1600×900、1920×1080；结果与英语 Settings 截图在 build/bilingual-layout-1793864678485。
- 修复前后真实任务栏证据、最终 16/16 核验在 build/widget-invisible-baseline、widget-real-rate-rc2-final、widget-real-rate-final-font、widget-visible-rc2-final。旧版“WS_CHILD 验证通过”现明确作为不充分的历史记录。
- 中英安装/升级/卸载、旧便携导入、程序 EXE 不可写而 data 可写、卸载保留和重装恢复通过。中文记录 build/installer-validation-dd5256cbedad4abface5135ca2148673，最终维护程序英文记录 build/installer-validation-d72bb47c02d1486bb6b46872131957c8。
- RC1 外部目录安全迁移、已有目标保护通过：build/legacy-layout-32de1bb8205c46c79881104bc8a8fd94 / legacy-layout-325aad051eda40c6b2c70512c9f2dbb1；中文安装升级保留原有英语语言、gitee 来源、网速模式、监测启动偏好。
- 全新中英安装/800×600 首启/默认暂停/安装语言建议通过：build/fresh-language-validation-rc2.json。
- 最终 helper 的约 12 秒暂停后台观测：Private Bytes 峰值 2.81 MiB、Working Set 17.64 MiB、CPU 累计增量 0.046875 秒，21 个采样；退出后观察子进程残留 0，无 WebView2 子进程。原始记录 build/llvm-release/data/resource-test-1793865402259.json；不等于长期性能保证。
- 既有日历 61 秒防刷新关闭测试已通过并复用，本轮未重复。新增本地化日历和语言切换检查通过。

## 外部限制与待人工验收

- 当前普通账户对 D:\Program Files 无创建权限，已实测安装前安全拒绝，**默认 D 路径的实际提升安装未验收**。需要用户明确提升安装器或选择可写路径，不会修改整个父目录权限。
- D 不存在的真实机器、另一台英语 Windows、不同凭据提升的实际账户组合、Explorer 重启、自动隐藏/居左/多屏/其他 DPI、逐项右键菜单视觉和长期运行尚待人工验收。Computer Use 管道本轮不可连接，截图使用项目原生验证工具。
- 未配置可信发布签名，更新下载依旧提供手动安装，不自动执行未知 EXE；两源真实新版发布/下载仍待发布条件。IP 分族继续标记未完成独立抓包对照，不声称计费级准确。
- 本轮失败记录保留：旧不可见基线；Inno 缺失辅助函数/字符串类型编译修正；卸载记录权限不足（已收窄例外修复）；英语网络错误断言大小写差异（已按相同语义忽略大小写，保留原断言）；开发截图 probe 的只读映射原子读取异常（已修复，未进入正式包）。

## 交付

- build/release/PulseTrace-v0.3.0-rc2-x64/PulseTrace.exe
- build/release/PulseTrace-Setup-v0.3.0-rc2-x64.exe
- build/release/PulseTrace-v0.3.0-rc2-x64.zip
- 包旁 SHA-256、包内文件清单。未含用户数据库、缓存、开发工具链或独立测试 EXE。
- 详情：[本轮根因与验证](taskbar-language-layout-rc2.md)。当前仍是候选版，不宣称全部外部验收完成。

## 历史记录：0.3.0-rc1
当前：**0.3.0-rc1 / Windows x64 候选版**，2026-11-05。代码、Release/Debug 和新安装器已实际构建。没有自动提交、推送或发布本轮 GitHub/Gitee Release。

## 本轮完成

- 自定义蓝色日期时间 dialog；查询范围与草稿分离，统计刷新不重建日期节点。确认、取消、Esc、外部点击、年月日、时分、键盘导航、窗口边缘定位和分钟级本地/UTC 转换。
- 独立原生 `PulseTraceWidget.exe`：真实 WS_CHILD 任务栏嵌入、物理接口既有速率、暂停/错误/过期显示、独立悬浮与托盘回退、受限 IPC、无额外 Chromium。主窗口隐藏后保留，完全退出时销毁。默认尝试嵌入，空间不可证明时回退。
- 版本唯一源 `cmake/version.cmake`；CMake 生成 RC/C++ 版本头与 JSON，前端和打包读取相同版本。
- SQLite 顺序事务迁移至现有 schema 3、Online Backup、迁移前备份/收据、失败回滚及未来版本拒绝。配置 v0→v1 保留未知字段；新增更新/任务栏设置兼容默认值。设置页提供备份、数据目录和迁移状态。
- GitHub/Gitee 分离的 Release 适配、异步双源检查、SemVer 比较、通道/来源设置、同版大小与 SHA-256 核对、网络诊断、进度、取消、匹配版本的备用下载。客户端不包含令牌。
- 每用户 Inno EXE 安装器、便携 ZIP、主动旧数据导入、数据与程序目录隔离、运行中升级请求安全退出、升级前一致性备份、普通卸载保留数据。不强杀、不自动安装 Runtime 或启用自启动。
- `publish-dual.ps1` 默认只输出计划；显式发布才执行非强制双 remote 推送、提交/标签验证与两源附件核验。旧发布入口改为同样的安全默认。`prepare-release.ps1` 为未来已提交的干净源码生成绑定提交/树/哈希的验证报告。

## 本轮实际测试

- **Release：12/12 CTest**。包括前端 18,872、日历/时间 91、鼠标 56（300 万样本）、迁移 30、更新 49、任务栏几何/IPC 20、月度归档 19、报文与生命周期 152、产品 68 项检查，以及核心网络与 WebView2 生命周期。
- **Debug：完整 12/12 CTest 通过**；后续更新来源排序、导入配置校验和设置页小修后重新构建，并针对受影响的资源加载/迁移/更新/WebView2 4 项回归全部通过。没有为纯文档/许可改动重跑完整套件。
- 既有成功记录复用：`build/picker-60s-fixed` 已验证真实 WebView 日历停留 61 秒，期间后台刷新、月份、小时、分钟、监测切换、取消/确认/Esc；本轮未重复该已通过的长测。
- 既有成功记录复用：`build/widget-native-content-scope/logs/widget-validation.json` 的 `mode=embedded`、`parent=Shell_TrayWnd`、WS_CHILD/NOACTIVATE 检查及关闭/重开/退出通过。当前 Windows 11，实际 DPI=125%。这是真实子窗口，不是贴边悬浮伪装。
- 实际 EXE 安装/导入旧 schema→启动 Settings→运行中覆盖升级→卸载通过：`build/installer-validation-a50b63f2f1a5422286bc90f8db4fd7a1/result.json`。旧便携源未改，配置未知字段/保留期保留，键盘 42、上传 1000/下载 2000 的受控测试记录及月度累计一致；卸载后的数据文件哈希不变。测试数据均为独立副本。
- 便携 ZIP 解压到带空格路径运行，800×600 DIP Settings、六页/深浅主题 DOM、清单哈希、无运行数据和七种图标尺寸通过：`build/release/package-validation-v0.3.0-rc1.json`。此前其余四种尺寸的已通过记录未重复。
- 当前系统真实更新检查：GitHub HTTP 403，Gitee HTTP 200、空 Release 列表；保留部分来源不可用诊断，没有伪造新版本。实际大文件更新/远程上传未执行。
- 新 helper 后台暂停采样约 12.62 秒、21 个样本：主进程峰值 Private Bytes 6.00 MiB，helper 2.63 MiB / Working Set 17.12 MiB；helper CPU 累计增量在进程计时精度内为 0，不能解释为绝对零开销。未观察到 WebView2 子进程，退出后已观察子进程残留 0。原始记录 `build/llvm-release/data/resource-test-1793817587240.json`。不是长期性能保证。
- PowerShell 脚本解析与 `git diff --check` 通过；两个 remote 保持原地址。发布脚本仅 dry-run，未取得或写入令牌。

## 修复过程中保留的失败记录

- 首次前端引用缺少 script 结束标签，导致原生烟测超时；已修复，并新增本地脚本/样式资源加载检查，WebView 回归通过。
- Inno 首次把 prerelease 字符串用于数字资源字段，编译拒绝；现已分离数字字段和文本版本。
- 安装测试最初误选损坏迁移故障库，安装器安全中止；改用专门生成的受控旧格式数据库，未取消故障测试。
- 可选导入页曾用必填目录组件，空值重装失败；改为可空输入后通过。
- 运行中升级会正常更新月 JSON 的时间戳及路径元数据，不能把这当成历史内容损失；测试改为核对历史实际数值、配置与月累计，并在退出后对卸载前后数据做逐文件哈希检查。失败记录仍保留在 `build/installer-validation-*`。
- 更早的任务栏 UIA 自身 provider 查询故障记录见 `build/widget-native-first` / `widget-native-stable`，已有内容子树修复与通过记录，未再重复验证。

## 交付位置

- Release 程序：`build/release/PulseTrace-v0.3.0-rc1-x64/PulseTrace.exe`。
- 安装包：`build/release/PulseTrace-Setup-v0.3.0-rc1-x64.exe`。
- 便携包：`build/release/PulseTrace-v0.3.0-rc1-x64.zip`。
- 两包旁有 `.sha256`，便携目录内有逐文件 `SHA256SUMS.txt`；运行目录不包含开发工具链、独立测试 EXE 或用户数据库。
- 数据路径、备份恢复与构建命令见 [升级与任务栏说明](upgrade-and-taskbar.md)。

## 未完成最终验收 / 外部条件

- **没有可信的 PulseTrace 发布签名证书**：下载完成仅核对一致性，自动执行安装器明确禁用，提供手动安装回退；不能宣称无人值守在线升级已验收。
- 两源尚无本轮正式安装包，GitHub 当前 API 受限。真实 GitHub/Gitee 新版下载、Gitee 附件 CDN、远程发布权限与安装失败后的端到端更新恢复仍需实际发布后验收。脚本不因推送成功就认为附件发布成功。
- 任务栏 100/150% 实机、多屏、Explorer 重启、自动隐藏、居左/居中等组合未执行，不改用户系统设置来制造场景；保留安全回退。当前 125% 子窗口通过不能代替全部兼容性。
- 日期控件已通过当前时区与自动 DST 测试；不同系统辅助功能、键盘可访问性全覆盖、跨显示器 DPI 和视觉细节仍需人工检查。
- 未配置签名的安装包可能触发 Windows SmartScreen；未进行签名发布身份或绕过安全设置。
- IPv4/IPv6 保留 incomplete_observation/reference_validated=false；未完成 Wireshark 对照、全部 TUN/代理/DIRECT/网卡组合及完整精确计费验收。键鼠高频硬件、24/72 小时、Windows 10、MSVC 仍待外部验收。
- 当前源码已按功能提交。下一次显式发布前先核对双仓库分支、审阅并标记版本，再运行 `prepare-release.ps1` 和 `publish-dual.ps1 -Publish`。不强推，不自动发布。

## 历史记录：0.2.0-rc3
当前版本：**0.2.0-rc3 / Windows x64 候选版**。本轮已完成沉浸式原生窗口与 Dashboard 重设计；外部实机验收仍未全部完成。保留公开 RC2 和既有用户数据。

## 本轮完成

- 真实 Windows 原生标题栏/按钮与同色页面、深浅主题、激活/失焦配色；DWM 圆角及背景请求。保留标准非客户区、缩放框和系统最大化按钮 HTMAXBUTTON。
- Sticky 工具栏、CSS 实时背景模糊、滚动状态、透明效果/动画/高对比度回退。仅背景模糊，前景清晰，无逐帧 JS 模糊。
- 六卡片 Dashboard、真实迷你趋势/分布、输入双色柱状图、IPv4/IPv6 四条网络曲线及质量提示、连接与时段摘要；三/二/一列和窄导航。ANSI 104 / Arctic、其余五页、月度数据及文件夹入口保留。
- 最小化停止网页刷新定时器；关闭释放 WebView、核心继续；重开恢复查询。没有改键鼠采集、网络计量算法或 SQLite schema。CoreService 仅更新版本号。
- 自检截图/滚动指标命令仅允许显式 --self-test 使用，固定路径、参数白名单，普通运行拒绝。私有真实数据库只读备份到隔离目录用于可视化，不进入包。

## 实际验证

- 最终 Release / Debug 构建成功，各 **7/7 CTest**；前端 **18,872**、鼠标 56、报文/采集生命周期 152、产品 68、月度归档 19 项通过。前端受测文字/交互最小对比度 5.21:1。
- 800×600、1024×768、1280×800、1600×900、1920×1080 客户区 DIP × 深浅主题，六页 DOM、104 键映射、无文档横向溢出通过；另测 400×600。当前桌面 DPI 125%，不代表所有 DPI。六页和真实统计、滚动/回退截图已实际查看。
- 原生最小化/最大化/还原、双击、拖动/边缘/最大化命中、最小化 refreshTimer=0、托盘关闭及重开通过；最终构建 20 次 UI 生命周期及单实例浏览器异常恢复通过。后台核心心跳持续，SQLite 安全退出。
- 串行约 12 秒暂停状态资源测量：普通窗口组峰值 Private 为 RC2 199.13→RC3 214.20 MiB；后台核心 RC3 5.68 MiB、WebView 子进程 0。20 次生命周期退出后观测到的残留子进程 0，不宣称固定内存保证或长期泄漏验收。
- 数据库历史、事务异常恢复、暂停/恢复、网络持久化、自然月归档和协议回归通过。原有局域 IPv4/IPv6 Echo 验证记录保留。
- 发布包已独立验证 38 文件 SHA-256、解压运行、含空格路径安装、保留配置/数据和七尺寸图标。最终结果以 `build/release/package-validation-rc3.json` 为准。

完整实测和文件清单：[沉浸式 Dashboard](immersive-dashboard-validation.md)。资源原始 JSON、布局与截图记录保留在 build，禁止夹带到发布 ZIP。

## 已有产品功能

- Win32 + 本地 WebView2、受限 JSON 消息桥、六页前端、托盘与独立后台核心；默认暂停，用户主动启用后采集。
- Raw Input 键鼠聚合；ANSI 104、Arctic OKLab 连续热力图、时间范围查询，无输入内容/轨迹记录。
- IP Helper 单接口总量/速率、连接历史、ETW NDIS 物理接口 IPv4/IPv6 分族观测与质量诊断，不叠加 TUN 和物理网卡。
- SQLite v3 批量事务、导出、自然月独立 SQLite/JSON 长期归档；月库不受分钟保留期影响；配置、自启动选项、多尺寸图标和显式安装脚本。

## 未验收与外部条件

- Computer Use 本机管道无法连接。真实鼠标拖动、悬停 Snap 弹层、Win+方向键、跨屏/混合 DPI、其他 Windows/DPI、系统透明/高对比度切换仍需人工验收。原生 HTMAXBUTTON 已测，不把它当作 Snap 弹层实际展示成功。
- DWM 背景请求不代表不透明 WebView 显示 Mica；圆角由系统按最大化/贴靠状态决定，没有用 CSS 或窗口区域模拟原生圆角。
- 一般流量存在长度/卸载拒收，IP 分族仍为 incomplete_observation、reference_validated=false；未完成独立抓包/完整精确计费验收。
- Wireshark 对照、WLAN/Ethernet、TUN 开关/代理/DIRECT、高吞吐/延迟、高速真实 HID、24/72 小时、MSVC、真实登录自启动场景未完成。没有自动安装驱动、改 Clash/代理/路由/防火墙或启用自启动。
- 参考图来自对话，没有工作区原始图片文件；未宣称逐像素匹配。短期 RAF 测量不等于 GPU 呈现 FPS，低端设备仍需实际滚动检查。

## 发布与继续开发

- 正式入口 `web/desktop/index.html`；不依赖 HTTP。旧 HTTP 报告工具只由 PULSETRACE_BUILD_HTTP_REPORT=ON 显式构建。
- 新包：`build/release/PulseTrace-0.2.0-rc3-win-x64.zip`，主程序位于同名目录。解压完整包运行；升级先从托盘完全退出，安装脚本保留 data。
- 默认数据：exe/data/monitor.db、exe/data/network-months/YYYY-MM.sqlite3 与 YYYY-MM.json。用户指定的 --data-dir 继续有效。
- 本轮按用户要求清理测试浏览器缓存并提交、推送及发布 RC3。清理了 48 个已完成测试的临时浏览器配置目录，约 563 MiB；所有源码、依赖、运行数据、测试数据库、日志和截图保留。`tools/cleanup-build.ps1` 默认为预览，显式 -Apply 执行。
- [RC3 发布位置](https://github.com/zhangchengxuv/PulseTrace/releases/tag/v0.2.0-rc3)。发布脚本校验干净源码、远程 main/标记和验证报告中的提交/树/ZIP 哈希一致，仅上传 ZIP、校验和及脱敏验证报告。最终发布回执在 build/release/github-release-rc3.json，不上传本机统计。
- 下一项：按上面的外部条件完成原生交互、其他 Windows/DPI、抓包对照与长时间验证。优先保留真实质量状态，不用估算补齐缺测。
