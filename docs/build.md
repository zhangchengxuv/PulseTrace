# 从源码构建 / Build from source

InputFlux 已完全切换为**纯 Rust / Cargo** 构建，不再依赖 CMake、C++ 源码或 C++/WinRT 头文件。

## 环境要求 / Requirements

- **Windows 10/11 x64**
- **Rust 1.93.1**（见 `rust-toolchain.toml`），配合 `x86_64-pc-windows-gnullvm`（Portable LLVM）或 `x86_64-pc-windows-msvc`（MSVC）工具链
- **Node.js 24 LTS**（仅用于构建期生成双语词条与运行前端／文档测试，产品本身不依赖 Node.js）

## 快速构建与测试 / Build and test

先拉取固定版本的 WebView2 SDK 与 SQLite amalgamation（校验 SHA-256，不改系统设置）：

```powershell
.\tools\bootstrap-deps.ps1
.\tools\bootstrap-rust.ps1 -Toolchain PortableLLVM
.\tools\build.ps1 -Toolchain PortableLLVM -Configuration Release
```

如使用本机 MSVC 工具链：

```powershell
.\tools\bootstrap-deps.ps1
.\tools\bootstrap-rust.ps1 -Toolchain MSVC
.\tools\build.ps1 -Toolchain MSVC -Configuration Release
```

`tools/build.ps1` 会自动完成：
1. 调用 `node tools/generate-locales.cjs` 同步双语资源；
2. 通过 `cargo build --locked --offline --features sqlite` 编译 `InputFlux.exe`、`InputFluxMaintenance.exe`、`InputFluxCollector.exe`；
3. 将二进制、`WebView2Loader.dll`、`web/desktop/` 与 `version.json` 整理至 `build/rust-release`（或 `build/msvc-release`）；
4. 运行 Rust 原生测试 (`cargo test --locked --offline --workspace --all-features`) 与全部 22 项前端／后台／文档 Node 测试 (`tests/*.cjs`)。传入 `-SkipTests` 可仅构建。

## 代码检查 / Lint and format

```powershell
$env:CARGO_HOME = "$PWD/build/tools/rust/cargo"
$env:RUSTUP_HOME = "$PWD/build/tools/rust/rustup"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = "$PWD/build/tools/llvm-mingw-20260616-ucrt-x86_64/bin/clang.exe"
& "$env:CARGO_HOME/bin/cargo.exe" fmt --all -- --check
& "$env:CARGO_HOME/bin/cargo.exe" clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
```

## 打包与安装器 / Packaging

```powershell
.\tools\bootstrap-inno.ps1
.\tools\package.ps1 -BuildDirectory build\rust-release
.\tools\build-installer.ps1 -BuildDirectory build\rust-release
```

版本单一来源现为 `rust/inputflux-core/Cargo.toml` 中的 `version`。更多细节见 [dependencies](dependencies.md)、[validation](validation.md)。
