# Qwen — source packet và yêu cầu hoàn tất nghiên cứu

Ngày 2026-11-04. Chủ dự án chuyển trực tiếp file này cho Qwen, không yêu cầu Qwen
có GitHub private access hoặc đường dẫn local. Không code/patch/repository edits.
Garen phụ trách selection/detail; Darius native QA/review. Không làm lại việc đó.

## Nhận xét về phản hồi vừa nhận

Bạn đã ghi UNKNOWN đúng cách nhưng chưa hoàn tất các câu hỏi có thể xác minh
qua source/docs. Chưa đủ bằng chứng để quyết định nâng ngay hay buộc hoãn sau
stable. Giữ baseline hiện tại trong lúc thu thập bằng chứng. Không chọn hidden
message thread là phương án an toàn nhất khi thread/lifetime chưa được so sánh.

## Dữ kiện upstream Codex đã mở ngày 2026-11-04

- Workspace tag 1.18.1: rust-version = 1.92, edition = 2024.
  https://github.com/slint-ui/slint/blob/v1.18.1/Cargo.toml
- Manifest Rust API tag 1.18.1 có feature system-tray cho SystemTrayIcon; runtime
  defaults có tray, accessibility, software renderer và renderer/backend khác.
  UDM dùng default-features=false, vì vậy cần chọn feature chủ ý.
  https://github.com/slint-ui/slint/blob/v1.18.1/api/rs/slint/Cargo.toml
- Changelog 1.18.1 có sửa winit blank startup với software rendering. Đây là
  upstream fix, chưa phải chứng minh cùng root cause trên UDM.
  https://github.com/slint-ui/slint/blob/v1.18.1/CHANGELOG.md

Các dữ kiện trên là bằng chứng Codex cung cấp. Nếu bạn không mở lại được, ghi
PROVIDED-EVIDENCE, không nhận là bạn trực tiếp DOC-VERIFIED. Không có candidate
build/runtime test trong packet này. Không đoán RAM/CPU/performance.

## Chỉ trả lời bổ sung 4 nhóm sau

1. **MSRV và migration delta:** với yêu cầu Rust 1.92, lập bảng runtime/build
   compiler/generated code/CI-feature changes từ repo excerpt bên dưới. Phân biệt
   rust-version khai báo và toolchain cài thực tế (chưa cung cấp). Kiểm tra delta
   API sử dụng ở UDM với source tag 1.18.1, cino adapter nào được giữ/bỏ có điều kiện.
   Nếu cần file khác, nêu chính xác path và excerpt; không yêu cầu lại toàn bộ repo.
2. **Tray 1.18.1 và phương án baseline:** tìm implementation/docs đúng tag cho
   SystemTrayIcon, click/menu, Explorer restart, keep-alive khi hide, Windows
   message handling và shutdown. So với một phương án direct Windows API ở
   baseline, chưa cần mở thêm crate candidate chưa pin. Ghi source path/symbol và
   điều chưa xác minh; đừng suy feature tồn tại tức production-ready/no-registry.
3. **Lợi ích/chi phí và timing:** tối đa 3 lợi ích cụ thể liên quan UDM, 3 rủi ro,
   một khuyến nghị có điều kiện (trước stable / sau stable / evidence chưa đủ).
   Đánh giá licensing bằng văn bản upstream chính thức, không tự kết luận pháp
   lý. Không thêm signing workflow hay helper/IPC/framework mới vào migration.
4. **Kế hoạch kiểm chứng/rollback:** 6–8 ca dành riêng migration, tách A/B workload
   chung khỏi tính năng tray mới; giữ software renderer/asset/DB fixture tương
   đương. Toolchain, lock/runtime/compiler/generated code phải rollback đồng bộ.
   Chỉ đề xuất, không nhận QA PASS hoặc yêu cầu Darius chạy ngay khi chưa duyệt.

Tối đa khoảng 1.200 từ ngoài bảng/nguồn. Mỗi claim quan trọng có nguồn đúng tag,
trạng thái DOC-VERIFIED / SOURCE-VERIFIED / PROVIDED-EVIDENCE / INFERENCE / UNKNOWN.
Nếu không có browsing, trả một danh sách ngắn nguồn/excerpt còn thiếu; không viết
lại báo cáo dài toàn UNKNOWN. Extension tiếp tục deferred, không nghiên cứu thêm.

## Repo excerpts — snapshot nguồn đã cung cấp

