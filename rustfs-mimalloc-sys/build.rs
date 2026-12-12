//! Build script for rustfs-mimalloc-sys.
//!
//! Compiles mimalloc V3 as a static library using the `cc` crate.
//! Handles platform-specific flags, feature gates, and linker requirements.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

mod no_profile;
mod public_headers;
mod stats_json;
mod windows_static_crt;

struct TargetCfg {
    triple: String,
    arch: String,
    env: String,
    os: String,
    vendor: String,
}

impl TargetCfg {
    fn from_env() -> Self {
        Self {
            triple: env::var("TARGET").unwrap_or_default(),
            arch: env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default(),
            env: env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default(),
            os: env::var("CARGO_CFG_TARGET_OS").unwrap_or_default(),
            vendor: env::var("CARGO_CFG_TARGET_VENDOR").unwrap_or_default(),
        }
    }

    fn is_apple(&self) -> bool {
        self.vendor == "apple"
    }

    fn is_msvc(&self) -> bool {
        self.env == "msvc"
    }

    fn uses_static_crt(&self) -> bool {
        if !self.is_msvc() {
            return false;
        }

        let target_features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
        let rustflags = env::var("CARGO_ENCODED_RUSTFLAGS")
            .or_else(|_| env::var("RUSTFLAGS"))
            .unwrap_or_default();
        windows_static_crt::enabled(&target_features, &rustflags)
    }

    fn is_musl(&self) -> bool {
        self.env == "musl"
    }

    fn is_windows(&self) -> bool {
        self.os == "windows"
    }

    fn supports_initial_exec_tls(&self) -> bool {
        matches!(self.os.as_str(), "linux" | "freebsd")
    }

    fn needs_atomic_lib(&self) -> bool {
        (self.os == "linux" && matches!(self.arch.as_str(), "arm" | "riscv32"))
            || (self.arch == "arm"
                && (self.triple.starts_with("armv6") || self.triple.starts_with("arm-unknown")))
    }
}

