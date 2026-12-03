use super::*;
use codisseu_core::remote::{CatalogRequest, ConnectionConfig, DbObject, Engine};
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use std::{fs, path::Path, thread, time::Instant};

fn settle(h: &mut Harness<'_, CodisseuApp>) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        h.step();
        if !h.state().service.is_busy() {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
    h.run();
}

fn harness(root: &Path, scale: f32) -> Harness<'static, CodisseuApp> {
    let mut app = CodisseuApp::new(AppService::new(root.join("profile.json")));
    app.show_project = false;
    app.show_activity = false;
    let mut h = Harness::builder()
        .with_size([1280., 800.])
        .with_pixels_per_point(scale)
        .with_max_steps(80)
        .build_ui_state(|ui, app: &mut CodisseuApp| app.show(ui), app);
    settle(&mut h);
    h
}

fn find(h: &mut Harness<'_, CodisseuApp>, label: &str) {
    h.get_by_label(label).hover();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run();
}

fn input(h: &mut Harness<'_, CodisseuApp>, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run();
}

#[test]
fn database_search_files_keeps_project_ancestry_and_does_not_take_editor_find() {
    for scale in [1., 1.25] {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("own-files");
        let scripts = project.join("scripts");
        fs::create_dir_all(&scripts).unwrap();
        let target = scripts.join("Expected.sql");
        let unrelated = project.join("notes.txt");
        fs::write(&target, "SELECT 1;").unwrap();
        fs::write(&unrelated, "Example editor text").unwrap();
        let mut h = harness(folder.path(), scale);
        for command in [
            Command::OpenWorkspace(project),
            Command::LoadDirectory(scripts),
            Command::OpenFile(unrelated),
        ] {
            h.state_mut().service.dispatch(command).unwrap();
            settle(&mut h);
        }
        h.state_mut()
            .service
            .remote_db
            .profiles
            .push(ConnectionConfig {
                id: "own-source".into(),
                name: "Own source".into(),
                ..Default::default()
            });
        h.run();
        assert!(h.query_by_label("Buscar em Files").is_none());
        assert!(
            h.query_by_role_and_label(Role::TreeItem, "Expected.sql")
                .is_none()
        );
        h.get_by_role(Role::MultilineTextInput).click();
        h.run();
        h.get_by_label("Files").hover();
        h.step();
        h.key_press(Key::ArrowRight);
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::F);
        h.run();
        assert!(h.state().search_panel.open);
        assert!(h.query_by_label("Buscar em Files").is_none());
        h.key_press(Key::Escape);
        h.run();
        assert!(!h.state().search_panel.open);

        find(&mut h, "Files");
        assert!(h.get_by_label("Buscar em Files").is_focused());
        assert!(!h.state().search_panel.open);
        input(&mut h, "EXPECTED");
        h.get_by_role_and_label(Role::TreeItem, "own-files");
        h.get_by_role_and_label(Role::TreeItem, "scripts");
        h.get_by_role_and_label(Role::TreeItem, "Expected.sql");
        assert!(
            h.query_by_role_and_label(Role::TreeItem, "notes.txt")
                .is_none()
        );
        h.key_press(Key::Escape);
        h.run();
        assert!(h.query_by_label("Buscar em Files").is_none());
        assert!(
            h.query_by_role_and_label(Role::TreeItem, "Expected.sql")
                .is_none()
        );
        assert!(
            h.state()
                .service
                .active_document()
                .unwrap()
                .path
                .ends_with("notes.txt")
        );
    }
}

#[test]
fn database_search_explorer_filters_a_group_only_on_shortcut_and_restores_it() {
    let folder = tempfile::tempdir().unwrap();
    let mut h = harness(folder.path(), 1.);
    let source = ConnectionConfig {
        id: "own-source".into(),
        name: "Own source".into(),
        engine: Engine::Mysql,
        ..Default::default()
    };
    let app = h.state_mut();
    let remote = &mut app.service.remote_db;
    remote.profiles.push(source.clone());
    remote.active = Some(source);
    remote.namespaces = vec!["fixture".into()];
    remote.namespaces_loaded = true;
    let key = ("fixture".into(), CatalogGroup::Tables);
    let original = CatalogPage {
        request: CatalogRequest {
            namespace: "fixture".into(),
            ..Default::default()
        },
        objects: ["expected", "unrelated"]
            .into_iter()
            .map(|name| DbObject {
                namespace: "fixture".into(),
                name: name.into(),
                kind: "TABLE".into(),
                columns: vec![],
            })
            .collect(),
        previous: None,
        next: Some("continuation".into()),
    };
    remote
        .explorer_catalog
        .insert(key.clone(), original.clone());
    h.run();
    h.get_by_role_and_label(Role::TreeItem, "fixture").click();
    h.run();
    h.get_by_role_and_label(Role::TreeItem, "Tables").click();
    h.run();
    let group_filter = "Filtrar Tables de fixture";
    assert!(h.query_by_label(group_filter).is_none());
    find(&mut h, "Tables");
    assert!(h.get_by_label(group_filter).is_focused());
    assert!(h.query_by_label("Buscar no Database Explorer").is_none());

    // Model the worker's acknowledged page replacement independently of a server.
    let app = h.state_mut();
    app.database_ui
        .search
        .remember_group_page(&key, Some(original));
    let page = app
        .service
        .remote_db
        .explorer_catalog
        .get_mut(&key)
        .unwrap();
    page.objects.retain(|object| object.name == "expected");
    page.request.prefix = "expected".into();
    h.run();
    assert!(
        h.query_by_role_and_label(Role::TreeItem, "unrelated")
            .is_none()
    );
    h.key_press(Key::Escape);
    h.run();
    assert!(h.query_by_label(group_filter).is_none());
    h.get_by_role_and_label(Role::TreeItem, "unrelated");
    assert!(
        h.state().service.remote_db.explorer_catalog[&key]
            .request
            .prefix
            .is_empty()
    );

    find(&mut h, "Database Explorer");
    assert!(h.get_by_label("Buscar no Database Explorer").is_focused());
    input(&mut h, "EXPECTED");
    h.get_by_role_and_label(Role::TreeItem, "fixture");
    h.get_by_role_and_label(Role::TreeItem, "expected");
    assert!(
        h.query_by_role_and_label(Role::TreeItem, "unrelated")
            .is_none()
    );
    h.key_press(Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::TreeItem, "unrelated");
}
