use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::Path,
    process::Command,
};

use crate::{Result, capture, output_text};

const SUBMODULE: &str = "boxdd-sys/third-party/box2d";
const INVENTORY: &str = "xtask/api-inventory.toml";
const HEADER: &str = "\
# Each public function is classified once. Review `planned` entries after an update.
# `safe` has a public safe Rust wrapper or a safe Rust equivalent.
# `sys-only` deliberately exposes the function only through raw FFI.
# Raw allocation, snapshot, recording and replay belong to `boxdd-sys`.
";

pub fn run(root: &Path, check: bool) -> Result {
    let upstream = root.join(SUBMODULE);
    let names = scan_headers(&upstream.join("include/box2d"))?;
    let revision = upstream_revision(&upstream)?;
    let path = root.join(INVENTORY);
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) if !check && error.kind() == std::io::ErrorKind::NotFound => {
            "[functions]\n".to_owned()
        }
        Err(error) => return Err(format!("{}: {error}", path.display()).into()),
    };
    let inventory: toml::Table = source
        .parse()
        .map_err(|error| format!("{INVENTORY}: {error}"))?;
    let statuses = read_statuses(&inventory)?;

    if check {
        let classified: BTreeSet<_> = statuses.keys().map(|name| (*name).to_owned()).collect();
        let missing: Vec<_> = names.difference(&classified).collect();
        let removed: Vec<_> = classified.difference(&names).collect();
        if inventory
            .get("upstream_revision")
            .and_then(toml::Value::as_str)
            != Some(&revision)
            || !missing.is_empty()
            || !removed.is_empty()
        {
            return Err(format!(
                "{INVENTORY} must match Box2D {revision}\nunclassified: {missing:?}\nremoved: {removed:?}\nrun `cargo run --locked -p xtask -- api-inventory` and review new entries"
            ).into());
        }
        for (path, double_precision) in [
            ("boxdd-sys/src/bindings_single.rs", false),
            ("boxdd-sys/src/bindings_double.rs", true),
        ] {
            let bindings =
                fs::read_to_string(root.join(path)).map_err(|error| format!("{path}: {error}"))?;
            let missing = missing_binding_functions(&classified, &bindings, double_precision);
            if !missing.is_empty() {
                return Err(format!(
                    "{path} is missing public functions from {INVENTORY}: {}\nrun `cargo run --locked -p xtask -- bindgen-sync`",
                    missing.join(", ")
                )
                .into());
            }
        }
        let count = |status| statuses.values().filter(|value| **value == status).count();
        println!(
            "Box2D {revision}: {} public functions ({} safe, {} sys-only, {} planned)",
            names.len(),
            count("safe"),
            count("sys-only"),
            count("planned")
        );
    } else {
        let mut refreshed = format!("{HEADER}upstream_revision = \"{revision}\"\n\n[functions]\n");
        for name in &names {
            let status = statuses.get(name.as_str()).copied().unwrap_or("planned");
            writeln!(refreshed, "{name} = \"{status}\"")?;
        }
        if refreshed != source {
            fs::write(&path, refreshed).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        println!(
            "Refreshed {INVENTORY} ({} functions). Review planned entries.",
            names.len()
        );
    }
    Ok(())
}

fn missing_binding_functions<'a>(
    classified: &'a BTreeSet<String>,
    bindings: &str,
    double_precision: bool,
) -> Vec<&'a str> {
    let declared: BTreeSet<_> = bindings
        .lines()
        .filter_map(|line| {
            let declaration = line.trim_start().strip_prefix("pub fn ")?;
            let (name, _) = declaration.split_once('(')?;
            Some(match (double_precision, name.trim_end()) {
                (true, "b2CreateWorldDoublePrecision") => "b2CreateWorld",
                (_, name) => name,
            })
        })
        .collect();
    classified
        .iter()
        .map(String::as_str)
        .filter(|name| !declared.contains(name))
        .collect()
}

fn read_statuses(inventory: &toml::Table) -> Result<BTreeMap<&str, &str>> {
    if inventory
        .keys()
        .any(|key| key != "upstream_revision" && key != "functions")
    {
        return Err(format!("{INVENTORY} has an unknown top-level key").into());
    }
    let functions = inventory
        .get("functions")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("{INVENTORY} is missing its [functions] table"))?;
    functions
        .iter()
        .map(|(name, status)| match status.as_str() {
            Some(status @ ("safe" | "sys-only" | "planned")) => Ok((name.as_str(), status)),
            _ => Err(format!("{INVENTORY}: {name} must be safe, sys-only or planned").into()),
        })
        .collect()
}

