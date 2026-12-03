use codisseu_core::{
    AppService, Command,
    remote::{ConnectionConfig, Engine, RemoteCommand},
};
use codisseu_ui::CodisseuApp;
use egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn settle(ui: &mut Harness<'_, CodisseuApp>) {
    ui.step();
    let deadline = Instant::now() + Duration::from_secs(10);
    while ui.state().service.is_busy() {
        assert!(Instant::now() < deadline, "own app worker did not settle");
        thread::sleep(Duration::from_millis(2));
        ui.step();
    }
    ui.run();
}

fn app(project: &Path, session: &Path) -> Harness<'static, CodisseuApp> {
    let mut service = AppService::new(session.to_owned());
    service
        .dispatch(Command::OpenWorkspace(project.to_owned()))
        .unwrap();
    let mut ui = Harness::builder()
        .with_size([1280., 800.])
        .with_max_steps(60)
        .build_ui_state(
            |ui, app: &mut CodisseuApp| app.show(ui),
            CodisseuApp::new(service),
        );
    settle(&mut ui);
    ui
}

fn click(ui: &mut Harness<'_, CodisseuApp>, label: &str) {
    ui.get_by_label(label).click();
    ui.step();
    ui.step();
}

fn edit_name(ui: &mut Harness<'_, CodisseuApp>, name: &str) {
    ui.get_by_role_and_label(Role::TextInput, "Name:").click();
    ui.run();
    ui.key_press_modifiers(Modifiers::COMMAND, Key::A);
    if name.is_empty() {
        ui.key_press(Key::Backspace);
    } else {
        ui.event(Event::Text(name.into()));
    }
    ui.run();
}

fn has_modal_feedback(ui: &Harness<'_, CodisseuApp>, message: &str) -> bool {
    let test_button = ui.get_by_label("Test Connection").rect();
    let save_button = ui.get_by_label("Save").rect();
    ui.query_all_by_label_contains(message).any(|node| {
        node.rect().top() >= test_button.bottom() - 2. && node.rect().bottom() < save_button.top()
    })
}

fn assert_modal_feedback(ui: &Harness<'_, CodisseuApp>, message: &str) {
    assert!(
        has_modal_feedback(ui, message),
        "expected visible dialog feedback: {message}"
    );
}

fn capture(ui: &mut Harness<'_, CodisseuApp>, name: &str) {
    if let Some(directory) = std::env::var_os("CODISSEU_DATASOURCE_CAPTURES") {
        let directory = Path::new(&directory);
        std::fs::create_dir_all(directory).unwrap();
        ui.render()
            .unwrap()
            .save(directory.join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn datasource_save_reports_validation_then_persists_without_connecting() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("own-project");
    std::fs::create_dir(&project).unwrap();
    let session = folder.path().join("session.json");
    let mut ui = app(&project, &session);

    click(&mut ui, "Memcached");
    edit_name(&mut ui, "");
    click(&mut ui, "Save");
    assert_modal_feedback(&ui, "Informe nome, host e porta válidos");
    assert!(ui.state().service.remote_db.profiles.is_empty());

    edit_name(&mut ui, "Own saved profile");
    click(&mut ui, "Save");
    settle(&mut ui);
    assert_modal_feedback(&ui, "Configuração salva");
    let save_bottom = ui.get_by_label("Save").rect().bottom();
    assert!(
        ui.query_all_by_label("Configuração salva")
            .any(|node| node.rect().top() > save_bottom),
        "successful Save replaced the earlier error in the status bar"
    );
    capture(&mut ui, "datasource-saved");
    let database = &ui.state().service.remote_db;
    assert!(database.active.is_none());
    assert!(database.error.is_none());
    assert_eq!(database.profiles.len(), 1);
    let saved = database.profiles[0].clone();
    assert_eq!(saved.name, "Own saved profile");
    assert_eq!(saved.engine, Engine::Memcached);

    drop(ui);
    let reopened = app(&project, &session);
    let database = &reopened.state().service.remote_db;
    assert_eq!(database.profiles, [saved]);
    assert!(database.active.is_none());
    assert!(reopened.query_by_label("Own saved profile").is_some());
}

fn version_handshake(listener: &TcpListener) -> BufReader<TcpStream> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "no datasource TCP connection");
                thread::sleep(Duration::from_millis(2));
            }
            Err(error) => panic!("fixture accept: {error}"),
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut stream = BufReader::new(stream);
    let mut probe = String::new();
    stream.read_line(&mut probe).unwrap();
    assert_eq!(probe, "version\r\n");
    stream
}

