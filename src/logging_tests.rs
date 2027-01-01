use super::*;

#[test]
fn log_file_max_bytes_is_10mb() {
    assert_eq!(LOG_FILE_MAX_BYTES, 10 * 1024 * 1024);
}

#[test]
fn rotating_writer_appends_small_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.log").to_path_buf();
    let mut writer = RotatingLogWriter::new(path.clone()).unwrap();
    writer.write_all(b"small content").unwrap();
    writer.flush().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"small content");
}

#[test]
fn rotating_writer_retains_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.log").to_path_buf();
    let mut writer = RotatingLogWriter::new(path.clone()).unwrap();
    writer
        .write_all(&vec![b'x'; LOG_FILE_MAX_BYTES as usize])
        .unwrap();
    writer.write_all(b"new generation").unwrap();
    writer.flush().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new generation");
    assert_eq!(
        std::fs::metadata(path.with_extension("log.1"))
            .unwrap()
            .len(),
        LOG_FILE_MAX_BYTES
    );
}

#[test]
fn rotation_error_does_not_poison_writer_and_later_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.log");
    let mut writer = RotatingLogWriter::new(path.clone()).unwrap();
    writer
        .write_all(&vec![b'x'; LOG_FILE_MAX_BYTES as usize])
        .unwrap();
    let blocker = path.with_extension("log.3");
    std::fs::write(path.with_extension("log.2"), b"older generation").unwrap();
    std::fs::create_dir(&blocker).unwrap();
    std::fs::write(blocker.join("keep"), b"fixture").unwrap();

    assert!(writer.write_all(b"rotation blocked").is_err());
    writer.flush().unwrap();
    std::fs::remove_dir_all(&blocker).unwrap();
    writer.write_all(b"recovered").unwrap();
    writer.flush().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"recovered");
}

#[test]
fn unavailable_log_returns_error_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.log");
    let mut writer = RotatingLogWriter::new(path.clone()).unwrap();
    {
        let mut state = writer.0.lock().unwrap();
        drop(state.file.take());
        state.path = dir.path().join("missing").join("log.txt");
    }
    assert!(writer.flush().is_err());
    assert!(writer.write_all(b"not available").is_err());
    writer.0.lock().unwrap().path = path;
    writer.write_all(b"recovered").unwrap();
    writer.flush().unwrap();
}
