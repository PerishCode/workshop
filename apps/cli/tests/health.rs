use std::process::Command;

#[test]
fn health() {
    let output = Command::new(env!("CARGO_BIN_EXE_workshop"))
        .arg("health")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"ready\n");
}