fn upstream_revision(upstream: &Path) -> Result<String> {
    let output = capture(Command::new("git").current_dir(upstream).args([
        "rev-parse",
        "--show-prefix",
        "HEAD",
    ]))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines();
    if output.status.success()
        && lines.next() == Some("")
        && let Some(revision) = lines.next()
    {
        return Ok(revision.to_owned());
    }
    Err(format!(
        "could not read the Box2D submodule revision. Run `git submodule update --init`\n{}",
        output_text(&output)
    )
    .into())
}

fn scan_headers(headers: &Path) -> Result<BTreeSet<String>> {
    let entries = fs::read_dir(headers).map_err(|error| {
        format!(
            "{}: {error}. Run `git submodule update --init`",
            headers.display()
        )
    })?;
    let mut names = BTreeSet::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "h") {
            let source = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            for name in
                header_functions(&source).map_err(|error| format!("{}: {error}", path.display()))?
            {
                if !names.insert(name.to_owned()) {
                    return Err(format!(
                        "{}: duplicate B2_API declaration for {name}",
                        path.display()
                    )
                    .into());
                }
            }
        }
    }
    if names.is_empty() {
        return Err("no B2_API functions found in the Box2D public headers".into());
    }
    Ok(names)
}

fn header_functions(source: &str) -> Result<Vec<String>> {
    let mut directive = false;
    let code = strip_comments(source)?;
    let code = code
        .lines()
        .filter(|line| {
            let skip = directive || line.trim_start().starts_with('#');
            directive = skip && line.trim_end().ends_with('\\');
            !skip
        })
        .collect::<Vec<_>>()
        .join("\n");

    let ident = |character: char| character.is_ascii_alphanumeric() || character == '_';
    let mut names = Vec::new();
    for (index, marker) in code.match_indices("B2_API") {
        let rest = &code[index + marker.len()..];
        if code[..index].chars().next_back().is_some_and(ident) || rest.starts_with(ident) {
            continue;
        }
        let name = rest
            .split_once(';')
            .and_then(|(declaration, _)| declaration.split_once('('))
            .and_then(|(prefix, _)| {
                prefix
                    .rsplit(|character| !ident(character))
                    .find(|part| !part.is_empty())
            })
            .filter(|name| name.starts_with("b2"))
            .ok_or_else(|| {
                format!(
                    "unsupported B2_API declaration: {}",
                    rest.trim_start().lines().next().unwrap_or_default()
                )
            })?;
        names.push(name.to_owned());
    }
    Ok(names)
}

fn strip_comments(mut source: &str) -> Result<String> {
    let mut stripped = String::with_capacity(source.len());
    while let Some(start) = source.find('/') {
        stripped.push_str(&source[..start]);
        source = &source[start..];
        if let Some(block) = source.strip_prefix("/*") {
            let (comment, rest) = block
                .split_once("*/")
                .ok_or("unterminated C block comment")?;
            stripped.push(' ');
            stripped.extend(comment.chars().filter(|&character| character == '\n'));
            source = rest;
        } else if source.starts_with("//") {
            source = source.find('\n').map_or("", |end| &source[end..]);
        } else {
            stripped.push('/');
            source = &source[1..];
        }
    }
    stripped.push_str(source);
    Ok(stripped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_multiline_declarations_and_ignores_comments_and_macros() {
        let header = "\
#define B2_API export
#define EXAMPLE \\
    B2_API void b2Macro(void)
/* B2_API int b2Old(void); */
B2_API const float* /* description */
    b2First(void);
// B2_API int b2Ignored(void);
extern int NOT_B2_API;
B2_API int b2Second(
    int value);
";
        assert_eq!(header_functions(header).unwrap(), ["b2First", "b2Second"]);
    }

    #[test]
    fn rejects_an_unrecognized_export() {
        assert!(header_functions("B2_API extern int b2Global;").is_err());
    }

    #[test]
    fn checks_function_declarations_in_each_precision() {
        let classified = BTreeSet::from(["b2CreateWorld".into(), "b2DestroyWorld".into()]);
        let single = "\
unsafe extern \"C\" {
    pub fn b2CreateWorld(def: *const b2WorldDef) -> b2WorldId;
    pub fn b2DestroyWorld(
        id: b2WorldId,
    );
}
";
        let double = single.replace("b2CreateWorld", "b2CreateWorldDoublePrecision");
        assert!(missing_binding_functions(&classified, single, false).is_empty());
        assert!(missing_binding_functions(&classified, &double, true).is_empty());
        assert_eq!(
            missing_binding_functions(&classified, &double, false),
            ["b2CreateWorld"]
        );
        let incomplete = double.replace("pub fn b2DestroyWorld", "// pub fn b2DestroyWorld");
        assert_eq!(
            missing_binding_functions(&classified, &incomplete, true),
            ["b2DestroyWorld"]
        );
    }
}
