//! Read-only, bounded projections of the SQL server catalogs.
use super::literal;
use crate::remote::{CatalogRequest, Engine};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogPlacement {
    Namespace,
    ServerObjects,
    VirtualViews,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CatalogGroup {
    Tables,
    Views,
    Functions,
    Procedures,
    Triggers,
    Events,
    Sequences,
    Types,
    Collations,
    Sessions,
}

impl CatalogGroup {
    pub fn for_engine(engine: Engine) -> &'static [Self] {
        use CatalogGroup::*;
        match engine {
            Engine::Mysql | Engine::AuroraMysql => &[
                Tables, Views, Functions, Procedures, Triggers, Events, Collations, Sessions,
            ],
            Engine::Postgres | Engine::AuroraPostgres => &[
                Tables, Views, Functions, Procedures, Triggers, Sequences, Types, Collations,
                Sessions,
            ],
            _ => &[],
        }
    }

    pub fn placement(self) -> CatalogPlacement {
        match self {
            Self::Collations => CatalogPlacement::ServerObjects,
            Self::Sessions => CatalogPlacement::VirtualViews,
            _ => CatalogPlacement::Namespace,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Tables => "Tables",
            Self::Views => "Views",
            Self::Functions => "Functions",
            Self::Procedures => "Procedures",
            Self::Triggers => "Triggers",
            Self::Events => "Events",
            Self::Sequences => "Sequences",
            Self::Types => "Types",
            Self::Collations => "Collations",
            Self::Sessions => "Sessions",
        }
    }

    pub fn opens_relation(self) -> bool {
        matches!(self, Self::Tables | Self::Views)
    }
}

pub(crate) fn validate_request(
    engine: Engine,
    group: CatalogGroup,
    request: &CatalogRequest,
) -> Result<(), String> {
    if !CatalogGroup::for_engine(engine).contains(&group) {
        return Err("Grupo de catálogo indisponível neste banco".into());
    }
    if group.placement() == CatalogPlacement::Namespace {
        crate::remote::validate_catalog_name(&request.namespace)?;
    } else if !request.namespace.is_empty() {
        return Err("Grupo do servidor não pertence a um schema".into());
    }
    if request.prefix.len() > 1024 || request.prefix.contains(['\0', '\n', '\r']) {
        return Err("Prefixo inválido; máximo1024 bytes".into());
    }
    for cursor in [&request.after, &request.before].into_iter().flatten() {
        // Qualified PostgreSQL routine signatures can exceed the identifier limit.
        if cursor.is_empty() || cursor.len() > 16 * 1024 || cursor.contains('\0') {
            return Err("Cursor de catálogo inválido".into());
        }
    }
    if request.after.is_some() && request.before.is_some() {
        return Err("Use apenas um cursor de catálogo por página".into());
    }
    Ok(())
}

