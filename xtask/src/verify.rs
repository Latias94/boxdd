use std::{fs, path::Path, process::Command};

use crate::{Result, capture, cargo, output_text, run, target_dir};

const WASM_TARGET: &str = "wasm32-unknown-unknown";
const FEATURE: &str = "double-precision";
const PRECISION_ARGS: [&[&str]; 2] = [&[], &["--features", FEATURE]];

pub fn wasm(root: &Path) -> Result {
    let target_dir = target_dir(root)?;
    let module = target_dir
        .join(WASM_TARGET)
        .join("release/boxdd_wasm_smoke.wasm");
    let runner = root.join("examples-wasm/wasm-smoke/run.mjs");
    for precision in ["single", "double"] {
        let mut build = cargo(root);
        build
            .args([
                "build",
                "--locked",
                "--release",
                "--target",
                WASM_TARGET,
                "-p",
                "boxdd-wasm-smoke",
                "--target-dir",
            ])
            .arg(&target_dir);
        if precision == "double" {
            build.args(["--features", FEATURE]);
        }
        run(&mut build)?;
        run(Command::new("node")
            .current_dir(root)
            .arg(&runner)
            .arg(&module)
            .arg(precision))?;
    }
    Ok(())
}

pub fn native(root: &Path) -> Result {
    run(cargo(root).args(["test", "--locked", "-p", "xtask"]))?;

    for precision in PRECISION_ARGS {
        run(cargo(root)
            .args(["test", "--locked", "-p", "boxdd-abi-probe", "--test", "abi"])
            .args(precision))?;
        run(cargo(root)
            .args([
                "run",
                "--locked",
                "-p",
                "boxdd-abi-probe",
                "--bin",
                "abi-ctest",
            ])
            .args(precision))?;
    }

    for precision in PRECISION_ARGS {
        run(cargo(root)
            .args([
                "nextest",
                "run",
                "--locked",
                "-p",
                "boxdd",
                "-p",
                "boxdd-sys",
                "-p",
                "bevy_boxdd",
            ])
            .args(precision))?;
    }

    for features in [
        "serde,mint,nalgebra,glam,bytemuck",
        "double-precision,serde,mint,nalgebra,glam,bytemuck",
    ] {
        run(cargo(root).args([
            "nextest",
            "run",
            "--locked",
            "-p",
            "boxdd",
            "--features",
            features,
        ]))?;
    }

    run(cargo(root).args([
        "test",
        "--locked",
        "--doc",
        "-p",
        "boxdd",
        "-p",
        "bevy_boxdd",
    ]))?;

    run(cargo(root).args(["check", "--locked", "--workspace", "--all-targets"]))?;
    run(cargo(root).args([
        "check",
        "--locked",
        "-p",
        "bevy_boxdd",
        "--all-targets",
        "--all-features",
    ]))?;

    for example in [
        "falling_box",
        "revolute_motor",
        "queries",
        "contact_and_sensor_events",
        "chain_terrain",
        "buoyancy",
        "child_colliders",
    ] {
        run(cargo(root).args(["run", "--locked", "-p", "bevy_boxdd", "--example", example]))?;
    }

    for precision in PRECISION_ARGS {
        panic_abort(root, precision)?;
    }
    precision_contract(root)
}

fn panic_abort(root: &Path, precision: &[&str]) -> Result {
    let output = capture(
        cargo(root)
            .args([
                "run",
                "--locked",
                "--quiet",
                "--profile",
                "panic-abort-probe",
                "-p",
                "boxdd-panic-abort-probe",
            ])
            .args(precision),
    )?;
    let text = output_text(&output);
    if output.status.success()
        || !text.contains("boxdd-panic-abort-probe: callback-entered")
        || !text.contains("intentional panic=abort callback probe")
        || text.contains("boxdd-panic-abort-probe: after-query")
    {
        return Err(format!(
            "panic-abort probe reached an unexpected outcome ({})\n{text}",
            output.status
        )
        .into());
    }
    println!("panic-abort probe: terminated in the callback");
    Ok(())
}

fn precision_contract(root: &Path) -> Result {
    let fixture = root.join("tools/precision-contract");
    let manifest = fixture.join("Cargo.toml");
    let target_dir = target_dir(root)?.join("precision-contract");
    let cases = [
        ("single", "single", None, None),
        ("double", "double", None, None),
        (
            "mixed dependency",
            "mixed-dependency",
            None,
            Some("mixed-dependency.txt"),
        ),
        (
            "C double, Rust single",
            "single",
            Some("-DBOX2D_DOUBLE_PRECISION=1"),
            Some("external-precision-override.txt"),
        ),
        (
            "C single, Rust double",
            "double",
            Some("-UBOX2D_DOUBLE_PRECISION"),
            Some("external-precision-override.txt"),
        ),
    ];
    for (label, feature, cflags, diagnostic_file) in cases {
        let mut check = cargo(root);
        check
            .args([
                "check",
                "--locked",
                "--quiet",
                "--color",
                "never",
                "--manifest-path",
            ])
            .arg(&manifest)
            .args(["--target-dir"])
            .arg(&target_dir)
            .args(["--features", feature]);
        if let Some(flags) = cflags {
            check.env("CFLAGS", flags);
        }
        let output = capture(&mut check)?;
        let text = output_text(&output);
        let passed = match diagnostic_file {
            None => output.status.success(),
            Some(file) => {
                let expected = fs::read_to_string(fixture.join("expected").join(file))?;
                let marker = expected.split(';').next().unwrap_or_default().trim();
                !output.status.success() && !marker.is_empty() && text.contains(marker)
            }
        };
        if !passed {
            return Err(format!(
                "precision contract {label} had an unexpected outcome ({})\n{text}",
                output.status
            )
            .into());
        }
        println!("precision contract {label}: ok");
    }
    Ok(())
}
