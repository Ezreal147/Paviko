use std::process::Command;
#[test]
fn replay_does_not_require_hardware() {
    let out = Command::new(env!("CARGO_BIN_EXE_ble-probe"))
        .args(["replay", "../../fixtures/synthetic.txt"])
        .output()
        .unwrap();
    let log = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success());
    for word in [
        "valid=4",
        "invalid=1",
        "repeats=1",
        "jumps=1",
        "presses=1",
        "270000 neutral",
        "310000 disconnect",
        "xbox=1000",
    ] {
        assert!(log.contains(word), "{word}: {log}")
    }
}
#[test]
fn bad_input_has_failure_exit() {
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_ble-probe"))
            .args(["replay", "../../Cargo.toml"])
            .output()
            .unwrap()
            .status
            .success()
    );
}
#[test]
fn help_lists_capture() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ble-probe"))
            .args(args)
            .output()
            .unwrap()
    };
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("capture"));
}
