mod inventory;
mod verify;

use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Output},
};

type Result<Value = ()> = std::result::Result<Value, Box<dyn Error>>;

const USAGE: &str = "Usage: cargo run --locked -p xtask -- <command>

  bindgen-sync             Update single- and double-precision bindings
  api-inventory [--check]  Refresh or check the public C API inventory
  verify-wasm              Build and run both zero-import WASM smoke tests
  verify [--native]        Run all checks, or only the native checks";

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask is in the workspace root");
    match dispatch(root, &env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(root: &Path, args: &[String]) -> Result {
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["bindgen-sync"] => bindgen_sync(root),
        ["api-inventory"] => inventory::run(root, false),
        ["api-inventory", "--check"] => inventory::run(root, true),
        ["verify-wasm"] => verify::wasm(root),
        ["verify", "--native"] => verify::native(root),
        ["verify"] => {
            verify::native(root)?;
            inventory::run(root, true)?;
            verify::wasm(root)
        }
        _ => Err(format!("unexpected arguments: {args:?}\n{USAGE}").into()),
    }
}

fn bindgen_sync(root: &Path) -> Result {
    for features in ["bindgen", "bindgen,double-precision"] {
        run(cargo(root)
            .args([
                "check",
                "--locked",
                "-p",
                "boxdd-sys",
                "--features",
                features,
            ])
            .env("BOXDD_SYS_WRITE_BINDINGS", "1"))?;
    }
    Ok(())
}

fn cargo(root: &Path) -> Command {
    let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root);
    command
}

fn target_dir(root: &Path) -> Result<PathBuf> {
    // Preserve Cargo's resolution of relative environment and config paths from the caller's cwd.
    let output = capture(
        cargo(root)
            .current_dir(env::current_dir()?)
            .args([
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--no-deps",
                "--manifest-path",
            ])
            .arg(root.join("Cargo.toml")),
    )?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed ({})\n{}",
            output.status,
            output_text(&output)
        )
        .into());
    }
    cargo_target_directory(std::str::from_utf8(&output.stdout)?)
}

fn cargo_target_directory(metadata: &str) -> Result<PathBuf> {
    // Read only the top-level field. Package and workspace metadata can have keys of their own.
    let mut depth = 0;
    let mut string_start = None;
    let mut escaped = false;
    let mut target_key = false;
    for (index, byte) in metadata.bytes().enumerate() {
        if let Some(start) = string_start {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string_start = None;
                let string = &metadata[start..=index];
                if target_key {
                    // Cargo's JSON string escapes are also valid in TOML basic strings.
                    let assignment = format!("path = {}", string.replace('\u{7f}', "\\u007f"));
                    let table: toml::Table = assignment.parse()?;
                    return table["path"]
                        .as_str()
                        .map(PathBuf::from)
                        .ok_or_else(|| "cargo metadata target_directory must be a path".into());
                }
                target_key = depth == 1
                    && string == "\"target_directory\""
                    && metadata[index + 1..].trim_start().starts_with(':');
            }
        } else {
            match byte {
                b'{' | b'[' => depth += 1,
                b'}' | b']' => depth -= 1,
                b'"' => string_start = Some(index),
                _ => {}
            }
        }
    }
    Err("cargo metadata did not contain target_directory".into())
}

fn run(command: &mut Command) -> Result {
    println!("> {command:?}");
    let status = command
        .status()
        .map_err(|error| format!("could not run {command:?}: {error}"))?;
    if !status.success() {
        return Err(format!("{command:?} failed ({status})").into());
    }
    Ok(())
}

fn capture(command: &mut Command) -> Result<Output> {
    println!("> {command:?}");
    command
        .output()
        .map_err(|error| format!("could not run {command:?}: {error}").into())
}

fn output_text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_top_level_cargo_target_path() {
        let metadata = r#"{"packages":[{"metadata":{"target_directory":"ignored"}}],
            "target_directory":"C:\\Rust work\\target", "metadata":{"target_directory":"ignored"}}"#;
        assert_eq!(
            cargo_target_directory(metadata).unwrap(),
            PathBuf::from(r"C:\Rust work\target")
        );
    }
}
