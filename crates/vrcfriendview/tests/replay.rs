use std::{path::Path, process::Command};

#[test]
fn replay_checks_favorite_safety() {
    let scenario = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/session.txt");
    let result = Command::new(env!("CARGO_BIN_EXE_vrcfriendview"))
        .args(["replay"])
        .arg(scenario)
        .output()
        .unwrap();

    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    assert!(output.contains("save=World result=AlreadySaved"));
    assert!(output.contains("save=Avatar result=Unconfirmed"));
    assert!(output.contains("friends=1"));
}
