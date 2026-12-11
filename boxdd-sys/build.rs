use std::env;
use std::path::{Path, PathBuf};

/// Upstream Box2D C source files matching `third-party/box2d/src/CMakeLists.txt`.
const BOX2D_C_SOURCES: &[&str] = &[
    "aabb.c",
    "arena_allocator.c",
    "bitset.c",
    "body.c",
    "broad_phase.c",
    "chain_builder.c",
    "constraint_graph.c",
    "contact.c",
    "contact_solver.c",
    "contact_solver_w4.c",
    "core.c",
    "distance.c",
    "distance_joint.c",
    "dynamic_tree.c",
    "geometry.c",
    "hull.c",
    "id_pool.c",
    "island.c",
    "joint.c",
    "manifold.c",
    "math_functions.c",
    "motion_lock_joint.c",
    "motor_joint.c",
    "mover.c",
    "mover_joint.c",
    "physics_world.c",
    "pogo_joint.c",
    "prismatic_joint.c",
    "recording.c",
    "replay.c",
    "revolute_joint.c",
    "scheduler.c",
    "sensor.c",
    "shape.c",
    "simd.c",
    "snapshot.c",
    "solver.c",
    "solver_set.c",
    "table.c",
    "task.c",
    "timer.c",
    "types.c",
    "weld_joint.c",
    "wheel_joint.c",
];

