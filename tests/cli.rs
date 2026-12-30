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

#[test]
fn printf_command_formats_buffer_and_ranges() {
    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "42; printf x"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2a\n");

    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "0x1234; [15:4] printf x"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "123\n");

    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "-42; printf 0x; printf d; printf 0b"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "-0x2a\n-42\n-0b101010\n");

    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "65; printf c; printf p0x; printf X"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "'A'\n0x00000041\n41\n");

    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "0xabcd; [7:0] printf pb; [15:8] printf 0X"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "11001101\n0xAB\n");

    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", "42; printf x; +1", "-f", "d"])
        .output()
        .unwrap();
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2a\n43\n");

    for invalid_cmd in ["42; printf", "42; printf z", "42; [40:0] printf x", "42; [3:5] printf x"] {
        let output = Command::new(env!("CARGO_BIN_EXE_binc"))
            .args(["-e", invalid_cmd])
            .output()
            .unwrap();
        assert!(!output.status.success(), "expected failure for '{}'", invalid_cmd);
    }
}