pub(super) fn query(
    engine: Engine,
    group: CatalogGroup,
    request: &CatalogRequest,
) -> Result<String, String> {
    use CatalogGroup::*;
    validate_request(engine, group, request)?;
    let pg = matches!(engine, Engine::Postgres | Engine::AuroraPostgres);
    let namespace = literal(&request.namespace, pg);
    let catalog = match (pg, group) {
        (_, Tables) => format!(
            "SELECT table_schema AS object_namespace, table_name AS object_name, table_type AS object_kind \
             FROM information_schema.tables WHERE table_schema={namespace} \
             AND table_type NOT IN ('VIEW','SYSTEM VIEW')"
        ),
        (false, Views) => format!(
            "SELECT table_schema AS object_namespace, table_name AS object_name, table_type AS object_kind \
             FROM information_schema.tables WHERE table_schema={namespace} AND table_type IN ('VIEW','SYSTEM VIEW')"
        ),
        (true, Views) => format!(
            "SELECT table_schema AS object_namespace, table_name AS object_name, 'VIEW' AS object_kind \
             FROM information_schema.views WHERE table_schema={namespace} \
             UNION ALL SELECT n.nspname, c.relname, 'MATERIALIZED VIEW' \
             FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace \
             WHERE n.nspname={namespace} AND c.relkind='m' \
             AND pg_catalog.has_schema_privilege(n.oid,'USAGE') AND pg_catalog.has_table_privilege(c.oid,'SELECT')"
        ),
        (false, Functions | Procedures) => {
            let kind = if group == Functions { "FUNCTION" } else { "PROCEDURE" };
            format!(
                "SELECT routine_schema AS object_namespace, routine_name AS object_name, routine_type AS object_kind \
                 FROM information_schema.routines WHERE routine_schema={namespace} AND routine_type='{kind}'"
            )
        }
        (true, Functions | Procedures) => {
            let kinds = if group == Functions { "'f','a','w'" } else { "'p'" };
            format!(
                "SELECT n.nspname AS object_namespace, pg_catalog.quote_ident(p.proname) || '(' || \
                 pg_catalog.oidvectortypes(p.proargtypes) || ')' AS object_name, \
                 CASE p.prokind WHEN 'p' THEN 'PROCEDURE' WHEN 'a' THEN 'AGGREGATE' \
                 WHEN 'w' THEN 'WINDOW FUNCTION' ELSE 'FUNCTION' END AS object_kind \
                 FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_namespace n ON n.oid=p.pronamespace \
                 WHERE n.nspname={namespace} AND p.prokind IN ({kinds}) \
                 AND pg_catalog.has_schema_privilege(n.oid,'USAGE') AND pg_catalog.has_function_privilege(p.oid,'EXECUTE')"
            )
        }
        (false, Triggers) => format!(
            "SELECT trigger_schema AS object_namespace, trigger_name AS object_name, \
             CONCAT(event_object_table, ' · ', action_timing, ' ', event_manipulation) AS object_kind \
             FROM information_schema.triggers WHERE trigger_schema={namespace}"
        ),
        (true, Triggers) => format!(
            "SELECT DISTINCT trigger_schema AS object_namespace, \
             pg_catalog.quote_ident(event_object_table) || '.' || pg_catalog.quote_ident(trigger_name) AS object_name, \
             'TRIGGER' AS object_kind FROM information_schema.triggers WHERE trigger_schema={namespace}"
        ),
        (false, Events) => format!(
            "SELECT event_schema AS object_namespace, event_name AS object_name, status AS object_kind \
             FROM information_schema.events WHERE event_schema={namespace}"
        ),
        (true, Sequences) => format!(
            "SELECT sequence_schema AS object_namespace, sequence_name AS object_name, data_type AS object_kind \
             FROM information_schema.sequences WHERE sequence_schema={namespace}"
        ),
        (true, Types) => format!(
            "SELECT n.nspname AS object_namespace, t.typname AS object_name, CASE t.typtype \
             WHEN 'd' THEN 'DOMAIN' WHEN 'e' THEN 'ENUM' WHEN 'r' THEN 'RANGE' \
             WHEN 'm' THEN 'MULTIRANGE' ELSE 'COMPOSITE' END AS object_kind \
             FROM pg_catalog.pg_type t JOIN pg_catalog.pg_namespace n ON n.oid=t.typnamespace \
             LEFT JOIN pg_catalog.pg_class c ON c.oid=t.typrelid \
             WHERE n.nspname={namespace} AND (t.typtype IN ('d','e','r','m') OR c.relkind='c') \
             AND pg_catalog.has_schema_privilege(n.oid,'USAGE') AND pg_catalog.has_type_privilege(t.oid,'USAGE')"
        ),
        (false, Collations) =>
            // MariaDB returns NULL for collations applicable to more than one charset.
            "SELECT '' AS object_namespace, collation_name AS object_name, \
             COALESCE(character_set_name,'Vários charsets') AS object_kind \
             FROM information_schema.collations".into(),
        (true, Collations) =>
            "SELECT DISTINCT ON (n.nspname,c.collname) n.nspname AS object_namespace, pg_catalog.quote_ident(n.nspname) || '.' || \
             pg_catalog.quote_ident(c.collname) AS object_name, \
             CASE c.collprovider WHEN 'c' THEN 'libc' WHEN 'i' THEN 'ICU' WHEN 'b' THEN 'builtin' \
             ELSE 'default' END AS object_kind FROM pg_catalog.pg_collation c \
             JOIN pg_catalog.pg_namespace n ON n.oid=c.collnamespace \
             WHERE c.collencoding IN (-1,pg_catalog.pg_char_to_encoding(pg_catalog.current_setting('server_encoding'))) \
             AND pg_catalog.has_schema_privilege(n.oid,'USAGE') ORDER BY n.nspname,c.collname,c.collencoding DESC".into(),
        (false, Sessions) =>
            "SELECT COALESCE(db,'') AS object_namespace, CAST(id AS CHAR) AS object_name, \
             CONCAT(command, CASE WHEN db IS NULL THEN '' ELSE CONCAT(' · ',db) END) AS object_kind \
             FROM information_schema.processlist WHERE id > 0 \
             AND user NOT IN ('system user','event_scheduler','unauthenticated user')".into(),
        (true, Sessions) =>
            "SELECT datname AS object_namespace, pid::text AS object_name, COALESCE(state,'Sem acesso ao estado') AS object_kind \
             FROM pg_catalog.pg_stat_activity WHERE datname=pg_catalog.current_database() AND backend_type='client backend'".into(),
        // validate_request checks the engine's group set before any query is built.
        _ => return Err("Grupo de catálogo indisponível neste banco".into()),
    };
    let sort = if pg {
        "object_name COLLATE \"C\""
    } else {
        "CAST(object_name AS BINARY)"
    };
    let mut predicates = Vec::new();
    if !request.prefix.is_empty() {
        let prefix = literal(&request.prefix, pg);
        predicates.push(format!(
            "LOWER(LEFT(object_name,CHAR_LENGTH({prefix})))=LOWER({prefix})"
        ));
    }
    if let Some(after) = &request.after {
        predicates.push(format!("{sort}>{}", literal(after, pg)));
    }
    if let Some(before) = &request.before {
        predicates.push(format!("{sort}<{}", literal(before, pg)));
    }
    let selection = if predicates.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", predicates.join(" AND "))
    };
    let order = if request.before.is_some() {
        "DESC"
    } else {
        "ASC"
    };
    Ok(format!(
        "SELECT object_namespace,object_name,object_kind FROM ({catalog}) AS entries{selection} ORDER BY {sort} {order} LIMIT 257"
    ))
}
