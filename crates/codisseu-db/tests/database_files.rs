use codisseu_db::remote::{
    DatabaseFileKind, DatabaseProject, RemoteCommand, RemoteService, restorable_project_console,
};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

fn settle(service: &mut RemoteService) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while service.is_busy() {
        service.poll();
        assert!(Instant::now() < deadline, "database worker did not settle");
        thread::sleep(Duration::from_millis(2));
    }
}

fn switch(service: &mut RemoteService, identity: &Path) {
    service.set_project(Some(identity.to_path_buf())).unwrap();
    settle(service);
    assert!(service.error.is_none(), "{:?}", service.error);
}

fn create(service: &mut RemoteService, kind: DatabaseFileKind) -> PathBuf {
    service
        .dispatch(RemoteCommand::CreateDatabaseFile(kind))
        .unwrap();
    settle(service);
    service.console_path.take().unwrap()
}

#[test]
fn sql_file_library_is_scoped_persistent_and_unbound() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let a = fs::canonicalize(a).unwrap();
    let b = fs::canonicalize(b).unwrap();
    let anchor = tmp.path().join("profile.json");
    let mut service = RemoteService::new_project_scoped(anchor.clone());
    settle(&mut service);
    switch(&mut service, &a);
    let template = create(&mut service, DatabaseFileKind::Template);
    fs::write(&template, "SELECT 'á';\n").unwrap();
    service
        .dispatch(RemoteCommand::CreateScratchFromTemplate(template.clone()))
        .unwrap();
    settle(&mut service);
    let scratch = service.console_path.take().unwrap();
    assert_eq!(fs::read(&scratch).unwrap(), fs::read(&template).unwrap());
    assert!(service.console_target(&scratch).unwrap().is_none());
    assert!(service.console_bindings.is_empty());
    assert!(service.active.is_none());
    let scope_a = DatabaseProject {
        identity: a.clone(),
        companion: None,
    };
    let scope_b = DatabaseProject {
        identity: b.clone(),
        companion: None,
    };
    assert!(restorable_project_console(
        &anchor,
        Some(&scope_a),
        &scratch
    ));
    assert!(!restorable_project_console(
        &anchor,
        Some(&scope_b),
        &scratch
    ));
    switch(&mut service, &b);
    assert!(service.database_files.is_empty());
    service
        .dispatch(RemoteCommand::CreateScratchFromTemplate(template.clone()))
        .unwrap();
    settle(&mut service);
    assert!(
        service
            .error
            .as_deref()
            .unwrap()
            .contains("fora da biblioteca")
    );
    assert!(service.console_path.is_none());
    assert!(service.database_files.is_empty());
    drop(service);

    let mut restored = RemoteService::new_project_scoped(anchor);
    settle(&mut restored);
    switch(&mut restored, &a);
    assert_eq!(restored.database_files.len(), 2);
    assert_eq!(
        restored.database_files.get(&scratch),
        Some(&DatabaseFileKind::Scratch)
    );
    assert_eq!(
        restored.database_files.get(&template),
        Some(&DatabaseFileKind::Template)
    );
    assert!(restored.active.is_none());
}

#[cfg(unix)]
#[test]
fn sql_file_library_ignores_symlink_entries_and_refuses_linked_directories() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let mut service = RemoteService::new(tmp.path().join("profile.json"));
    settle(&mut service);
    let scratch = create(&mut service, DatabaseFileKind::Scratch);
    let target = tmp.path().join("untouched.sql");
    fs::write(&target, "SELECT 1;").unwrap();
    let directory = scratch.parent().unwrap();
    let link = directory.join("link.sql");
    symlink(&target, &link).unwrap();
    service
        .dispatch(RemoteCommand::RefreshDatabaseFiles)
        .unwrap();
    settle(&mut service);
    assert_eq!(service.database_files.len(), 1);
    assert!(
        service
            .dispatch(RemoteCommand::DeleteConsole(link))
            .is_err()
    );
    fs::remove_file(&scratch).unwrap();
    fs::remove_file(directory.join("link.sql")).unwrap();
    fs::remove_dir(directory).unwrap();
    symlink(tmp.path(), directory).unwrap();
    service
        .dispatch(RemoteCommand::CreateDatabaseFile(DatabaseFileKind::Scratch))
        .unwrap();
    settle(&mut service);
    assert!(
        service
            .error
            .as_deref()
            .unwrap()
            .contains("links simbólicos")
    );
    assert!(!tmp.path().join("scratch-1.sql").exists());
    assert_eq!(fs::read_to_string(target).unwrap(), "SELECT 1;");
}
