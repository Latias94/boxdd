mod inventory;
mod verify;

use std::{
    env,
    error::Error,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Output},
};

type Result<Value = ()> = std::result::Result<Value, Box<dyn Error>>;

const USAGE: &str = "Usage: cargo run -p xtask -- <command>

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
            .args(["check", "-p", "boxdd-sys", "--features", features])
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
    match env::var_os("CARGO_TARGET_DIR").or_else(|| env::var_os("CARGO_BUILD_TARGET_DIR")) {
        Some(path) => Ok(env::current_dir()?.join(path)),
        None => Ok(root.join("target")),
    }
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
