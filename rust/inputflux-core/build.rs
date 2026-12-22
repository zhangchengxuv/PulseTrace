use std::{env, fs, path::PathBuf, process::Command};

fn package_version() -> (String, String) {
    let ver = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let base = ver.split('-').next().unwrap_or(&ver);
    let mut parts = base.split('.');
    let major = parts.next().unwrap_or("0");
    let minor = parts.next().unwrap_or("0");
    let patch = parts.next().unwrap_or("0");
    (ver.clone(), format!("{major},{minor},{patch},0"))
}

fn main() {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let root = manifest_dir.join("../..");
    let (version, version_res) = package_version();
    println!("cargo:rustc-env=PULSETRACE_VERSION={version}");

    let is_gnullvm = env::var("TARGET").is_ok_and(|t| t.ends_with("windows-gnullvm"));
    if env::var_os("CARGO_FEATURE_NATIVE_WINDOWS").is_some() && is_gnullvm {
        // Standalone installed binaries must not inherit Cargo's test-time DLL PATH.
        println!("cargo:rustc-link-arg-bin=InputFluxCollector=-static");
        println!("cargo:rustc-link-arg-bin=InputFluxMaintenance=-static");
        println!("cargo:rustc-link-arg-bin=InputFlux=-static");
    }

    #[cfg(feature = "sqlite")]
    {
        sqlite(&root);
        desktop_resource(&manifest_dir, &root, &version, &version_res, is_gnullvm);
    }
}

#[cfg(feature = "sqlite")]
fn desktop_resource(
    manifest_dir: &std::path::Path,
    root: &std::path::Path,
    version: &str,
    version_res: &str,
    is_gnullvm: bool,
) {
    let res_dir = manifest_dir.join("resources");
    let rc_file = res_dir.join("InputFlux.rc");
    let ico_file = root.join("assets/InputFlux.ico");
    let manifest_file = res_dir.join("InputFlux.manifest");
    println!("cargo:rerun-if-changed={}", rc_file.display());
    println!("cargo:rerun-if-changed={}", ico_file.display());
    println!("cargo:rerun-if-changed={}", manifest_file.display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let version_dir = out_dir.join("inputflux");
    let _ = fs::create_dir_all(&version_dir);
    let _ = fs::write(
        version_dir.join("version.hpp"),
        format!(
            "#pragma once\n#define INPUTFLUX_VERSION \"{version}\"\n#define INPUTFLUX_VERSION_RESOURCE {version_res}\n"
        ),
    );
    let res_obj = out_dir.join(if is_gnullvm {
        "inputflux_res.o"
    } else {
        "inputflux.res"
    });
    let status = if is_gnullvm {
        let windres = root.join("build/tools/llvm-mingw-20260616-ucrt-x86_64/bin/llvm-windres.exe");
        let prog = if windres.is_file() {
            windres
        } else {
            PathBuf::from("llvm-windres")
        };
        Command::new(prog)
            .arg("-I")
            .arg(&out_dir)
            .arg("-I")
            .arg(&res_dir)
            .arg("-i")
            .arg(&rc_file)
            .arg("-o")
            .arg(&res_obj)
            .arg("-O")
            .arg("coff")
            .status()
    } else {
        Command::new("rc.exe")
            .arg("/nologo")
            .arg(format!("/I{}", out_dir.display()))
            .arg(format!("/I{}", res_dir.display()))
            .arg(format!("/fo{}", res_obj.display()))
            .arg(&rc_file)
            .status()
    };
    if let Ok(st) = status
        && st.success()
    {
        println!("cargo:rustc-link-arg-bin=InputFlux={}", res_obj.display());
    }
}

#[cfg(feature = "sqlite")]
fn sqlite(root: &std::path::Path) {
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
