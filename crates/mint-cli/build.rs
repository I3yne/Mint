//! Build script for the optional in-process Luau analysis engine.
//!
//! The engine is behind the `internal-luau` Cargo feature. Without the feature
//! this script does nothing, so the normal build has no C++ or CMake
//! dependency. With the feature, it builds the vendored Luau Analysis library
//! under `vendor/luau` and compiles the C ABI wrapper
//! `cpp/mint_analysis.cpp` into a static library linked into `mint`.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

fn run(command: &mut Command, what: &str) -> ExitStatus {
    let shown = format!("{command:?}");
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("{what}: cannot run {shown}: {error}"));
    if !status.success() {
        panic!("{what}: {shown} failed with {status}");
    }
    status
}

fn find_library(build: &Path, name: &str) -> PathBuf {
    let wanted = [
        format!("libLuau.{name}.a"),
        format!("Luau.{name}.lib"),
        format!("libLuau.{name}.lib"),
    ];
    let mut stack = vec![build.to_owned()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .and_then(|file| file.to_str())
                .is_some_and(|file| wanted.iter().any(|candidate| candidate == file))
            {
                return path;
            }
        }
    }
    panic!(
        "Luau library {name} was not found under {}",
        build.display()
    );
}

fn main() {
    println!("cargo:rerun-if-changed=cpp/mint_analysis.cpp");
    println!("cargo:rerun-if-changed=../../vendor/luau/CMakeLists.txt");
    if std::env::var_os("CARGO_FEATURE_INTERNAL_LUAU").is_none() {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        panic!(
            "the internal-luau feature currently supports Linux and macOS only; \
             build without --features internal-luau on Windows"
        );
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.parent().and_then(Path::parent).unwrap().to_owned();
    let luau = root.join("vendor/luau");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let build = out.join("luau-build");
    if !build.join("CMakeCache.txt").is_file() {
        run(
            Command::new("cmake")
                .arg("-S")
                .arg(&luau)
                .arg("-B")
                .arg(&build)
                .arg("-DCMAKE_BUILD_TYPE=Release"),
            "cmake configure of vendor/luau",
        );
    }
    // One compiler job by default (Cargo's job count): a parallel build of
    // several Luau translation units needs more memory than small machines
    // have. Pass `-j N` to Cargo to allow more.
    let jobs = std::env::var("NUM_JOBS").unwrap_or_else(|_| "1".to_owned());
    run(
        Command::new("cmake")
            .arg("--build")
            .arg(&build)
            .arg("--target")
            .arg("Luau.Analysis")
            .arg("--parallel")
            .arg(&jobs),
        "cmake build of Luau.Analysis",
    );

    let cxx = std::env::var_os("CXX").unwrap_or_else(|| "c++".into());
    let wrapper = out.join("mint_analysis.o");
    let mut compile = Command::new(cxx);
    compile.arg("-std=c++17").arg("-O2").arg("-fPIC");
    for directory in [
        "Analysis/include",
        "Ast/include",
        "Bytecode/include",
        "Common/include",
        "Compiler/include",
        "Config/include",
        "VM/include",
        "VM/src",
    ] {
        compile.arg(format!("-I{}", luau.join(directory).display()));
    }
    compile
        .arg("-c")
        .arg(manifest.join("cpp/mint_analysis.cpp"))
        .arg("-o")
        .arg(&wrapper);
    run(&mut compile, "compile of cpp/mint_analysis.cpp");

    let archive = out.join("libmint_analysis.a");
    let _ = std::fs::remove_file(&archive);
    run(
        Command::new("ar").arg("rcs").arg(&archive).arg(&wrapper),
        "archive of mint_analysis.o",
    );

    println!("cargo:rustc-link-search=native={}", out.display());
    for name in [
        "Analysis", "Config", "Compiler", "Ast", "Bytecode", "VM", "Common",
    ] {
        let library = find_library(&build, name);
        if let Some(directory) = library.parent() {
            println!("cargo:rustc-link-search=native={}", directory.display());
        }
    }
    // Order matters for the GNU linker: users before their providers.
    for lib in [
        "static=mint_analysis",
        "static=Luau.Analysis",
        "static=Luau.Config",
        "static=Luau.Compiler",
        "static=Luau.Ast",
        "static=Luau.Bytecode",
        "static=Luau.VM",
        "static=Luau.Common",
    ] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" {
        println!("cargo:rustc-link-lib=dylib=c++");
    } else {
        println!("cargo:rustc-link-lib=dylib=stdc++");
        println!("cargo:rustc-link-lib=dylib=m");
    }
}