Các excerpt này từ main snapshot 90bfd9c trong docs worktree, không bao gồm
branch Garen đang review, không đại diện toàn bộ trạng thái QA hiện tại.
Các phiên bản lock dưới đây là đã resolve, manifest version range không phải exact pin.

### crates/gui/vendor/cino-ui/UDM-INTEGRATION.md

# cino-ui snapshot used by UDM

Source: user-provided `slint-ui` library, cino-ui0.1.0, copied2026-11-04.
The source folder had no Git repository, so no upstream commit is claimed.
MIT license: LICENSE. Be Vietnam Pro fonts: ui/fonts/OFL.txt.

UDM uses the real Theme, Lang, AppearanceGroup and TextField components through
`@cino-ui`. The existing UDM token names are an adapter over the shared Theme;
task UI, table geometry, persisted preferences and download strings stay in UDM.
No path to a sibling checkout is required to build or run the candidate.

The source library targets Slint1.18. UDM currently targets1.6. index-compat.slint
imports only the required UI modules and uses1.6 re-export syntax; original
ui/index.slint remains unchanged. This avoids pulling in a second Slint runtime,
frameless window loop, tray or Windows/registry helpers. The source library
outside this repository is untouched.

Local API extension: AppearanceGroup exposes an optional `accents` model passed
to AccentPicker. UDM supplies five contrast-safe fills (blue/green/orange/pink/
purple), maintaining the shared Theme's two inputs: dark and accent. This small
extension can be contributed upstream after independent review. TextField also
constrains its placeholder to the field width and explicitly fills the input
height, preserving UDM's aligned inputs with long EN/VI strings. Swatch uses the
theme label for its selected ring so it remains visible on the light group.
Other copied
UI/font files remain upstream originals; upstream-files.sha256 records the source
files' digests at integration time for future updates.

Only this compatibility entry is mapped by build.rs. Future upstream updates must
be reviewed and tested against both UDM Slint compile paths; do not overwrite
the snapshot blindly or silently enable the Rust Windows helpers.


### crates/gui/Cargo.toml

~~~toml
[package]
name = "udm-gui"
version = "0.1.0"
edition = "2021"
description = "udm desktop front-end (Slint)"
publish = false

[[bin]]
name = "udm"
path = "src/main.rs"

