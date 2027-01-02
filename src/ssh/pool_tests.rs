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

#[test]
fn known_hosts_of_the_ssh_config_are_kept() {
    let default =
        "user me\nuserknownhostsfile /home/me/.ssh/known_hosts /home/me/.ssh/known_hosts2\n";
    assert!(!sets_known_hosts(default));
    assert!(!sets_known_hosts(""));
    assert!(sets_known_hosts(
        "userknownhostsfile /home/me/.ssh/device_mesh_known_hosts\n"
    ));
    assert!(sets_known_hosts(
        "userknownhostsfile /home/me/.ssh/known_hosts /etc/more_hosts\n"
    ));
}

#[tokio::test]
async fn ssh_says_whether_a_config_names_known_hosts() {
    if std::process::Command::new("ssh")
        .arg("-V")
        .output()
        .is_err()
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    std::fs::write(
        &config,
        "Host own\n  HostName 192.0.2.1\n  UserKnownHostsFile ~/.ssh/mesh_hosts\nHost plain\n  HostName 192.0.2.2\n",
    )
    .unwrap();
    let config = config.to_str().unwrap();
    assert!(names_known_hosts(config, "own").await);
    assert!(!names_known_hosts(config, "plain").await);
    assert!(!names_known_hosts("/no/such/config", "own").await);
}
