//! Compile the Slint UI and (on Windows) embed the manifest + icon so the
//! executable runs unelevated and shows the right icon in Explorer.
//!
//! Two modes:
//! * default feature `slint-compile`: ui/app.slint is compiled by
//!   `slint-build` (in-process i-slint-compiler). Needs a machine with a
//!   couple of GB of RAM.
//! * `--no-default-features`: the checked-in `src/slint_generated.rs` is used
//!   as-is. This keeps tiny CI boxes (1 GB RAM, where linking
//!   i-slint-compiler is OOM-killed) able to build and cross-check everything.
//!   Regenerate that file with `packaging/regenerate-slint.sh` (or a normal
//!   featureful build) whenever the .slint sources change.

fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=examples");
    println!("cargo:rerun-if-changed=vendor/cino-ui");
    println!("cargo:rerun-if-changed=../../packaging/windows");
    println!("cargo:rerun-if-env-changed=UDM_EMBED_RC");
    println!("cargo:rerun-if-env-changed=UDM_REGEN");

    let generated = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("slint_generated.rs");
    println!("cargo:rerun-if-changed=src/slint_generated.rs");
    // packaging/regenerate-slint.ps1 sets UDM_REGEN=1 for the compile that
    // produces the new file. Every other build checks the stamp, in compile
    // mode and in no-compile mode.
    if std::env::var("UDM_REGEN").ok().as_deref() != Some("1") {
        verify_slint_generated_fresh(&generated);
    }

    #[cfg(feature = "slint-compile")]
    {
        slint_build::compile_with_config(
            "ui/app.slint",
            slint_build::CompilerConfiguration::new()
                .with_library_paths(std::collections::HashMap::from([(
                    "cino-ui".into(),
                    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("vendor/cino-ui/ui/index.slint"),
                )]))
                .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles)
                .with_style("fluent".into()),
        )
        .expect("the .slint sources must compile");
    }

    #[cfg(not(feature = "slint-compile"))]
    {
        assert!(
            generated.exists(),
            "src/slint_generated.rs is missing: build once with --features \
             slint-compile (or run packaging/regenerate-slint.sh)"
        );
        println!(
            "cargo:rustc-env=SLINT_INCLUDE_GENERATED={}",
            generated.display()
        );
    }

    // In a build script, `#[cfg(target_os = ...)]` describes the HOST, so it
    // would skip resource embedding when cross-compiling to Windows from
    // Linux/macOS. `CARGO_CFG_TARGET_OS` describes the actual target.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The Slint-generated AppWindow is a very large struct; initialising
        // it on Windows' default 1-2 MB main-thread stack overflows before the
        // first frame (a silent abort for a windows_subsystem="windows" app).
        // Reserve 8 MB - verified on real Windows 11 hardware.
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg=/STACK:8388608"),
            _ => println!("cargo:rustc-link-arg=-Wl,--stack,8388608"),
        }
        embed_windows_resources();
    }
}


/// Regen-at-merge discipline (Cino 2026-12-05): branches commit .slint
/// sources only; src/slint_generated.rs is regenerated once at merge.
/// The stamp check runs in compile mode and in no-compile mode. A stale
/// generated file fails the build instead of silently shipping an old UI.
/// Hash: FNV-1a 64 over ui/, vendor/cino-ui/,
/// assets/, and examples/ inputs (sorted relative paths, text files
/// newline-normalized),
/// stamped into the generated file header by the regenerate scripts.
fn verify_slint_generated_fresh(generated: &std::path::Path) {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let head = std::fs::read_to_string(generated)
        .expect("src/slint_generated.rs must be readable")
        .lines()
        .take(4)
        .collect::<Vec<_>>()
        .join("\n");
    let stamp = head
        .lines()
        .find_map(|l| l.trim().strip_prefix("// slint-inputs-fnv1a64:"))
        .map(|v| v.trim().to_string());
    let stamp = match stamp {
        Some(v) => v,
        None => panic!(
            "src/slint_generated.rs has no slint-inputs stamp: run packaging/regenerate-slint.ps1 (or .sh) and commit the result"
        ),
    };
    let actual = slint_inputs_hash(&manifest);
    assert_eq!(
        actual, stamp,
        "src/slint_generated.rs is stale against the .slint sources: run packaging/regenerate-slint.ps1 (or .sh) and commit the result"
    );
    println!("cargo:warning=slint-inputs-fnv1a64: {stamp}");
}

