use std::{
    env,
    path::{Path, PathBuf},
};

const CALLBACK_TYPES: [&str; 18] = [
    "b2AllocCallbackFcn",
    "b2AssertCallbackFcn",
    "b2CastResultCallbackFcn",
    "b2CustomFilterCallbackFcn",
    "b2EnqueueTaskCallbackFcn",
    "b2FinishTaskCallbackFcn",
    "b2FreeCallbackFcn",
    "b2FrictionCallbackFcn",
    "b2LogCallbackFcn",
    "b2OverlapResultCallbackFcn",
    "b2PlaneResultCallbackFcn",
    "b2PreContinuousCallbackFcn",
    "b2PreSolveCallbackFcn",
    "b2RestitutionCallbackFcn",
    "b2TaskCallbackFcn",
    "b2TreeBoxCastCallbackFcn",
    "b2TreeQueryCallbackFcn",
    "b2TreeRayCastCallbackFcn",
];

fn main() {
    if let Err(error) = run() {
        panic!("failed to build Box2D ABI probe: {error}");
    }
}

fn run() -> Result<(), String> {
    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").map_err(|error| format!("CARGO_MANIFEST_DIR: {error}"))?,
    );
    let workspace_root = manifest_dir
        .parent()
        .and_then(|parent| parent.parent())
        .ok_or_else(|| "ABI probe manifest has no workspace root".to_owned())?;
    let double_precision = env::var_os("CARGO_FEATURE_DOUBLE_PRECISION").is_some();
    let public_include = workspace_root.join("boxdd-sys/third-party/box2d/include");

    let c_source = manifest_dir.join("src/abi_callbacks.c");
    let mixed_source = manifest_dir.join("src/abi_mixed_precision.c");

    compile_c_source(
        &c_source,
        &public_include,
        "boxdd_abi_probe",
        double_precision.then_some("BOX2D_DOUBLE_PRECISION"),
    );
    compile_c_source(
        &mixed_source,
        &public_include,
        "boxdd_abi_probe_mixed",
        double_precision.then_some("BOXDD_ABI_SELECTED_DOUBLE"),
    );
    generate_ctest(workspace_root, &public_include, double_precision)?;

    println!(
        "cargo:rerun-if-changed={}",
        public_include.join("box2d").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace_root
            .join("boxdd-sys/src/bindings_single.rs")
            .display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        workspace_root
            .join("boxdd-sys/src/bindings_double.rs")
            .display()
    );
    println!("cargo:rerun-if-changed={}", c_source.display());
    println!("cargo:rerun-if-changed={}", mixed_source.display());
    Ok(())
}

fn generate_ctest(
    workspace_root: &Path,
    public_include: &Path,
    double_precision: bool,
) -> Result<(), String> {
    let bindings = workspace_root
        .join("boxdd-sys/src")
        .join(if double_precision {
            "bindings_double.rs"
        } else {
            "bindings_single.rs"
        });
    let mut generator = ctest::TestGenerator::new();
    generator
        .header("box2d/box2d.h")
        .include(public_include)
        .edition(2024)
        .skip_const(|constant| constant.ident().starts_with("B2_"))
        .rename_constant(|constant| {
            // Bindgen prefixes each C enum value with its enum type name.
            constant
                .ident()
                .split_once('_')
                .map(|(_, name)| name.to_owned())
        })
        .skip_struct(|struct_| {
            matches!(
                struct_.ident(),
                "b2DynamicTree" | "b2Recording" | "b2Replay"
            )
        })
        .rename_type(|type_| CALLBACK_TYPES.contains(&type_).then(|| format!("{type_}*")))
        .rename_struct_field(|_, field| {
            field
                .ident()
                .strip_suffix('_')
                .filter(|name| matches!(*name, "box" | "type"))
                .map(str::to_owned)
        })
        .rename_fn(move |function| {
            (double_precision && function.ident() == "b2CreateWorldDoublePrecision")
                .then(|| "b2CreateWorld".to_owned())
        });
    if double_precision {
        generator.define("BOX2D_DOUBLE_PRECISION", Some("1"));
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        generator.flag("/wd4201");
        // MSVC gives non-negative C enums a signed `int` underlying type, while Unix/Wasm
        // compilers give them `unsigned int`. Both share identical 4-byte layout and ABI for all
        // Box2D enum values (< 2^31), so skip signedness-only checks on pregenerated `c_uint`
        // aliases when targeting MSVC.
        generator.skip_signededness(|name| {
            matches!(
                name,
                "b2BodyType"
                    | "b2ChainStatus"
                    | "b2HexColor"
                    | "b2JointType"
                    | "b2ReplayQueryType"
                    | "b2ShapeType"
                    | "b2TOIState"
                    | "b2TaskType"
            )
        });
    }
    ctest::generate_test(&mut generator, &bindings, "abi_ctest.rs")
        .map(|_| ())
        .map_err(|error| format!("generate compiler-backed ABI conformance tests: {error}"))
}

fn compile_c_source(source: &Path, include_dir: &Path, library: &str, define: Option<&str>) {
    let mut build = cc::Build::new();
    build.file(source).include(include_dir);
    if let Some(define) = define {
        build.define(define, Some("1"));
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        build.flag_if_supported("/std:c17");
    } else {
        build.flag_if_supported("-std=c17");
    }
    build.compile(library);
}
