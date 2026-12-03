//! SQL object explorer against disposable loopback fixtures.
use codisseu_db::remote::{
    CatalogGroup, CatalogPlacement, CatalogRequest, Cell, ConnectionConfig, Engine, RemoteCommand,
    RemoteService, TableRef,
};
use codisseu_db::remote_sql::SqlSession;
use std::time::{Duration, Instant};

const SECRET: &str = "codisseu_fixture";
const SCHEMA: &str = "catalog_explorer_fixture";

fn config(engine: Engine, port: u16) -> ConnectionConfig {
    ConnectionConfig {
        id: "catalog-explorer-fixture".into(),
        name: "Catálogo descartável".into(),
        engine,
        host: "127.0.0.1".into(),
        port,
        database: if engine == Engine::Postgres {
            "codisseu"
        } else {
            ""
        }
        .into(),
        username: if engine == Engine::Postgres {
            "postgres"
        } else {
            "root"
        }
        .into(),
        tls: false,
        read_only: true,
        timeout_secs: 5,
        row_limit: 1,
        save_credentials: false,
        ..Default::default()
    }
}

async fn seed(cfg: &ConnectionConfig) {
    let mut writer = SqlSession::connect(
        &ConnectionConfig {
            read_only: false,
            ..cfg.clone()
        },
        SECRET,
    )
    .await
    .unwrap();
    let pg = cfg.engine == Engine::Postgres;
    let schema_kind = if pg { "SCHEMA" } else { "DATABASE" };
    let suffix = if pg { " CASCADE" } else { "" };
    let mut statements = vec![
        format!("DROP {schema_kind} IF EXISTS {SCHEMA}{suffix}"),
        format!("CREATE {schema_kind} {SCHEMA}"),
        format!("CREATE TABLE {SCHEMA}.items (id INT PRIMARY KEY, label VARCHAR(20))"),
        format!("INSERT INTO {SCHEMA}.items VALUES (1,'fixture'),(2,'another')"),
        "COMMIT".into(),
        format!("CREATE VIEW {SCHEMA}.item_names AS SELECT label FROM {SCHEMA}.items"),
    ];
    if pg {
        statements.extend([
            format!("CREATE MATERIALIZED VIEW {SCHEMA}.item_snapshot AS SELECT label FROM {SCHEMA}.items"),
            format!("CREATE SEQUENCE {SCHEMA}.item_ids"),
            format!("CREATE TYPE {SCHEMA}.item_state AS ENUM ('active','archived')"),
            format!("CREATE FUNCTION {SCHEMA}.value(INT) RETURNS INT LANGUAGE SQL AS 'SELECT $1'"),
            format!("CREATE FUNCTION {SCHEMA}.value(TEXT) RETURNS TEXT LANGUAGE SQL AS 'SELECT $1'"),
            format!("CREATE PROCEDURE {SCHEMA}.visit() LANGUAGE SQL AS 'SELECT 1'"),
            format!("CREATE FUNCTION {SCHEMA}.trg() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END'"),
            format!("CREATE TRIGGER track BEFORE INSERT OR UPDATE ON {SCHEMA}.items FOR EACH ROW EXECUTE FUNCTION {SCHEMA}.trg()"),
        ]);
    } else {
        statements.extend([
            format!("CREATE FUNCTION {SCHEMA}.catalog_value(v INT) RETURNS INT DETERMINISTIC RETURN v"),
            format!("CREATE PROCEDURE {SCHEMA}.visit() SELECT 1"),
            format!("CREATE TRIGGER {SCHEMA}.track BEFORE INSERT ON {SCHEMA}.items FOR EACH ROW SET NEW.label=NEW.label"),
            format!("CREATE EVENT {SCHEMA}.later ON SCHEDULE AT CURRENT_TIMESTAMP + INTERVAL 1 DAY DISABLE DO SELECT 1"),
        ]);
    }
    for ordinal in 0..260 {
        statements.push(format!(
            "CREATE VIEW {SCHEMA}.batch_{ordinal:03} AS SELECT 1 AS id"
        ));
    }
    for sql in statements {
        writer
            .execute(&sql)
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }
    writer.close().await.unwrap();
}

fn send(service: &mut RemoteService, command: RemoteCommand) {
    service.dispatch(command).unwrap();
    settle(service);
    assert!(service.error.is_none(), "{:?}", service.error);
}

fn settle(service: &mut RemoteService) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while service.is_busy() {
        service.poll();
        assert!(Instant::now() < deadline, "{}", service.status);
        std::thread::sleep(Duration::from_millis(2));
    }
    service.poll();
}

fn load_group(service: &mut RemoteService, group: CatalogGroup, request: CatalogRequest) {
    send(service, RemoteCommand::ExplorerCatalog { group, request });
}

fn session_id(cell: &Cell) -> &str {
    match cell {
        Cell::Number(value) | Cell::Text(value) => value,
        _ => panic!("ID de sessão deve ser numérico"),
    }
}

