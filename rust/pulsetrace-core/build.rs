use std::{env, fs, path::PathBuf, process::Command};

fn read_version(root: &std::path::Path) -> (String, String) {
    let cmake = root.join("cmake/version.cmake");
    println!("cargo:rerun-if-changed={}", cmake.display());
    let text = fs::read_to_string(&cmake).expect("read cmake/version.cmake");
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("set(PULSETRACE_VERSION \"")
            && let Some(ver) = rest.strip_suffix("\")")
        {
            let base = ver.split('-').next().unwrap_or(ver);
            let mut parts = base.split('.');
            let major = parts.next().unwrap_or("0");
            let minor = parts.next().unwrap_or("0");
            let patch = parts.next().unwrap_or("0");
            return (ver.to_owned(), format!("{major},{minor},{patch},0"));
        }
    }
    ("0.9.1".to_owned(), "0,9,1,0".to_owned())
}

fn main() {
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory")).join("../..");
    let (version, version_res) = read_version(&root);
    println!("cargo:rustc-env=PULSETRACE_VERSION={version}");

    let is_gnullvm = env::var("TARGET").is_ok_and(|t| t.ends_with("windows-gnullvm"));
    if env::var_os("CARGO_FEATURE_NATIVE_WINDOWS").is_some() && is_gnullvm {
        // Standalone installed binaries must not inherit Cargo's test-time DLL PATH.
        println!("cargo:rustc-link-arg-bin=PulseTraceCollector=-static");
        println!("cargo:rustc-link-arg-bin=PulseTraceMaintenance=-static");
        println!("cargo:rustc-link-arg-bin=PulseTrace=-static");
    }

    #[cfg(feature = "sqlite")]
    {
        sqlite(&root);
        desktop_resource(&root, &version, &version_res, is_gnullvm);
    }
}

#[cfg(feature = "sqlite")]
fn desktop_resource(root: &std::path::Path, version: &str, version_res: &str, is_gnullvm: bool) {
    let rc_file = root.join("src/desktop/PulseTrace.rc");
    let ico_file = root.join("assets/PulseTrace.ico");
    let manifest_file = root.join("src/desktop/PulseTrace.manifest");
    println!("cargo:rerun-if-changed={}", rc_file.display());
    println!("cargo:rerun-if-changed={}", ico_file.display());
    println!("cargo:rerun-if-changed={}", manifest_file.display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let version_dir = out_dir.join("pulsetrace");
    let _ = fs::create_dir_all(&version_dir);
    let _ = fs::write(
        version_dir.join("version.hpp"),
        format!(
            "#pragma once\n#define PULSETRACE_VERSION \"{version}\"\n#define PULSETRACE_VERSION_RESOURCE {version_res}\n"
        ),
    );
    let res_obj = out_dir.join(if is_gnullvm {
        "pulsetrace_res.o"
    } else {
        "pulsetrace.res"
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
            .arg(root.join("src/desktop"))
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
            .arg(format!("/I{}", root.join("src/desktop").display()))
            .arg(format!("/fo{}", res_obj.display()))
            .arg(&rc_file)
            .status()
    };
    if let Ok(st) = status
        && st.success()
    {
        println!("cargo:rustc-link-arg-bin=PulseTrace={}", res_obj.display());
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
