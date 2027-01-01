use std::process::Command;

fn check(expr: &str, format: &str, expected: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_binc"))
        .args(["-e", expr, "-f", format])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}: {}",
        expr,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        expected,
        "{}",
        expr
    );
}

#[test]
fn switches_reinterpret_bits_and_ranges_stay_raw() {
    check("float32; 0x3f800000; +1", "d", "2");
    check("float64; 0x8000000000000000", "d", "-0");
    check(
        "0x3f800000; float32; printf d; [31]=1; printf x",
        "d",
        "1\nbf800000\n-1",
    );
    check(
        "float64; =-2.5; [62:52] printf d; printf 0X; int64; unsigned",
        "x",
        "1024\n0xC004000000000000\nc004000000000000",
    );
    check(
        "float32; 1.0; [30:23]+1; [0]=1; [0] printf d",
        "x",
        "1\n40000001",
    );
}

#[test]
fn decimals_and_arithmetic_follow_the_selected_precision() {
    check("-1.25; +0.25", "d", "-1");
    check("=-3; +0.5", "d", "-2.5");
    check("unsigned; 0xffffffff; +1.0", "x", "4f800000");
    check("int64; 2; *3.25", "d", "6.5");
    check("1; <1.5; <<1", "d", "yes\n2");
    check("1.25; +.25; *2; /4; -0.5", "d", "0.25");
    check("float32; 16777216; +1; -16777216", "d", "0");
    check("float64; 16777216; +1; -16777216", "d", "1");
    check("float64; =-1.25e+2; /-2.5; % 3", "d", "2");
    check("float32; 1e-3; +0.999", "d", "1");
    check("float64; 2.25; root; pow; +[]", "d", "4.5");
    check("float32; 8; root 3; pow 4", "d", "16");
}

#[test]
fn signs_special_values_and_comparisons() {
    check("float32; =-0; printf x; !", "x", "80000000\n0");
    check(
        "float64; =-1.5; <0; > -2; ==-1.5; !",
        "d",
        "yes\nyes\nyes\n1.5",
    );
    check("float32; 1; /0; printf d; *0; ==[]", "d", "inf\nno\nNaN");
    check("float64; =-inf; <0; NaN; ==NaN", "d", "yes\nno\nNaN");
    check("float64; =-0d1.5; printf 0d; +0D2", "d", "-0d1.5\n0.5");
    check("float32; 1.000000059604644775390626", "x", "3f800001");
    check("float32; 1; +eps", "x", "3f800001");
}

#[test]
fn rejects_invalid_widths_and_partial_float_literals_without_panicking() {
    for expr in [
        "float",
        "float16",
        "float128",
        "float-32",
        "float32.0",
        "float64; 1.2.3",
        "float32; [7:0]=1.5",
        "float32; 2e-",
        "float32; +",
        "float64; [90:80] +1",
        "int8; 1.0",
        "float32; [7:0]%0",
        "float64; [2:1]%[0]",
        "[7:0] float32",
        "float' '",
        "float0x20",
        "float32; =0d",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_binc"))
            .args(["-e", expr])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{}", expr);
        assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
    }
}