fn exercise(engine: Engine, port: u16) {
    use CatalogGroup::*;
    let cfg = config(engine, port);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(seed(&cfg));
    let profile = tempfile::tempdir().unwrap();
    let mut service = RemoteService::new(profile.path().join("profiles.json"));
    settle(&mut service);
    send(
        &mut service,
        RemoteCommand::Connect {
            config: cfg,
            password: SECRET.into(),
            test: false,
        },
    );
    let generation = service.connection_generation;
    let identity_sql = if engine == Engine::Postgres {
        "SELECT pg_backend_pid()"
    } else {
        "SELECT CONNECTION_ID()"
    };
    send(&mut service, RemoteCommand::Execute(identity_sql.into()));
    let result_revision = service.revision;
    let initial_rows = service.result.as_ref().unwrap().rows.clone();
    let initial_id = session_id(&initial_rows[0][0]);

    let request = CatalogRequest {
        namespace: SCHEMA.into(),
        ..Default::default()
    };
    for &group in CatalogGroup::for_engine(engine) {
        let request = if group.placement() == CatalogPlacement::Namespace {
            request.clone()
        } else {
            CatalogRequest::default()
        };
        load_group(&mut service, group, request);
    }
    let namespace_page = |group| {
        service
            .explorer_catalog
            .get(&(SCHEMA.into(), group))
            .unwrap()
    };
    let names = |group| {
        namespace_page(group)
            .objects
            .iter()
            .map(|obj| obj.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(Tables), vec!["items"]);
    assert_eq!(
        names(Procedures),
        if engine == Engine::Postgres {
            vec!["visit()"]
        } else {
            vec!["visit"]
        }
    );
    assert_eq!(
        names(Triggers),
        if engine == Engine::Postgres {
            vec!["items.track"]
        } else {
            vec!["track"]
        }
    );
    if engine == Engine::Postgres {
        assert_eq!(
            names(Functions),
            vec!["trg()", "value(integer)", "value(text)"]
        );
        assert_eq!(names(Sequences), vec!["item_ids"]);
        assert_eq!(names(Types), vec!["item_state"]);
    } else {
        assert_eq!(names(Functions), vec!["catalog_value"]);
        assert_eq!(names(Events), vec!["later"]);
    }
    let sessions = &service.explorer_catalog[&(String::new(), Sessions)].objects;
    assert!(
        sessions
            .iter()
            .any(|obj| obj.name == initial_id && !obj.kind.is_empty())
    );
    let collations = &service.explorer_catalog[&(String::new(), Collations)].objects;
    assert!(!collations.is_empty() && collations.iter().all(|obj| !obj.kind.is_empty()));
    assert_eq!(service.connection_generation, generation);
    assert_eq!(service.revision, result_revision);
    assert_eq!(service.result.as_ref().unwrap().rows, initial_rows);
    assert!(!service.transaction);

    let page = namespace_page(Views);
    assert_eq!(page.objects.len(), 256);
    assert!(page.previous.is_none());
    let after = page.next.clone().unwrap();
    load_group(
        &mut service,
        Views,
        CatalogRequest {
            after: Some(after),
            ..request.clone()
        },
    );
    let page = &service.explorer_catalog[&(SCHEMA.into(), Views)];
    assert_eq!(page.objects[0].name, "batch_256");
    assert_eq!(page.objects[3].name, "batch_259");
    assert_eq!(page.objects[4].name, "item_names");
    if engine == Engine::Postgres {
        assert_eq!(page.objects[5].kind, "MATERIALIZED VIEW");
    }
    assert!(page.next.is_none());
    let before = page.previous.clone().unwrap();
    load_group(
        &mut service,
        Views,
        CatalogRequest {
            before: Some(before),
            ..request.clone()
        },
    );
    assert_eq!(
        service.explorer_catalog[&(SCHEMA.into(), Views)].objects[0].name,
        "batch_000"
    );
    load_group(
        &mut service,
        Views,
        CatalogRequest {
            prefix: "batch_25".into(),
            ..request.clone()
        },
    );
    assert_eq!(
        service.explorer_catalog[&(SCHEMA.into(), Views)]
            .objects
            .len(),
        10
    );
    load_group(
        &mut service,
        Views,
        CatalogRequest {
            prefix: "batch%".into(),
            ..request.clone()
        },
    );
    assert!(
        service.explorer_catalog[&(SCHEMA.into(), Views)]
            .objects
            .is_empty()
    );
    let unrelated = if engine == Engine::Postgres {
        Events
    } else {
        Sequences
    };
    assert!(
        service
            .dispatch(RemoteCommand::ExplorerCatalog {
                group: unrelated,
                request
            })
            .is_err()
    );
    assert!(!service.is_busy());

    let table = TableRef {
        namespace: SCHEMA.into(),
        name: if engine == Engine::Postgres {
            "item_snapshot"
        } else {
            "item_names"
        }
        .into(),
    };
    send(&mut service, RemoteCommand::InspectColumns(table.clone()));
    assert_eq!(
        service.table_columns[&(table.namespace.clone(), table.name.clone())][0].name,
        "label"
    );
    send(&mut service, RemoteCommand::LoadTable(table));
    assert_eq!(service.result.as_ref().unwrap().rows.len(), 1);
    assert!(service.result.as_ref().unwrap().truncated);
    assert_eq!(service.connection_generation, generation);
    send(&mut service, RemoteCommand::Disconnect);
    assert!(service.explorer_catalog.is_empty());
}

fn fixture_port(variable: &str) -> u16 {
    std::env::var(variable)
        .expect("porta do banco descartável")
        .parse()
        .unwrap()
}

#[test]
#[ignore = "requires disposable PostgreSQL at CODISSEU_SQL_PG_PORT"]
fn explorer_postgres_real_catalog_and_session() {
    exercise(Engine::Postgres, fixture_port("CODISSEU_SQL_PG_PORT"));
}

#[test]
#[ignore = "requires disposable MySQL at CODISSEU_SQL_MY_PORT"]
fn explorer_mysql_real_catalog_and_session() {
    exercise(Engine::Mysql, fixture_port("CODISSEU_SQL_MY_PORT"));
}

#[test]
#[ignore = "requires disposable MariaDB at CODISSEU_SQL_MARIA_PORT"]
fn explorer_mariadb_real_catalog_and_session() {
    exercise(Engine::Mysql, fixture_port("CODISSEU_SQL_MARIA_PORT"));
}
