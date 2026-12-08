# 从源码构建 / Build from source

Windows 10/11 x64，Rust 1.93.1、CMake 3.24+、VS 2022 C++ 工具和 Windows SDK。原生核心迁移期间继续需要 C++ 工具。先运行固定依赖下载脚本，再构建和测试：

可选的前端及校园网后台集成测试建议使用 Node.js 24 LTS；后台测试使用其内置 `node:sqlite` 检查隔离数据库。本轮测试版本为 24.21.0。应用和安装包不依赖 Node.js 运行时。

```powershell
.\tools\bootstrap-deps.ps1
.\tools\bootstrap-rust.ps1 -Toolchain MSVC
cmake -S . -B build/msvc -A x64
cmake --build build/msvc --config Release --parallel
ctest --test-dir build/msvc -C Release --output-on-failure
```

Build on Windows x64 with Rust 1.93.1, CMake 3.24+, VS 2022 C++ tools and Windows SDK. C++ remains required while the native core is being migrated. Bootstrap fetches pinned dependencies. Rust/Cargo and Node.js are build tools, not installed application runtimes.
Music uses generated C++/WinRT headers. Existing checkouts should also run `tools/bootstrap-music.ps1`; the main dependency bootstrap includes it. SMTC requires Windows 10 1809 or later. See [music support and validation](music.md).

如果文档指定的便携 LLVM 工具链已就绪，也可执行 / With the documented portable LLVM toolchain already present:

```powershell
.\tools\bootstrap-rust.ps1 -Toolchain PortableLLVM
.\tools\build.ps1 -Toolchain PortableLLVM -Configuration Release
```

`bootstrap-rust.ps1` 将工具链保存在 `build/tools/rust`，校验固定 rustup 1.28.2 安装器的 SHA-256，不修改系统 PATH 或用户配置，并用 `cargo fetch --locked` 缓存 `Cargo.lock` 固定的依赖。CMake 自动查找此位置；如果使用已有全局 Rust，则需自行安装 `rust-toolchain.toml` 指定的 1.93.1 工具链及匹配的 `x86_64-pc-windows-msvc` 或 `x86_64-pc-windows-gnullvm` target，并完成 locked fetch。切换 C++ 工具链前运行对应的 Rust bootstrap。正常构建采用 `--locked --offline`，不会下载依赖。

Windows 的 `sqlite` Cargo feature 使用 `cc` 编译原有固定 SQLite amalgamation，保持同一版本和编译选项；C++ 适配与 Rust 共用这一 SQLite 实例。以下独立检查要求先完成 `bootstrap-deps.ps1`。
该 feature 同时启用 `native-windows`，通过固定的 windows-rs 0.62.2 读取 Windows API；Cargo.lock 和依赖许可清单随源码保存。

Rust 单独检查 / Standalone Rust checks (PowerShell, portable LLVM):

```powershell
$env:CARGO_HOME = "$PWD/build/tools/rust/cargo"
$env:RUSTUP_HOME = "$PWD/build/tools/rust/rustup"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = "$PWD/build/tools/llvm-mingw-20260616-ucrt-x86_64/bin/clang.exe"
& "$env:CARGO_HOME/bin/cargo.exe" fmt --all -- --check
& "$env:CARGO_HOME/bin/cargo.exe" clippy --locked --offline --workspace --all-targets --all-features -- -D warnings
& "$env:CARGO_HOME/bin/cargo.exe" test --locked --offline --workspace --all-features
```

完整 CTest 同时运行 Rust ABI 布局检查、旧 C++／Rust 合成回放对照，以及已有原生桌面、存储、采集和前端测试。迁移范围与剩余工作见 [Rust migration](rust-migration.md)。

依赖及测试 / Dependencies and validation: [dependencies](dependencies.md), [validation](validation.md)。
