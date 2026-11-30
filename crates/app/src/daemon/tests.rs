use super::*;

#[test]
fn a_broken_config_trims_no_history() {
    let dir = std::env::temp_dir().join(format!("blitznir-keep-{}", std::process::id()));
    let paths = Paths::new(&dir);
    let fine = Store::new(paths.clone(), 100).unwrap(); // config.toml's
    for i in 0..41 {
        fine.add_history(&format!("said {i}"), "live").unwrap();
    }
    drop(fine);
    let broken = Store::new(paths, history_cap(&Config::default(), true)).unwrap();
    broken.add_history("said once more", "live").unwrap();
    assert_eq!(
        broken.history().len(),
        42,
        "all kept while config.toml is broken"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_second_start_leaves_the_running_ones_log_alone() {
    let dir = std::env::temp_dir().join(format!("blitznir-second-{}", std::process::id()));
    let paths = Paths::new(&dir);
    let running = single_instance(&paths).unwrap().expect("the first start");
    let big = 6 << 20; // past the size a start empties the log at
    std::fs::write(paths.log(), vec![b'x'; big]).unwrap();
    assert!(start(&paths).unwrap().is_none(), "a second start");
    assert_eq!(std::fs::metadata(paths.log()).unwrap().len(), big as u64);
    drop(running);
    std::fs::remove_dir_all(&dir).unwrap();
}