/// Wide (8-lane AVX2) contact solver compiled with per-file AVX2 flags on x86_64 MSVC/MinGW
/// to match upstream `src/CMakeLists.txt` runtime CPUID dispatch.
const BOX2D_WIDE_SOLVER_SOURCE: &str = "contact_solver_w8.c";

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target = env::var("TARGET").expect("TARGET");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").expect("CARGO_CFG_TARGET_ARCH");
    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS");
    let target_family = env::var("CARGO_CFG_TARGET_FAMILY").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let double_precision = env::var_os("CARGO_FEATURE_DOUBLE_PRECISION").is_some();
    let disable_simd = env::var_os("CARGO_FEATURE_DISABLE_SIMD").is_some();
    let validate = env::var_os("CARGO_FEATURE_VALIDATE").is_some();

    reject_precision_macro_overrides(&target);

    let box2d_root = manifest_dir.join("third-party").join("box2d");
    let box2d_include = box2d_root.join("include");
    let box2d_headers = box2d_include.join("box2d");
    let box2d_src = box2d_root.join("src");

    println!("cargo:rerun-if-env-changed=BOX2D_LIB_DIR");
    println!("cargo:rerun-if-env-changed=BOXDD_SYS_WRITE_BINDINGS");
    println!("cargo:rerun-if-env-changed=DOCS_RS");
    println!("cargo:rerun-if-changed={}", box2d_headers.display());
    println!("cargo:rerun-if-changed={}", box2d_src.display());

    // Resolve bindings file (bindgen feature or checked-in pregenerated file).
    let bindings_file = resolve_bindings(
        &manifest_dir,
        &out_dir,
        &box2d_include,
        &target,
        double_precision,
    );
    println!(
        "cargo:rustc-env=BOXDD_SYS_BINDINGS_FILE={}",
        bindings_file.display()
    );

    // docs.rs only needs Rust types/signatures, not compiled C archives.
    if env::var_os("DOCS_RS").is_some() {
        return;
    }

    // Match the libm linkage in Box2D's src/CMakeLists.txt.
    let needs_libm = target_family == "unix"
        && !matches!(
            target_os.as_str(),
            "macos" | "ios" | "tvos" | "watchos" | "visionos" | "emscripten"
        );

    // Optional escape hatch for linking a pre-built static libbox2d.
    if let Some(lib_dir) = env::var_os("BOX2D_LIB_DIR") {
        let lib_dir = PathBuf::from(lib_dir);
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
        println!("cargo:rustc-link-lib=static=box2d");
        if needs_libm {
            println!("cargo:rustc-link-lib=m");
        }
        return;
    }

    // Verify vendored sources are present.
    assert!(
        box2d_headers.join("box2d.h").is_file(),
        "missing vendored Box2D headers at {}; run `git submodule update --init`",
        box2d_headers.display()
    );

    let is_wasm32_unknown = target_arch == "wasm32" && target_os == "unknown";
    let wasm_shim_dir = manifest_dir.join("wasm-shim");
    if is_wasm32_unknown {
        println!("cargo:rerun-if-changed={}", wasm_shim_dir.display());
    }

    let make_build = || {
        let mut build = cc::Build::new();
        build.include(&box2d_include).include(&box2d_src);

        if is_wasm32_unknown {
            build
                .include(&wasm_shim_dir)
                .flag("-nostdlibinc")
                .flag("-fno-exceptions")
                .flag("-fvisibility=hidden")
                .define("BOX2D_DISABLE_SIMD", Some("1"));
        }

        if double_precision {
            build.define("BOX2D_DOUBLE_PRECISION", Some("1"));
        }
        if disable_simd {
            build.define("BOX2D_DISABLE_SIMD", Some("1"));
        }
        let compiler = build.get_compiler();
        if validate {
            build
                .define("BOX2D_VALIDATE", Some("1"))
                .define("B2_ENABLE_ASSERT", Some("1"))
                .flag_if_supported(if compiler.is_like_msvc() {
                    "/UNDEBUG"
                } else {
                    "-UNDEBUG"
                });
        }
        if compiler.is_like_msvc() {
            build.flag("/std:c17");
            if compiler.is_like_clang_cl() {
                build.flag("/clang:-ffp-contract=off");
            }
            // Match Rust CRT linkage when targeting static MSVC CRT.
            let features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
            if features.split(',').any(|f| f == "crt-static") {
                build.static_crt(true);
            }
        } else {
            build
                .flag("-std=c17")
                .flag_if_supported("-ffp-contract=off")
                .flag_if_supported("-fvisibility=hidden");
        }

        build.warnings(false);
        build
    };

    // Compile all standard Box2D translation units.
    let mut main_build = make_build();
    for file in BOX2D_C_SOURCES {
        main_build.file(box2d_src.join(file));
    }
    if is_wasm32_unknown {
        main_build.file(wasm_shim_dir.join("boxdd_wasm_shim.c"));
    }

    // Compile contact_solver_w8.c either inline or in a separate archive when MSVC/MinGW needs
    // per-file AVX2 options (matches upstream `src/CMakeLists.txt:190-199`).
    let wide_path = box2d_src.join(BOX2D_WIDE_SOLVER_SOURCE);
    let is_x86 = matches!(target_arch.as_str(), "x86_64" | "x86");
    let compiler = main_build.get_compiler();
    let needs_separate_w8 = !disable_simd
        && is_x86
        && !is_wasm32_unknown
        && ((compiler.is_like_msvc() && !compiler.is_like_clang_cl())
            || (target_env == "gnu" && target_os == "windows" && compiler.is_like_gnu()));

    if needs_separate_w8 {
        main_build.compile("box2d");
        let mut w8_build = make_build();
        w8_build.file(&wide_path);
        if compiler.is_like_msvc() {
            w8_build.flag("/arch:AVX2");
        } else {
            w8_build.flag("-Wa,-muse-unaligned-vector-move");
        }
        w8_build.compile("box2d_w8");
    } else if is_wasm32_unknown {
        main_build.file(&wide_path);
        let objects = main_build.compile_intermediates();
        let archive_path = out_dir.join("libbox2d.a");
        write_wasm_gnu_archive(&archive_path, &objects)
            .expect("failed to write GNU archive for wasm32-unknown-unknown");
        println!("cargo:rustc-link-search=native={}", out_dir.display());
        println!("cargo:rustc-link-lib=static=box2d");
    } else {
        main_build.file(&wide_path);
        main_build.compile("box2d");
    }

    if needs_libm {
        println!("cargo:rustc-link-lib=m");
    }
}

