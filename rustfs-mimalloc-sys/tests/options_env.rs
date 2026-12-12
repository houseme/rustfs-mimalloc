//! Native options can initialize before Rust main. Each case starts a process
//! with its environment already installed; no in-process environment mutation.
use rustfs_mimalloc_sys::{c_long, mi_option_get, mi_option_get_size, mi_option_t};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--native-defaults") {
        // The environment is cleared by the parent before native startup.
        unsafe {
            assert_eq!(
                mi_option_get(mi_option_t::mi_option_page_reclaim_on_free),
                0
            );
            assert_eq!(
                mi_option_get(mi_option_t::mi_option_stats_merge_threshold),
                4 * 1024 * 1024
            );
            assert_eq!(
                mi_option_get_size(mi_option_t::mi_option_stats_merge_threshold),
                4 * 1024 * 1024
            );
            assert_eq!(
                mi_option_get(mi_option_t::mi_option_profile_sample_rate),
                512 * 1024
            );
            assert_eq!(
                mi_option_get_size(mi_option_t::mi_option_profile_sample_rate),
                512 * 1024
            );
            assert_eq!(
                mi_option_get(mi_option_t::mi_option_profile_alloc_interval),
                1024 * 1024 * 1024
            );
            assert_eq!(
                mi_option_get_size(mi_option_t::mi_option_profile_alloc_interval),
                1024 * 1024 * 1024
            );
            // Programmatic controls stay available with secure environment policy.
            rustfs_mimalloc_sys::mi_option_set(mi_option_t::mi_option_stats_merge_threshold, 32768);
            assert_eq!(
                mi_option_get_size(mi_option_t::mi_option_stats_merge_threshold),
                32768
            );
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--child") {
        let expected: i64 = args[3].parse().unwrap();
        let actual = unsafe {
            match args[2].as_str() {
                "integer" => mi_option_get(mi_option_t::mi_option_max_warnings) as i64,
                "bytes" => mi_option_get_size(mi_option_t::mi_option_stats_merge_threshold) as i64,
                "kib" => mi_option_get_size(mi_option_t::mi_option_arena_purge_min_size) as i64,
                "guarded_min" => mi_option_get_size(mi_option_t::mi_option_guarded_min) as i64,
                "guarded_max" => mi_option_get_size(mi_option_t::mi_option_guarded_max) as i64,
                "guarded_sample_rate" => {
                    mi_option_get_size(mi_option_t::mi_option_guarded_sample_rate) as i64
                }
                "reclaim" => mi_option_get(mi_option_t::mi_option_page_reclaim_on_free) as i64,
                "mte" => mi_option_get(mi_option_t::mi_option_mte) as i64,
                "show_errors" => mi_option_get(mi_option_t::mi_option_show_errors) as i64,
                _ => panic!("unknown option case"),
            }
        };
        assert_eq!(actual, expected);
        return;
    }

    let long_max = if size_of::<c_long>() == 4 {
        i32::MAX as i64
    } else {
        i64::MAX
    };
    let long_min = if size_of::<c_long>() == 4 {
        i32::MIN as i64
    } else {
        i64::MIN
    };
    let cases = [
        ("integer", "42".to_owned(), 42),
        ("integer", " \t+42".to_owned(), 42),
        ("integer", "-42".to_owned(), -42),
        ("integer", "0x2a".to_owned(), 42),
        ("integer", "-0X2A".to_owned(), -42),
        ("integer", "0x00002A".to_owned(), 42),
        ("integer", long_max.to_string(), long_max),
        ("integer", long_min.to_string(), long_min),
        ("integer", "0".to_owned(), 0),
        // Malformed, overflowing and newly rejected zero-padded decimals
        // retain the native max_warnings default instead of a partial value.
        ("integer", "042".to_owned(), 32),
        ("integer", "00".to_owned(), 32),
        ("integer", "42junk".to_owned(), 32),
        ("integer", "0x".to_owned(), 32),
        ("integer", "42 ".to_owned(), 32),
        ("integer", format!("{long_max}0"), 32),
        ("integer", format!("{long_min}0"), 32),
        // Preserve opt-out and the previous threshold through the public option.
        ("bytes", "0".to_owned(), 0),
        ("bytes", "512KiB".to_owned(), 512 * 1024),
        ("bytes", "4MiB".to_owned(), 4 * 1024 * 1024),
        ("bytes", "2MiB".to_owned(), 2 * 1024 * 1024),
        ("bytes", "0x2MiB".to_owned(), 2 * 1024 * 1024),
        ("bytes", "2mb".to_owned(), 2 * 1024 * 1024),
        ("kib", "0x2MiB".to_owned(), 2 * 1024 * 1024),
        ("kib", "1025".to_owned(), 2 * 1024),
        ("bytes", "32KiB".to_owned(), 32 * 1024),
        ("bytes", "2kb".to_owned(), 2 * 1024),
        ("bytes", "0x20KiB".to_owned(), 32 * 1024),
        ("kib", "32KiB".to_owned(), 32 * 1024),
        ("kib", "2kb".to_owned(), 2 * 1024),
        ("kib", "0x20KiB".to_owned(), 32 * 1024),
        ("guarded_min", "2KiB".to_owned(), 2 * 1024),
        ("guarded_max", "4MiB".to_owned(), 4 * 1024 * 1024),
        ("guarded_sample_rate", "128KiB".to_owned(), 128 * 1024),
        ("reclaim", "-1".to_owned(), -1),
        ("reclaim", "0".to_owned(), 0),
        ("reclaim", "1".to_owned(), 1),
        // Parsing the public control does not establish hardware MTE support.
        ("mte", "0".to_owned(), 0),
        ("mte", "1".to_owned(), 1),
        ("mte", "2".to_owned(), 2),
        ("mte", "3".to_owned(), 3),
        ("mte", "4".to_owned(), 4),
        ("mte", "sync".to_owned(), 2),
        ("mte", "ASYNC".to_owned(), 3),
        ("mte", "preferred".to_owned(), 4),
        ("show_errors", "0".to_owned(), 0),
        ("show_errors", "1".to_owned(), 1),
    ];
    let executable = std::env::current_exe().unwrap();
    for (kind, value, expected) in &cases {
        // Native MI_SECURE_ENV defaults on for the secure feature. These
        // environment controls retain their defaults, while the API remains usable.
        let expected = if cfg!(any(
            feature = "secure",
            feature = "secure_basic",
            feature = "secure_checked"
        )) {
            match *kind {
                "integer" => 32,
                "bytes" => 4 * 1024 * 1024,
                "kib" | "reclaim" | "guarded_min" | "guarded_sample_rate" => 0,
                "guarded_max" => 1024 * 1024 * 1024,
                "mte" => 1,
                "show_errors" => *expected,
                _ => unreachable!(),
            }
        } else {
            *expected
        };
        let variable = match *kind {
            "integer" => "MIMALLOC_MAX_WARNINGS",
            "bytes" => "MIMALLOC_STATS_MERGE_THRESHOLD",
            "kib" => "MIMALLOC_ARENA_PURGE_MIN_SIZE",
            "guarded_min" => "MIMALLOC_GUARDED_MIN",
            "guarded_max" => "MIMALLOC_GUARDED_MAX",
            "guarded_sample_rate" => "MIMALLOC_GUARDED_SAMPLE_RATE",
            "reclaim" => "MIMALLOC_PAGE_RECLAIM_ON_FREE",
            "mte" => "MIMALLOC_MTE",
            "show_errors" => "MIMALLOC_SHOW_ERRORS",
            _ => unreachable!(),
        };
        let mut command = std::process::Command::new(&executable);
        // Native lookup is case-insensitive. Remove inherited spellings and
        // the legacy size-option name so one deterministic value is present.
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(|name| {
                name.eq_ignore_ascii_case(variable)
                    || name.eq_ignore_ascii_case("MIMALLOC_MINIMAL_PURGE_SIZE")
            }) {
                command.env_remove(name);
            }
        }
        let output = command
            .env(variable, value)
            .args(["--child", kind, &expected.to_string()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{variable}={value:?}, expected {expected}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let mut defaults = std::process::Command::new(&executable);
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|name| {
            let name = name.to_ascii_uppercase();
            name.starts_with("MIMALLOC_PROFILE")
                || name == "MIMALLOC_STATS_MERGE_THRESHOLD"
                || name == "MIMALLOC_PAGE_RECLAIM_ON_FREE"
        }) {
            defaults.env_remove(name);
        }
    }
    let output = defaults.arg("--native-defaults").output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    println!(
        "native environment parsing passed {} isolated cases",
        cases.len() + 1
    );
}
