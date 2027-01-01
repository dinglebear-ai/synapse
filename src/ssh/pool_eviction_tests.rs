use super::*;
#[test]
fn idle_sweep_reaps_only_abandoned_empty_cells() {
    let pool = SshPool::new();
    let active = Arc::new(OnceCell::new());
    pool.sessions.insert("a".to_string(), active.clone());
    pool.evict_idle(Instant::now());
    assert_eq!(pool.len(), 1);
    drop(active);
    pool.evict_idle(Instant::now());
    assert!(pool.sessions.is_empty());
}