fn main() {
    let target = TargetCfg::from_env();
    let is_debug = env::var("PROFILE").as_deref() == Ok("debug");

    // Tell Cargo to re-run if features change
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows_static_crt.rs");
    println!("cargo:rerun-if-changed=public_headers.rs");
    println!("cargo:rerun-if-changed=no_profile.rs");
    println!("cargo:rerun-if-changed=stats_json.rs");
    // static.c includes these files; cc cannot discover that dependency tree.
    println!("cargo:rerun-if-changed=c_src/mimalloc/include");
    println!("cargo:rerun-if-changed=c_src/mimalloc/src");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_SECURE");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_SECURE_BASIC");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_SECURE_CHECKED");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_DEBUG");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_DEBUG_IN_DEBUG");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_OVERRIDE");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_LOCAL_DYNAMIC_TLS");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NO_THP");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NO_PROFILE");
    // `cc` selects /MT for MSVC when Cargo enables `crt-static`.
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_FEATURE");
    println!("cargo:rerun-if-env-changed=RUSTFLAGS");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");

    let mut build = cc::Build::new();
    let static_crt = target.uses_static_crt();
    if target.is_msvc() {
        // Use the same CRT decision for C flags and startup compatibility.
        build.static_crt(static_crt);
    }
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is not set"));
    let no_profile = env::var_os("CARGO_FEATURE_NO_PROFILE").is_some();
    build.file(prepare_static_source(
        &out_dir,
        target.is_windows() && static_crt,
        no_profile,
    ));
    build.include("c_src/mimalloc/include");
    build.include("c_src/mimalloc/src");

    // Optimization flags
    if !is_debug {
        build.opt_level(3);
        build.define("NDEBUG", None);
        build.define("MI_BUILD_RELEASE", None);
    } else {
        build.opt_level(0);
        build.debug(true);
    }

    // Debug mode: either explicit feature or auto-enable in debug builds
    if env::var_os("CARGO_FEATURE_DEBUG").is_some()
        || (env::var_os("CARGO_FEATURE_DEBUG_IN_DEBUG").is_some() && is_debug)
    {
        build.define("MI_DEBUG", "2");
    } else {
        build.define("MI_DEBUG", "0");
    }

    // Cargo features are additive, so use the highest selected secure level.
    if env::var_os("CARGO_FEATURE_SECURE").is_some() {
        build.define("MI_SECURE", "4");
    } else if env::var_os("CARGO_FEATURE_SECURE_CHECKED").is_some() {
        build.define("MI_SECURE", "2");
    } else if env::var_os("CARGO_FEATURE_SECURE_BASIC").is_some() {
        build.define("MI_SECURE", "1");
    }

    if no_profile {
        build.define("MI_PROFILE", "0");
        // Keep the pprof implementation for explicit snapshot calls and raw
        // ABI compatibility; MI_PROFILE=0 still disables allocation sampling.
        build.define("MI_PROFILE_USE_BUILTIN", "1");
    }

    // Preserve upstream's platform TLS implementation (notably pthreads on
    // macOS). The feature changes the compiler TLS model on ELF targets.
    if env::var_os("CARGO_FEATURE_LOCAL_DYNAMIC_TLS").is_some() {
        build.flag_if_supported("-ftls-model=local-dynamic");
    } else if target.supports_initial_exec_tls() {
        build.flag_if_supported("-ftls-model=initial-exec");
    }

    // Disable THP on Linux/Android if requested
    // See: https://github.com/purpleprotocol/mimalloc_rust/pull/112
    if env::var_os("CARGO_FEATURE_NO_THP").is_some() {
        build.define("MI_NO_THP", "1");
        build.define("MI_DEFAULT_ALLOW_THP", "0");
    }

    if env::var_os("CARGO_FEATURE_OVERRIDE").is_some() && !target.is_windows() {
        build.define("MI_MALLOC_OVERRIDE", None);
    }

    // macOS: enable dyld interposing for proper override support
    // See: https://github.com/purpleprotocol/mimalloc_rust/pull/145
    if target.is_apple() && env::var_os("CARGO_FEATURE_OVERRIDE").is_some() {
        build.define("MI_OSX_ZONE", "1");
        build.define("MI_OSX_INTERPOSE", "1");
    }

    // The built-in pprof implementation uses these CMake-detected facilities.
    // Set them from the target, never the host (cross compilation must work).
    if target.is_apple()
        || matches!(
            target.os.as_str(),
            "linux" | "android" | "freebsd" | "dragonfly" | "openbsd" | "netbsd"
        )
    {
        build.define("MI_HAS_UNISTDH", "1");
    }
    if target.is_apple()
        || (target.os == "linux" && target.env == "gnu")
        || matches!(target.os.as_str(), "freebsd" | "dragonfly")
    {
        build.define("MI_HAS_EXECINFOH", "1");
    } else if target.os == "linux" && target.is_musl() {
        // musl has no execinfo. The compiler unwinder needs tables for C
        // frames between the profiler callback and the Rust caller.
        build.define("MI_HAS_UNWINDH", "1");
        build.flag_if_supported("-funwind-tables");
    }

    // Platform-specific compiler flags
    if target.is_msvc() {
        // CRT selection is configured above, together with startup compatibility.
        // Suppress common MSVC warnings
        build.flag("/wd4100"); // unreferenced formal parameter
        build.flag("/wd4127"); // conditional expression is constant
        build.flag("/wd4201"); // nameless struct/union
    } else {
        // Unix-like: standard warning suppression
        build.flag_if_supported("-Wno-unused-function");
        build.flag_if_supported("-Wno-unused-parameter");

        // Fix musl + release build failures with __DATE__ / __TIME__ macros
        // See: https://github.com/purpleprotocol/mimalloc_rust/pull/139
        if target.is_musl() {
            build.flag_if_supported("-Wno-error=date-time");
        }
    }

    // ARM-specific: do NOT force ARMv8.1-A (fixes Raspberry Pi 4 compatibility)
    // See: https://github.com/purpleprotocol/mimalloc_rust/issues/165
    // We let the compiler use the target's default architecture level.
    // C architecture tuning belongs in target-specific CFLAGS; RUSTFLAGS
    // does not configure the C compiler.

    build.compile("mimalloc");

    // Link required system libraries
    link_system_libs(&target);

    // Export include directory for downstream crates
    let include = out_dir.join("include");
    public_headers::prepare(&PathBuf::from("c_src/mimalloc/include"), &include)
        .expect("failed to prepare standalone public headers");
    println!("cargo:include={}", include.display());
    println!("cargo:INCLUDE_DIR={}", include.display());
    println!(
        "cargo:rustc-env=RUST_MIMALLOC_INCLUDE_DIR={}",
        include.display()
    );

    // Print version info
    let header = fs::read_to_string("c_src/mimalloc/include/mimalloc.h")
        .expect("mimalloc.h is missing; initialize the mimalloc submodule");
    let version = header
        .lines()
        .find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next() == Some("#define") && words.next() == Some("MI_MALLOC_VERSION"))
                .then(|| words.next().and_then(|value| value.parse::<u32>().ok()))
                .flatten()
        })
        .expect("MI_MALLOC_VERSION must be defined in mimalloc.h");
    assert_eq!(version / 10000, 3, "only mimalloc V3 is supported");
    println!("cargo:version={version}");
    println!("cargo:rustc-env=RUST_MIMALLOC_VERSION={version}");
}

