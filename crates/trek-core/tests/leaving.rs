//! "Delete all Trek data" leaves the profile before it deletes it, and what the profile keeps
//! elsewhere (its saved secrets) must still be found then. One test, in a process of its own:
//! leaving is for good.

use trek_core::paths;

#[test]
fn what_the_profile_kept_is_still_reached_after_leaving_it() {
    let dir = |name: &str| std::env::temp_dir().join(format!("trek-{name}-{}", std::process::id()));
    let (own, throwaway) = (dir("own"), dir("left"));
    // SAFETY: nothing else runs in this process yet.
    unsafe { std::env::set_var("TREK_DATA_DIR", &own) };
    assert!(!paths::isolated());
    assert_eq!(paths::data_dir(), own);
    paths::leave(throwaway.clone());
    assert!(paths::isolated(), "secrets are kept in memory from here");
    assert_eq!(paths::data_dir(), throwaway);
    paths::before_leaving(|| {
        assert!(!paths::isolated(), "and deleted where they were");
        assert_eq!(paths::data_dir(), own);
    });
    assert!(paths::isolated());
    for d in [own, throwaway] {
        let _ = std::fs::remove_dir_all(d);
    }
}