fn slint_inputs_hash(manifest: &std::path::Path) -> String {
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    for dir in ["ui", "vendor/cino-ui", "assets", "examples"] {
        collect_files(&manifest.join(dir), manifest, &mut files);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h: u64 = 14695981039346656037;
    let feed = |bytes: &[u8], h: &mut u64| {
        for &b in bytes {
            *h = (*h ^ u64::from(b)).wrapping_mul(1099511628211);
        }
    };
    for (rel, full) in &files {
        feed(rel.as_bytes(), &mut h);
        feed(&[0], &mut h);
        let mut data = std::fs::read(full).expect("slint input must be readable");
        // Any UTF-8-decodable input is text for hashing purposes: a CRLF
        // checkout must hash identically to an LF checkout, including
        // extensionless text files (LICENSE) and checksum lists.
        let is_text = std::str::from_utf8(&data).is_ok();
        if is_text {
            let mut out = Vec::with_capacity(data.len());
            let mut i = 0;
            while i < data.len() {
                if data[i] == b'\r' && i + 1 < data.len() && data[i + 1] == b'\n' {
                    out.push(b'\n');
                    i += 2;
                } else {
                    out.push(data[i]);
                    i += 1;
                }
            }
            data = out;
        }
        feed(&data, &mut h);
        feed(&[0], &mut h);
    }
    format!("{h:016x}")
}

fn collect_files(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, std::path::PathBuf)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|e| e.expect("dir entry"))
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            collect_files(&p, root, out);
        } else {
            let rel = p
                .strip_prefix(root)
                .expect("input under crate root")
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
}

fn embed_windows_resources() {
    if std::env::var("UDM_EMBED_RC")
        .map(|v| v == "0")
        .unwrap_or(false)
    {
        println!("cargo:warning=UDM_EMBED_RC=0 - skipping manifest/icon embedding");
        return;
    }
    let rc = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packaging")
        .join("windows")
        .join("udm.rc");
    if !rc.exists() {
        println!(
            "cargo:warning={} not found - no manifest embedded",
            rc.display()
        );
        return;
    }
    // windres / rc.exe resolve bare resource names (ICON "icon.ico",
    // RT_MANIFEST "app.manifest") against their include dirs and the CWD -
    // which is the crate root here, not the .rc's directory. Hand them both
    // locations explicitly so embedding works on Windows *and* when cross
    // compiling from Linux/macOS.
    // The version resource must never carry a hand-written version again:
    // stamp it from the crate version (driven by the workspace version).
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let core = version.split('-').next().unwrap_or("0.0.0").to_string();
    let mut nums = core.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (a, b, c) = (
        nums.next().unwrap_or(0),
        nums.next().unwrap_or(0),
        nums.next().unwrap_or(0),
    );
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let inc = format!(
        "#define VER_FILEVERSION          {a},{b},{c},0\n#define VER_FILEVERSION_STR      \"{a}.{b}.{c}.0\"\n#define VER_PRODUCTVERSION       {a},{b},{c},0\n#define VER_PRODUCTVERSION_STR   \"{core}\"\n"
    );
    std::fs::write(out_dir.join("udm-version.inc"), inc).expect("write version include");

    let include_dirs = vec![
        rc.parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"),
        out_dir,
    ];

    // On Windows, windres or rc.exe might be located in toolchains
    // (w64devkit, msys64, or Windows SDK) not in PATH by default.
    if let Ok(current_path) = std::env::var("PATH") {
        let has_rc = current_path.split(';').any(|p| {
            std::path::Path::new(p).join("rc.exe").exists()
                || std::path::Path::new(p).join("windres.exe").exists()
        });
        if !has_rc {
            let known_dirs = [
                r"C:\Soft\w64devkit\bin",
                r"C:\msys64\mingw64\bin",
                r"C:\msys64\ucrt64\bin",
            ];
            let mut found = false;
            for dir in known_dirs {
                let p = std::path::Path::new(dir);
                if p.join("windres.exe").exists() || p.join("rc.exe").exists() {
                    std::env::set_var("PATH", format!("{};{}", dir, current_path));
                    found = true;
                    break;
                }
            }
            if !found {
                if let Ok(entries) =
                    std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin")
                {
                    let mut best_dir = None;
                    for entry in entries.flatten() {
                        let candidate = entry.path().join("x64");
                        if candidate.join("rc.exe").exists() {
                            best_dir = Some(candidate);
                        }
                    }
                    if let Some(dir) = best_dir {
                        std::env::set_var("PATH", format!("{};{}", dir.display(), current_path));
                    }
                }
            }
        }
    }

    let verdict = embed_resource::compile(&rc, embed_resource::ParamsIncludeDirs(include_dirs));
    let embedded = match verdict {
        embed_resource::CompilationResult::Ok => true,
        embed_resource::CompilationResult::NotWindows => false,
        v => {
            println!(
                "cargo:warning=could not embed the Windows manifest ({v}) - \
                 set UDM_EMBED_RC=0 to silence this"
            );
            false
        }
    };
    if embedded {
        // MSVC's link.exe adds a default manifest unless told not to;
        // mingw's ld adds none, and `/MANIFEST:NO` is not valid ld syntax.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg=/MANIFEST:NO");
        }
    }
}
