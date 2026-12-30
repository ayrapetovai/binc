use std::process::Command;

#[test]
fn command_line_is_only_logged_at_trace_level() {
    for verbosity in ["-vvv", "-vvvv"] {
        let output = Command::new(env!("CARGO_BIN_EXE_binc"))
            .args([verbosity, "-e", "42", "-f", "d"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"42\n");
        let logs = String::from_utf8(output.stderr).unwrap();
        if verbosity == "-vvvv" {
            assert!(logs.contains(r#"Command line arguments: ["-vvvv", "-e", "42", "-f", "d"]"#));
        } else {
            assert!(!logs.contains("Command line arguments:"));
        }
    }
}