fn prepare_static_source(out_dir: &Path, windows_static_crt: bool, no_profile: bool) -> PathBuf {
    let source_dir = Path::new("c_src/mimalloc/src");
    let mut source = fs::read_to_string(source_dir.join("static.c"))
        .expect("failed to read mimalloc's static.c aggregator");
    if windows_static_crt {
        source = windows_static_source(source_dir, out_dir, &source);
    }
    if no_profile {
        let sampler = fs::read_to_string(source_dir.join("profile/sample-profile.c"))
            .expect("upstream sampler source is missing");
        fs::write(
            out_dir.join("mimalloc-no-profile.c"),
            no_profile::patch(&sampler),
        )
        .expect("failed to prepare MI_PROFILE=0 sampler");
        let include = "#include \"profile/sample-profile.c\"";
        assert_eq!(
            source.matches(include).count(),
            1,
            "upstream sampler include changed"
        );
        source = source.replacen(include, "#include \"mimalloc-no-profile.c\"", 1);
    }
    // Use the upstream fast path in ordinary builds and calculate the size
    // when custom tracking explicitly requests allocation/free metadata.
    let free = fs::read_to_string(source_dir.join("alloc/free.c"))
        .expect("upstream free.c is missing")
        .replace("\r\n", "\n");
    let guard = "  #if (MI_DEBUG>0) || MI_TRACK_ENABLED\n  *usable_size";
    assert_eq!(
        free.matches(guard).count(),
        1,
        "review the native free tracking guard"
    );
    fs::write(
        out_dir.join("mimalloc-tracked-free.c"),
        free.replacen(
            guard,
            "  #if (MI_DEBUG>0) || MI_TRACK_ENABLED || MI_TRACK_CUSTOM\n  *usable_size",
            1,
        ),
    )
    .expect("failed to prepare mimalloc custom free tracking");
    let alloc =
        fs::read_to_string(source_dir.join("alloc/alloc.c")).expect("upstream alloc.c is missing");
    assert_eq!(alloc.matches("#include \"free.c\"").count(), 1);
    assert_eq!(alloc.matches("#include \"alloc-override.c\"").count(), 1);
    fs::write(
        out_dir.join("mimalloc-tracked-alloc.c"),
        alloc
            .replacen(
                "#include \"free.c\"",
                "#include \"mimalloc-tracked-free.c\"",
                1,
            )
            .replacen(
                "#include \"alloc-override.c\"",
                "#include \"alloc/alloc-override.c\"",
                1,
            ),
    )
    .expect("failed to prepare mimalloc custom allocation tracking");
    let include = "#include \"alloc/alloc.c\"";
    assert_eq!(source.matches(include).count(), 1);
    source = source.replacen(
        include,
        "#if MI_TRACK_CUSTOM\n#include \"mimalloc-tracked-alloc.c\"\n#else\n#include \"alloc/alloc.c\"\n#endif",
        1,
    );
    let stats = fs::read_to_string(source_dir.join("util/stats.c"))
        .expect("failed to read upstream stats.c");
    fs::write(
        out_dir.join("mimalloc-stats-json.c"),
        stats_json::patch(&stats),
    )
    .expect("failed to prepare mimalloc JSON statistics");
    let include = "#include \"util/stats.c\"";
    assert_eq!(
        source.matches(include).count(),
        1,
        "upstream stats.c include changed"
    );
    let path = out_dir.join("mimalloc-static.c");
    fs::write(
        &path,
        source.replacen(include, "#include \"mimalloc-stats-json.c\"", 1),
    )
    .expect("failed to prepare mimalloc's static source");
    path
}