fn reject_precision_macro_overrides(target: &str) {
    let normalized_target = target.replace('-', "_");
    let target_keys = [
        format!("CFLAGS_{target}"),
        format!("CFLAGS_{normalized_target}"),
        format!("{target}_CFLAGS"),
        format!("{normalized_target}_CFLAGS"),
        format!("BINDGEN_EXTRA_CLANG_ARGS_{target}"),
        format!("BINDGEN_EXTRA_CLANG_ARGS_{normalized_target}"),
    ];
    for key in [
        "CFLAGS",
        "CPPFLAGS",
        "CL",
        "_CL_",
        "HOST_CFLAGS",
        "TARGET_CFLAGS",
        "BINDGEN_EXTRA_CLANG_ARGS",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain(target_keys)
    {
        println!("cargo:rerun-if-env-changed={key}");
        if let Some(value) = env::var_os(&key)
            && value.to_string_lossy().contains("BOX2D_DOUBLE_PRECISION")
        {
            panic!(
                "{key} must not override BOX2D_DOUBLE_PRECISION; use the `double-precision` Cargo feature so C and Rust select one ABI"
            );
        }
    }
}

fn resolve_bindings(
    manifest_dir: &Path,
    out_dir: &Path,
    box2d_include: &Path,
    target: &str,
    double_precision: bool,
) -> PathBuf {
    let pregenerated_name = if double_precision {
        "bindings_double.rs"
    } else {
        "bindings_single.rs"
    };
    let pregenerated = manifest_dir.join("src").join(pregenerated_name);
    println!("cargo:rerun-if-changed={}", pregenerated.display());

    #[cfg(feature = "bindgen")]
    {
        let write_bindings = env::var_os("BOXDD_SYS_WRITE_BINDINGS").is_some();
        let generated = generate_bindings(
            box2d_include,
            &manifest_dir.join("wasm-shim"),
            target,
            double_precision,
            write_bindings,
        );
        if write_bindings
            && std::fs::read(&pregenerated).as_deref().ok() != Some(generated.as_bytes())
        {
            std::fs::write(&pregenerated, &generated)
                .expect("failed to write pregenerated bindings");
        }
        let out_file = out_dir.join(pregenerated_name);
        std::fs::write(&out_file, &generated).expect("failed to write generated bindings");
        out_file
    }

    #[cfg(not(feature = "bindgen"))]
    {
        let _ = (out_dir, box2d_include, target);
        assert!(
            pregenerated.is_file(),
            "missing pregenerated bindings at {}; build with `--features bindgen`",
            pregenerated.display()
        );
        pregenerated
    }
}

#[cfg(feature = "bindgen")]
#[derive(Debug)]
struct DocCommentCallbacks;

#[cfg(feature = "bindgen")]
impl bindgen::callbacks::ParseCallbacks for DocCommentCallbacks {
    fn header_file(&self, filename: &str) {
        println!("cargo:rerun-if-changed={filename}");
    }

    fn include_file(&self, filename: &str) {
        println!("cargo:rerun-if-changed={filename}");
    }

    fn process_comment(&self, comment: &str) -> Option<String> {
        Some(
            comment
                .replace("[0,tMax]", r"\[0,tMax\]")
                .replace("[0,1]", r"\[0,1\]")
                .replace("https://semver.org/", "<https://semver.org/>")
                .replace(
                    "https://en.wikipedia.org/wiki/Coefficient_of_restitution",
                    "<https://en.wikipedia.org/wiki/Coefficient_of_restitution>",
                )
                .replace(
                    "https://en.wikipedia.org/wiki/Polygonal_chain",
                    "<https://en.wikipedia.org/wiki/Polygonal_chain>",
                )
                .replace(
                    "https://www.rapidtables.com/web/color/index.html",
                    "<https://www.rapidtables.com/web/color/index.html>",
                )
                .replace(
                    "https://johndecember.com/html/spec/colorsvg.html",
                    "<https://johndecember.com/html/spec/colorsvg.html>",
                )
                .replace(
                    "https://upload.wikimedia.org/wikipedia/commons/2/2b/SVG_Recognized_color_keyword_names.svg",
                    "<https://upload.wikimedia.org/wikipedia/commons/2/2b/SVG_Recognized_color_keyword_names.svg>",
                ),
        )
    }
}

#[cfg(feature = "bindgen")]
fn generate_bindings(
    box2d_include: &Path,
    wasm_shim_dir: &Path,
    target: &str,
    double_precision: bool,
    canonical: bool,
) -> String {
    let header = box2d_include.join("box2d").join("box2d.h");
    // Keep the checked-in enum aliases consistent across hosts, including MSVC.
    let clang_target = if canonical {
        "x86_64-unknown-linux-gnu"
    } else {
        target
    };
    let mut builder = bindgen::Builder::default()
        .header(header.to_string_lossy())
        .parse_callbacks(Box::new(DocCommentCallbacks))
        .clang_args(["-x", "c", "-std=c17"])
        .clang_arg(format!("--target={clang_target}"))
        .clang_arg(format!("-I{}", box2d_include.display()))
        .allowlist_function("b2.*")
        .allowlist_type("b2.*")
        .allowlist_var("B2_.*")
        .blocklist_var("^B2_DEFAULT_MASK_BITS$")
        .blocklist_var("^B2_ENABLE_VALIDATION$")
        .layout_tests(false);

    if canonical || target == "wasm32-unknown-unknown" {
        builder = builder
            .clang_arg("-nostdlibinc")
            .clang_arg(format!("-I{}", wasm_shim_dir.display()));
    }
    if clang_target == "wasm32-unknown-unknown" {
        // Bindgen skips functions with Wasm Clang's default hidden visibility.
        builder = builder.clang_arg("-fvisibility=default");
    }

    if double_precision {
        builder = builder.clang_arg("-DBOX2D_DOUBLE_PRECISION=1");
    } else {
        builder = builder.clang_arg("-UBOX2D_DOUBLE_PRECISION");
    }

    let raw = builder
        .generate()
        .expect("failed to generate Box2D bindings")
        .to_string();
    let mode = if double_precision { "double" } else { "single" };
    format!(
        "// AUTOGENERATED: pregenerated Box2D bindings ({mode} precision)\n\
         // Regenerate both precisions with `cargo run -p xtask -- bindgen-sync`.\n\n\
         {raw}"
    )
}

/// Write a standard GNU `.a` archive with a `/` symbol index extracted from WebAssembly `.o`
/// `linking` sections so `wasm32-unknown-unknown` links cleanly on macOS/Linux/Windows without
/// requiring `llvm-ar` (macOS BSD `ar`/`ranlib` cannot index Wasm objects).
fn write_wasm_gnu_archive(archive_path: &Path, objects: &[PathBuf]) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Write as _};

    let mut members: Vec<(String, Vec<u8>, Vec<String>)> = Vec::with_capacity(objects.len());
    for (idx, obj_path) in objects.iter().enumerate() {
        let bytes = std::fs::read(obj_path)?;
        let syms = extract_wasm_defined_symbols(&bytes).ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidData,
                format!(
                    "expected a relocatable WebAssembly object with valid linking metadata at {}. Check the C compiler and disable C LTO",
                    obj_path.display()
                ),
            )
        })?;
        // Keep short unique member names (< 16 bytes) so no `//` long-name table is needed.
        let name = format!("m{idx:03}.o/");
        members.push((name, bytes, syms));
    }

    let mut sym_count: usize = 0;
    let mut sym_strings_len: usize = 0;
    for (_, _, syms) in &members {
        sym_count += syms.len();
        for s in syms {
            sym_strings_len += s.len() + 1;
        }
    }

    // Compute exact member offsets after `!<arch>\n` + optional `/` symbol table member.
    let mut sym_member_payload_len = 4 + sym_count * 4 + sym_strings_len;
    let sym_member_total_len = if sym_count > 0 {
        60 + sym_member_payload_len + (sym_member_payload_len & 1)
    } else {
        sym_member_payload_len = 0;
        0
    };

    let mut member_offsets = Vec::with_capacity(members.len());
    let mut cursor = 8 + sym_member_total_len;
    for (_, bytes, _) in &members {
        member_offsets.push(u32::try_from(cursor).map_err(Error::other)?);
        cursor += 60 + bytes.len() + (bytes.len() & 1);
    }

    let mut out = Vec::with_capacity(cursor);
    out.extend_from_slice(b"!<arch>\n");

    if sym_count > 0 {
        writeln!(
            &mut out,
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`",
            "/", "0", "0", "0", "0", sym_member_payload_len
        )?;
        out.extend_from_slice(
            &u32::try_from(sym_count)
                .map_err(Error::other)?
                .to_be_bytes(),
        );
        for (i, (_, _, syms)) in members.iter().enumerate() {
            let offset_be = member_offsets[i].to_be_bytes();
            for _ in syms {
                out.extend_from_slice(&offset_be);
            }
        }
        for (_, _, syms) in &members {
            for s in syms {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
        }
        if sym_member_payload_len & 1 != 0 {
            out.push(b'\n');
        }
    }

    for (name, bytes, _) in &members {
        writeln!(
            &mut out,
            "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`",
            name,
            "0",
            "0",
            "0",
            "100644",
            bytes.len()
        )?;
        out.extend_from_slice(bytes);
        if bytes.len() & 1 != 0 {
            out.push(b'\n');
        }
    }

    std::fs::write(archive_path, out)
}