#[test]
fn datasource_test_closes_candidate_and_failed_connect_preserves_the_form() {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("own-project");
    std::fs::create_dir(&project).unwrap();
    let mut ui = app(&project, &folder.path().join("session.json"));
    let fixture = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    fixture.set_nonblocking(true).unwrap();
    let original = ConnectionConfig {
        id: "memcached-handshake".into(),
        name: "Own loopback source".into(),
        engine: Engine::Memcached,
        host: "127.0.0.1".into(),
        port: fixture.local_addr().unwrap().port(),
        tls: false,
        save_credentials: false,
        ..Default::default()
    };
    ui.state_mut()
        .service
        .dispatch(Command::RemoteDatabase(RemoteCommand::Save(
            original.clone(),
        )))
        .unwrap();
    settle(&mut ui);

    click(&mut ui, "Data Sources and Drivers");
    let changed_name = "Edited loopback draft";
    edit_name(&mut ui, changed_name);
    click(&mut ui, "Test Connection");
    let mut test = version_handshake(&fixture);
    assert_modal_feedback(&ui, "Testando conexão…");
    test.get_mut()
        .write_all(b"VERSION 1.6.fixture\r\n")
        .unwrap();
    settle(&mut ui);
    assert_modal_feedback(&ui, "Teste de conexão concluído; conexão de teste fechada");
    capture(&mut ui, "datasource-test-success");
    assert_eq!(test.read_line(&mut String::new()).unwrap(), 0);
    assert!(ui.state().service.remote_db.active.is_none());
    assert_eq!(
        ui.state().service.remote_db.profiles.as_slice(),
        std::slice::from_ref(&original)
    );
    edit_name(&mut ui, "Another unsaved draft");
    assert!(!has_modal_feedback(
        &ui,
        "Teste de conexão concluído; conexão de teste fechada"
    ));
    edit_name(&mut ui, changed_name);

    click(&mut ui, "Test Connection");
    let mut rejected_test = version_handshake(&fixture);
    rejected_test.get_mut().write_all(b"ERROR\r\n").unwrap();
    settle(&mut ui);
    assert_modal_feedback(&ui, "Resposta Memcached inválida");
    assert_eq!(
        ui.state().service.remote_db.profiles.as_slice(),
        std::slice::from_ref(&original)
    );

    click(&mut ui, "Connect");
    let mut rejected = version_handshake(&fixture);
    assert_modal_feedback(&ui, "Conectando…");
    rejected.get_mut().write_all(b"ERROR\r\n").unwrap();
    settle(&mut ui);
    assert_modal_feedback(&ui, "Resposta Memcached inválida");
    capture(&mut ui, "datasource-connect-error");
    assert_eq!(ui.state().service.remote_db.profiles, [original]);
    assert!(ui.state().service.remote_db.active.is_none());

    click(&mut ui, "Connect");
    let mut accepted = version_handshake(&fixture);
    accepted
        .get_mut()
        .write_all(b"VERSION 1.6.fixture\r\n")
        .unwrap();
    settle(&mut ui);
    assert!(ui.query_by_label("Test Connection").is_none());
    let database = &ui.state().service.remote_db;
    assert_eq!(database.active.as_ref().unwrap().name, changed_name);
    assert_eq!(database.profiles[0].name, changed_name);

    click(&mut ui, "Data Sources and Drivers");
    click(&mut ui, "Test Connection");
    let mut retest = version_handshake(&fixture);
    assert_eq!(accepted.read_line(&mut String::new()).unwrap(), 0);
    assert_modal_feedback(&ui, "Testando conexão…");
    retest
        .get_mut()
        .write_all(b"VERSION 1.6.fixture\r\n")
        .unwrap();
    settle(&mut ui);
    assert_modal_feedback(&ui, "Teste de conexão concluído; conexão de teste fechada");
    assert_eq!(retest.read_line(&mut String::new()).unwrap(), 0);
    assert!(ui.state().service.remote_db.active.is_none());
    assert_eq!(ui.state().service.remote_db.profiles[0].name, changed_name);
}