/// Retain static CRT startup/bootstrap compatibility; ImageBase is fixed upstream.
fn windows_static_source(source_dir: &Path, out_dir: &Path, source: &str) -> String {
    const UPSTREAM_RANDOM_INCLUDE: &str = "#include \"util/random.c\"";
    const PATCHED_RANDOM_INCLUDE: &str = "#include \"mimalloc-static-crt-random.c\"";

    let random = fs::read_to_string(source_dir.join("util/random.c"))
        .expect("failed to read upstream random.c")
        .replace("\r\n", "\n");
    fs::write(
        out_dir.join("mimalloc-static-crt-random.c"),
        windows_static_crt::patch_random(&random),
    )
    .expect("failed to write the Windows static CRT random.c compatibility source");

    let windows_prim = fs::read_to_string(source_dir.join("prim/windows/prim.c"))
        .expect("failed to read upstream Windows prim.c")
        .replace("\r\n", "\n");
    fs::write(
        out_dir.join("mimalloc-static-crt-windows-prim.c"),
        windows_static_crt::patch_prim(&windows_prim),
    )
    .expect("failed to write the Windows static CRT startup compatibility source");
    let prim = fs::read_to_string(source_dir.join("prim/prim.c"))
        .expect("failed to read mimalloc's primitive selector");
    fs::write(
        out_dir.join("mimalloc-static-crt-prim.c"),
        windows_static_crt::replace_once(
            &prim,
            "#include \"windows/prim.c\"",
            "#include \"mimalloc-static-crt-windows-prim.c\"",
        ),
    )
    .expect("failed to write the Windows static CRT primitive selector");

    // Give the compatibility copy a unique include name so the C compiler
    // cannot resolve the unpatched upstream random.c from its source directory.
    let prim_include = "#include \"mimalloc-static-crt-prim.c\"\n#if defined(_MSC_VER) && defined(_MT) && !defined(_DLL) && !defined(MI_STATIC_CRT_STARTUP_COMPAT)\n#error Windows static CRT startup compatibility source was not included\n#endif";
    let source =
        windows_static_crt::replace_once(source, UPSTREAM_RANDOM_INCLUDE, PATCHED_RANDOM_INCLUDE);
    windows_static_crt::replace_once(&source, "#include \"prim/prim.c\"", prim_include)
}

/// Link required system libraries based on the target platform.
fn link_system_libs(target: &TargetCfg) {
    if matches!(target.os.as_str(), "freebsd" | "dragonfly") {
        println!("cargo:rustc-link-lib=execinfo");
    }
    if target.is_windows() {
        // Windows: required for crypto (BCryptGenRandom), process info (psapi),
        // and token manipulation (advapi32 for large pages)
        // See: https://github.com/purpleprotocol/mimalloc_rust/issues/135
        println!("cargo:rustc-link-lib=advapi32");
        println!("cargo:rustc-link-lib=bcrypt");
        println!("cargo:rustc-link-lib=psapi");
        println!("cargo:rustc-link-lib=shell32");
        println!("cargo:rustc-link-lib=user32");
    }

    // Some 32-bit ARM and RISC-V targets need support for 64-bit atomics.
    if target.needs_atomic_lib() {
        println!("cargo:rerun-if-env-changed=MIMALLOC_ATOMIC_LIB");
        println!("cargo:rerun-if-env-changed=DEP_ATOMIC");
        let library = env::var("MIMALLOC_ATOMIC_LIB")
            .or_else(|_| env::var("DEP_ATOMIC"))
            .unwrap_or_else(|_| "atomic".into());
        if !library.is_empty() {
            println!("cargo:rustc-link-lib={library}");
        }
    }
}