fn extract_wasm_defined_symbols(wasm: &[u8]) -> Option<Vec<String>> {
    let mut wasm = wasm.strip_prefix(b"\0asm\x01\0\0\0")?;
    let mut found_linking = false;
    let mut symbols = None;
    while let Some((&id, rest)) = wasm.split_first() {
        wasm = rest;
        let mut section = read_wasm_payload(&mut wasm)?;
        if id != 0 || read_wasm_name(&mut section)? != "linking" {
            continue;
        }
        if found_linking || read_wasm_u32(&mut section)? != 2 {
            return None;
        }
        found_linking = true;
        while let Some((&id, rest)) = section.split_first() {
            section = rest;
            let subsection = read_wasm_payload(&mut section)?;
            if id == 8 {
                // WASM_SYMBOL_TABLE
                if symbols.is_some() {
                    return None;
                }
                symbols = Some(read_wasm_symbol_table(subsection)?);
            }
        }
    }
    // Empty translation units can have a linking section with no symbol table.
    found_linking.then(|| symbols.unwrap_or_default())
}

fn read_wasm_symbol_table(mut data: &[u8]) -> Option<Vec<String>> {
    const WASM_SYM_BINDING_LOCAL: u32 = 0x02;
    const WASM_SYM_UNDEFINED: u32 = 0x10;
    const WASM_SYM_EXPLICIT_NAME: u32 = 0x40;

    let count = read_wasm_u32(&mut data)?;
    let mut symbols = Vec::new();
    for _ in 0..count {
        let (&kind, rest) = data.split_first()?;
        data = rest;
        let flags = read_wasm_u32(&mut data)?;
        let undefined = flags & WASM_SYM_UNDEFINED != 0;
        let local = flags & WASM_SYM_BINDING_LOCAL != 0;
        let name = match kind {
            // FUNCTION(0), GLOBAL(2), TAG(4), TABLE(5)
            0 | 2 | 4 | 5 => {
                read_wasm_u32(&mut data)?;
                if !undefined || flags & WASM_SYM_EXPLICIT_NAME != 0 {
                    Some(read_wasm_name(&mut data)?)
                } else {
                    None
                }
            }
            // DATA(1)
            1 => {
                let name = read_wasm_name(&mut data)?;
                if !undefined {
                    for _ in 0..3 {
                        read_wasm_u32(&mut data)?;
                    }
                }
                Some(name)
            }
            // SECTION(3)
            3 => {
                read_wasm_u32(&mut data)?;
                None
            }
            _ => return None,
        };
        if !undefined
            && !local
            && let Some(name) = name
        {
            if name.is_empty() || name.contains('\0') {
                return None;
            }
            symbols.push(name.to_owned());
        }
    }
    data.is_empty().then_some(symbols)
}

fn read_wasm_u32(data: &mut &[u8]) -> Option<u32> {
    let mut value = 0;
    for shift in (0..32).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        if shift == 28 && byte >= 0x10 {
            return None;
        }
        value |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn read_wasm_payload<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = read_wasm_u32(data)? as usize;
    let (payload, rest) = data.split_at_checked(len)?;
    *data = rest;
    Some(payload)
}

fn read_wasm_name<'a>(data: &mut &'a [u8]) -> Option<&'a str> {
    std::str::from_utf8(read_wasm_payload(data)?).ok()
}
