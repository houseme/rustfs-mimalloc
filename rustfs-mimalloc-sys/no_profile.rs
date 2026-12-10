//! Preserve the MI_PROFILE=0 contract when raw profilers are explicitly attached.

pub fn patch(source: &str) -> String {
    let mut source = source.replace("\r\n", "\n");
    for (before, after) in [
        (
            "void _mi_theap_profilers_check(mi_theap_t* theap) {\n",
            "void _mi_theap_profilers_check(mi_theap_t* theap) {\n  if (!MI_PROFILE) { return; }\n",
        ),
        (
            "  if (was_running) return true;\n",
            "  if (!MI_PROFILE || was_running) return was_running;\n",
        ),
        (
            "  #if !MI_PROFILE\n  _mi_warning_message(\"cannot attach profiler",
            "  #if !MI_PROFILE && !MI_PROFILE_USE_BUILTIN\n  _mi_warning_message(\"cannot attach profiler",
        ),
    ] {
        assert_eq!(
            source.matches(before).count(),
            1,
            "upstream allocation profiling changed; review MI_PROFILE=0 compatibility"
        );
        source = source.replacen(before, after, 1);
    }
    source
}
