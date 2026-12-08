fn main() {
    if std::env::var_os("CARGO_FEATURE_NATIVE_WINDOWS").is_some()
        && std::env::var("TARGET").is_ok_and(|t| t.ends_with("windows-gnullvm"))
    {
        // Standalone installed binary must not inherit Cargo's test-time DLL PATH.
        println!("cargo:rustc-link-arg-bin=PulseTraceCollector=-static");
    }
    #[cfg(feature = "sqlite")]
    sqlite();
}
#[cfg(feature = "sqlite")]
fn sqlite() {
    use std::{env, path::PathBuf};
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory")).join("../..");
    let source = env::var_os("PULSETRACE_SQLITE_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("build/deps/sqlite-amalgamation-3540100/sqlite3.c"));
    println!("cargo:rerun-if-env-changed=PULSETRACE_SQLITE_SOURCE");
    assert!(
        source.is_file(),
        "Pinned SQLite missing; run tools/bootstrap-deps.ps1"
    );
    let mut build = cc::Build::new();
    if env::var("TARGET")
        .unwrap_or_default()
        .ends_with("windows-gnullvm")
        && env::var_os("CC").is_none()
    {
        let bin = root.join("build/tools/llvm-mingw-20260616-ucrt-x86_64/bin");
        if bin.join("clang.exe").is_file() {
            build
                .compiler(bin.join("clang.exe"))
                .archiver(bin.join("llvm-ar.exe"));
        }
    }
    build
        .file(&source)
        .define("SQLITE_THREADSAFE", "1")
        .define("SQLITE_DQS", "0")
        .define("SQLITE_OMIT_LOAD_EXTENSION", None)
        .warnings(false)
        .static_crt(true)
        .compile("pulsetrace_sqlite");
    println!("cargo:rerun-if-changed={}", source.display());
}
