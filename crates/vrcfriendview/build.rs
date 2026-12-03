use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.rc");
    println!("cargo:rerun-if-changed=assets/vrcfriendview.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let output =
        PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory")).join("icon.res");
    let status = Command::new(resource_compiler())
        .arg("/nologo")
        .arg("/fo")
        .arg(&output)
        .arg("assets/icon.rc")
        .status()
        .expect("start Windows SDK resource compiler");
    assert!(
        status.success(),
        "could not compile the Windows application icon"
    );
    println!(
        "cargo:rustc-link-arg-bin=vrcfriendview={}",
        output.display()
    );
}

fn resource_compiler() -> PathBuf {
    let sdk = env::var_os("WindowsSdkDir").map(PathBuf::from).or_else(|| {
        env::var_os("ProgramFiles(x86)").map(|root| PathBuf::from(root).join("Windows Kits/10"))
    });
    let host_tools = match env::var("HOST").unwrap_or_default().split('-').next() {
        Some("aarch64") => "arm64",
        Some("i686") => "x86",
        _ => "x64",
    };
    sdk.and_then(|sdk| {
        let mut versions: Vec<_> = std::fs::read_dir(sdk.join("bin"))
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        versions.sort();
        versions
            .into_iter()
            .rev()
            .map(|path| path.join(host_tools).join("rc.exe"))
            .find(|compiler| compiler.is_file())
    })
    .unwrap_or_else(|| PathBuf::from("rc.exe"))
}
