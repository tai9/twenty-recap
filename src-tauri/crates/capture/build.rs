//! Compiles the Swift capture code into a static library. Needs Xcode; does nothing on other systems.
use std::{env, path::PathBuf, process::Command};

fn xcrun(args: &[&str]) -> String {
    let out = Command::new("xcrun").args(["--sdk", "macosx"]).args(args).output().expect("xcrun not found: install Xcode");
    assert!(out.status.success(), "xcrun {args:?} failed:\n{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=swift");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut sources: Vec<String> = std::fs::read_dir("swift")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "swift"))
        .map(|p| p.display().to_string())
        .collect();
    sources.sort();
    let sdk = xcrun(&["--show-sdk-path"]);
    let lib = out.join("librecap_capture_swift.a").display().to_string();
    let mut args = vec![
        "swiftc", "-emit-library", "-static", "-parse-as-library", "-wmo", "-O", "-swift-version", "5",
        "-target", "arm64-apple-macosx15.0", "-module-name", "RecapCapture", "-sdk", &sdk, "-o", &lib,
    ];
    args.extend(sources.iter().map(String::as_str));
    xcrun(&args);
    println!("cargo:rustc-link-search=native={}", out.display());
    // The Swift objects name the system Swift libraries and frameworks they need; the linker only needs the folder.
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=recap_capture_swift");
}