[dependencies]
udm-core = { path = "../core" }
slint = { version = "1.6.0", default-features = false, features = [
    "std",
    "compat-1-2",
    "backend-winit",
    "renderer-software",
] }
rfd = { version = "0.16.1", default-features = false, features = [
    "xdg-portal",
    "common-controls-v6",
    "tokio",
] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", default-features = false, features = ["fmt", "ansi"] }

# URL parsing for display-name fallbacks (already in the lock file as a
# transitive dependency of udm-core).
url = { workspace = true }

# Free-space readout for the sidebar storage widget (already in the lock file
# as transitive dependencies; used only for one FFI call each).
[target.'cfg(windows)'.dependencies]
windows-sys = { version = "0.52", features = ["Win32_Storage_FileSystem", "Win32_Foundation"] }

[target.'cfg(unix)'.dependencies]
libc = "0.2"

[build-dependencies]
# default-features = false keeps the *compiler* lean on small CI boxes:
# slint-build's default "renderer-software" pulls resvg/swash/skrifa/rayon into
# i-slint-compiler (we only need EmbedFiles, and the runtime renderer is a
# separate feature on the `slint` crate itself).
slint-build = { version = "1.6.0", optional = true }
embed-resource = "3.0.12"

[features]
default = ["slint-compile"]
# Compile ui/app.slint at build time (needs ~2 GB RAM for i-slint-compiler).
# Without it, the checked-in src/slint_generated.rs is used instead - regenerate
# with packaging/regenerate-slint.sh after editing any .slint file.
slint-compile = ["dep:slint-build"]

~~~

### Root Cargo.toml (workspace header)

~~~toml
[workspace]
resolver = "2"
members = ["crates/core", "crates/gui", "crates/cli"]

[workspace.package]
version = "0.1.0"
edition = "2021"
rust-version = "1.85"
license = "MIT OR Apache-2.0"
authors = ["udm contributors"]
description = "No-telemetry, no-admin download manager for Windows 11 with HTTP/3 (QUIC) support"
repository = "https://localhost/udm"

[workspace.dependencies]
# --- async runtime -----------------------------------------------------------
tokio = { version = "1.54", features = ["rt", "rt-multi-thread", "macros", "time", "sync", "fs", "io-util", "signal"] }
tokio-util = { version = "0.7", features = ["rt"] }
futures-util = { version = "0.3", default-features = false, features = ["std"] }
~~~

### Cargo.lock — relevant resolved packages (complete blocks)

~~~toml
[[package]]
name = "i-slint-backend-winit"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "714c7d4f0f7536dd278f935b3aa57224b8f4458ebc96ecdf02aa916d11dbb63d"
dependencies = [
 "bytemuck",
 "cfg-if",
 "cfg_aliases 0.2.2",
 "cocoa",
 "const-field-offset",
 "copypasta",
 "derive_more",
 "glutin",
 "glutin-winit",
 "i-slint-common",
 "i-slint-core",
 "i-slint-core-macros",
 "i-slint-renderer-skia",
 "imgref",
 "lyon_path",
 "once_cell",
 "pin-weak",
 "raw-window-handle 0.5.2",
 "rgb",
 "scoped-tls-hkt",
 "scopeguard",
 "softbuffer",
 "wasm-bindgen",
 "web-sys",
 "winit",
]

[[package]]
name = "i-slint-compiler"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0f2f6ebf56a7c2845868e01e111558b0e2e8164a3514a7fd54ab3edc2b6c3a83"
dependencies = [
 "by_address",
 "codemap",
 "codemap-diagnostic",
 "css-color-parser2",
 "derive_more",
 "fontdue",
 "i-slint-common",
 "image",
 "itertools",
 "linked_hash_set",
 "lyon_extra",
 "lyon_path",
 "num_enum",
 "once_cell",
 "proc-macro2",
 "quote",
 "resvg",
 "rowan",
 "smol_str",
 "strum",
 "thiserror 1.0.69",
 "url",
]

[[package]]
name = "slint"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0296f559dca60687e5a4208f94ae462f8b410c8e46288b6052747fe34bd7365a"
dependencies = [
 "const-field-offset",
 "i-slint-backend-selector",
 "i-slint-core",
 "num-traits",
 "once_cell",
 "pin-weak",
 "slint-macros",
 "vtable",
]

[[package]]
name = "slint-build"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "41a2c87c4f1fb80f6a0af909e702ed3d782a1e388de04738be041c8f1dc5dfd5"
dependencies = [
 "i-slint-compiler",
 "spin_on",
 "thiserror 1.0.69",
 "toml_edit 0.22.27",
]

[[package]]
name = "slint-macros"
version = "1.6.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "fcd7a3c3bd28d9f5dc8632183d14abccd99985a125a842f991907635485b6768"
dependencies = [
 "i-slint-compiler",
 "proc-macro2",
 "quote",
 "spin_on",
]

[[package]]
name = "windows-sys"
version = "0.45.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "75283be5efb2831d37ea142365f009c02ec203cd29a3ebecbc093d52315b66d0"
dependencies = [
 "windows-targets 0.42.2",
]

[[package]]
name = "windows-sys"
version = "0.48.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "677d2418bec65e3338edb076e806bc1ec15693c5d0104683f2efe857f61056a9"
dependencies = [
 "windows-targets 0.48.5",
]

[[package]]
name = "windows-sys"
version = "0.52.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "282be5f36a8ce781fad8c8ae18fa3f9beff57ec1b52cb3de0789201425d9a33d"
dependencies = [
 "windows-targets 0.52.6",
]

[[package]]
name = "windows-sys"
version = "0.60.2"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "f2f500e4d28234f72040990ec9d39e3a6b950f9f22d3dba18416c35882612bcb"
dependencies = [
 "windows-targets 0.53.5",
]

[[package]]
name = "windows-sys"
version = "0.61.2"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "ae137229bcbd6cdf0f7b80a31df61766145077ddf49416a728b02cb3921ff3fc"
dependencies = [
 "windows-link",
]

[[package]]
name = "winit"
version = "0.29.15"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "0d59ad965a635657faf09c8f062badd885748428933dad8e8bdd64064d92e5ca"
dependencies = [
 "ahash",
 "android-activity",
 "atomic-waker",
 "bitflags 2.13.2",
 "bytemuck",
 "calloop 0.12.4",
 "cfg_aliases 0.1.1",
 "core-foundation 0.9.4",
 "core-graphics",
 "cursor-icon",
 "icrate",
 "js-sys",
 "libc",
 "log",
 "memmap2",
 "ndk",
 "ndk-sys",
 "objc2 0.4.1",
 "once_cell",
 "orbclient",
 "percent-encoding",
 "raw-window-handle 0.5.2",
 "redox_syscall 0.3.5",
 "rustix 0.38.44",
 "sctk-adwaita",
 "smithay-client-toolkit 0.18.1",
 "smol_str",
 "unicode-segmentation",
 "wasm-bindgen",
 "wasm-bindgen-futures",
 "wayland-backend",
 "wayland-client",
 "wayland-protocols 0.31.2",
 "wayland-protocols-plasma",
 "web-sys",
 "web-time 0.2.4",
 "windows-sys 0.48.0",
 "x11-dl",
 "x11rb 0.13.2",
 "xkbcommon-dl",
]

~~~

### packaging/regenerate-slint.ps1

~~~text
# Windows counterpart of regenerate-slint.sh, with relocatable asset includes.
param([string]$CargoPath = 'cargo')
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $repo
try {
    & $CargoPath check -p udm-gui --features slint-compile --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'Slint compilation failed' }
    $generated = Get-ChildItem 'target\debug\build\udm-gui-*\out\app.rs' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$generated) { throw 'Generated app.rs not found' }
    $utf8 = [Text.UTF8Encoding]::new($false, $true)
    $source = [IO.File]::ReadAllText($generated.FullName, $utf8)
    $crate = (Join-Path $repo 'crates\gui').Replace('\', '\\') + '\\'
    $source = [regex]::Replace($source, 'include_bytes\s*!\s*\(\s*"([^"]+)"\s*\)', {
        param($match)
        $path = $match.Groups[1].Value
        if (!$path.StartsWith($crate, [StringComparison]::OrdinalIgnoreCase)) {
            throw "Asset outside GUI crate: $path"
        }
        $relative = $path.Substring($crate.Length).Replace('\\', '/')
        return 'include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/' + $relative + '"))'
    })
    [IO.File]::WriteAllText((Join-Path $repo 'crates\gui\src\slint_generated.rs'),
        "// Generated by Slint 1.6; regenerate with packaging/regenerate-slint.ps1.`n" + $source, $utf8)
    Write-Output 'Generated strict UTF-8 Rust with crate-relative embedded assets.'
} finally { Pop-Location }

~~~

### packaging/regenerate-slint.sh

~~~text
#!/usr/bin/env bash
# Regenerate crates/gui/src/slint_generated.rs from ui/*.slint.
#
# Normal dev machines just build with the default `slint-compile` feature and
# never need this script. It exists for memory-starved CI boxes (~1 GB RAM)
# where compiling i-slint-compiler can get OOM-killed: those build with
# `--no-default-features` and rely on the checked-in generated file instead.
#
# Requires a machine with enough RAM to compile i-slint-compiler (~2 GB).
# Slint is pinned to 1.6.0; regenerate with the same version to avoid churn.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p udm-gui --features slint-compile

OUT=$(find target -path '*build/udm-gui-*/out/app.rs' -newer crates/gui/ui/app.slint | head -1)
if [ -z "$OUT" ]; then
    echo "could not locate generated app.rs under target/*/build/udm-gui-*/out/" >&2
    exit 1
fi

{
    echo "// Generated by slint-build 1.6.0 from ui/app.slint - DO NOT EDIT."
    echo "// Regenerate with packaging/regenerate-slint.sh (used when building with"
    echo "// --no-default-features, i.e. without running the .slint compiler)."
    cat "$OUT"
} > crates/gui/src/slint_generated.rs
echo "regenerated crates/gui/src/slint_generated.rs from $OUT"

~~~

### crates/gui/build.rs

~~~text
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
    println!("cargo:rerun-if-changed=vendor/cino-ui");
    println!("cargo:rerun-if-changed=../../packaging/windows");
    println!("cargo:rerun-if-env-changed=UDM_EMBED_RC");

    #[cfg(feature = "slint-compile")]
    {
        slint_build::compile_with_config(
            "ui/app.slint",
            slint_build::CompilerConfiguration::new()
                .with_library_paths(std::collections::HashMap::from([(
                    "cino-ui".into(),
                    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("vendor/cino-ui/index-compat.slint"),
                )]))
                .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles)
                .with_style("fluent".into()),
        )
        .expect("the .slint sources must compile");
    }

    #[cfg(not(feature = "slint-compile"))]
    {
        let generated = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("slint_generated.rs");
        assert!(
            generated.exists(),
            "src/slint_generated.rs is missing: build once with --features \
             slint-compile (or run packaging/regenerate-slint.sh)"
        );
        println!("cargo:rerun-if-changed=src/slint_generated.rs");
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
    let include_dirs = vec![
        rc.parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default(),
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"),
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

~~~
