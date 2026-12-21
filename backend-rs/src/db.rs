use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use std::str::FromStr;
use std::time::Duration;

const JDBC_ONLY_PARAMS: &[&str] = &[
    "preparethreshold",
    "pgbouncer",
    "preferquerymode",
    "sockettimeout",
    "connecttimeout",
    "logintimeout",
];

/// Parses a PostgreSQL connection URL, stripping JDBC-only query parameters
/// and disabling server-side prepared statements when connecting through a
/// transaction pooler such as Supabase PgBouncer (`:6543` / `prepareThreshold=0`).
pub fn build_connect_options(database_url: &str) -> Result<(PgConnectOptions, bool), sqlx::Error> {
    let (base, rest) = match database_url.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (database_url, None),
    };

    let mut disable_prepared = base.contains(":6543/") || base.ends_with(":6543");

    let cleaned_url = match rest {
        Some(query_and_frag) => {
            let (query, frag) = match query_and_frag.split_once('#') {
                Some((q, f)) => (q, Some(f)),
                None => (query_and_frag, None),
            };
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| {
                    let trimmed = pair.trim();
                    if trimmed.is_empty() {
                        return false;
                    }
                    let (key, val) = trimmed
                        .split_once('=')
                        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim()))
                        .unwrap_or_else(|| (trimmed.to_ascii_lowercase(), ""));
                    if (key == "preparethreshold" && val == "0")
                        || (key == "pgbouncer" && val.eq_ignore_ascii_case("true"))
                    {
                        disable_prepared = true;
                    }
                    !JDBC_ONLY_PARAMS.contains(&key.as_str())
                })
                .collect();

            let mut out = base.to_string();
            if !kept.is_empty() {
                out.push('?');
                out.push_str(&kept.join("&"));
            }
            if let Some(f) = frag {
                out.push('#');
                out.push_str(f);
            }
            out
        }
        None => base.to_string(),
    };

    let mut opts = PgConnectOptions::from_str(&cleaned_url)?;
    if disable_prepared {
        tracing::info!(
            "Detected transaction pooler / prepareThreshold=0; disabling SQLx prepared statement cache"
        );
        opts = opts.statement_cache_capacity(0);
    }

    Ok((opts, disable_prepared))
}

pub async fn create_pool(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    let (opts, disable_prepared) = build_connect_options(database_url)?;
    // Keep 1 warm TLS connection alive to avoid 200–300ms TLS reconnect spikes on Render <-> Supabase.
    let min_connections = 1;
    let max_conns = max_connections.max(1);
    tracing::info!(
        host = %opts.get_host(),
        port = opts.get_port(),
        database = opts.get_database().unwrap_or(""),
        ssl_mode = ?opts.get_ssl_mode(),
        disable_prepared,
        min_connections,
        max_connections = max_conns,
        "Initializing PostgreSQL connection pool"
    );
    PgPoolOptions::new()
        .max_connections(max_conns)
        .min_connections(min_connections)
        .idle_timeout(Duration::from_secs(300))
        .max_lifetime(Duration::from_secs(600))
        .acquire_timeout(Duration::from_secs(15))
        .test_before_acquire(!disable_prepared)
        .connect_with(opts)
        .await
}

struct HibernateEntityTable {
    name: &'static str,
    max_id_sql: &'static str,
    alter_default_sql: &'static str,
}

const HIBERNATE_ENTITY_TABLES: &[HibernateEntityTable] = &[
    HibernateEntityTable {
        name: "appusers",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM appusers",
        alter_default_sql:
            "ALTER TABLE appusers ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "audit_logs",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM audit_logs",
        alter_default_sql:
            "ALTER TABLE audit_logs ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "authorities",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM authorities",
        alter_default_sql:
            "ALTER TABLE authorities ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "checkins",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM checkins",
        alter_default_sql:
            "ALTER TABLE checkins ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "cloud_settings",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM cloud_settings",
        alter_default_sql:
            "ALTER TABLE cloud_settings ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "companies",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM companies",
        alter_default_sql:
            "ALTER TABLE companies ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "departments",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM departments",
        alter_default_sql:
            "ALTER TABLE departments ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "formation_attendances",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM formation_attendances",
        alter_default_sql:
            "ALTER TABLE formation_attendances ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "formations",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM formations",
        alter_default_sql:
            "ALTER TABLE formations ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "jwt_blacklisted_tokens",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM jwt_blacklisted_tokens",
        alter_default_sql:
            "ALTER TABLE jwt_blacklisted_tokens ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "password_reset_tokens",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM password_reset_tokens",
        alter_default_sql:
            "ALTER TABLE password_reset_tokens ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "platform_statistics",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM platform_statistics",
        alter_default_sql:
            "ALTER TABLE platform_statistics ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "push_subscriptions",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM push_subscriptions",
        alter_default_sql:
            "ALTER TABLE push_subscriptions ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "user_passkeys",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM user_passkeys",
        alter_default_sql:
            "ALTER TABLE user_passkeys ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
    HibernateEntityTable {
        name: "user_sessions",
        max_id_sql: "SELECT COALESCE(MAX(id)::BIGINT, 0) FROM user_sessions",
        alter_default_sql:
            "ALTER TABLE user_sessions ALTER COLUMN id SET DEFAULT nextval('entity_sequence')",
    },
];

/// Ensures Hibernate-created entity tables whose `id` column has no PostgreSQL `DEFAULT`
/// (because Java JPA used `@SequenceGenerator("entity_sequence")`) receive
/// `DEFAULT nextval('entity_sequence')`, advancing the sequence past the global maximum `id`.
/// Fast no-op when all tables already use `SERIAL`/`IDENTITY` or already have a default.
pub async fn ensure_hibernate_id_defaults(pool: &PgPool) -> Result<usize, sqlx::Error> {
    let rows: Vec<(String, bool)> = sqlx::query_as(
        "SELECT table_name, (column_default IS NULL AND is_identity = 'NO') AS missing_default \
         FROM information_schema.columns \
         WHERE table_schema = current_schema() \
           AND column_name = 'id' \
           AND data_type IN ('smallint', 'integer', 'bigint')",
    )
    .fetch_all(pool)
    .await?;

    let mut missing_tables: Vec<&HibernateEntityTable> = Vec::new();
    let mut existing_tables: Vec<&HibernateEntityTable> = Vec::new();

    for (table_name, missing_default) in rows {
        if let Some(entry) = HIBERNATE_ENTITY_TABLES
            .iter()
            .find(|t| t.name == table_name)
        {
            existing_tables.push(entry);
            if missing_default {
                missing_tables.push(entry);
            }
        }
    }

    if missing_tables.is_empty() {
        return Ok(0);
    }

    sqlx::query("CREATE SEQUENCE IF NOT EXISTS entity_sequence START WITH 1000")
        .execute(pool)
        .await?;

    let mut global_max_id: i64 = 0;
    for table in existing_tables {
        let max_id: i64 = sqlx::query_scalar(table.max_id_sql).fetch_one(pool).await?;
        if max_id > global_max_id {
            global_max_id = max_id;
        }
    }

    if global_max_id > 0 {
        sqlx::query(
            "SELECT setval('entity_sequence', GREATEST((SELECT last_value FROM entity_sequence), $1), true)",
        )
        .bind(global_max_id)
        .execute(pool)
        .await?;
    }

    let mut patched_names: Vec<&'static str> = Vec::new();
    for table in &missing_tables {
        sqlx::query(table.alter_default_sql).execute(pool).await?;
        patched_names.push(table.name);
    }

    tracing::info!(
        patched = patched_names.len(),
        global_max_id,
        tables = ?patched_names,
        "Attached entity_sequence DEFAULT to Hibernate-managed id columns"
    );

    Ok(patched_names.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supabase_pooler_url_disables_statement_cache_and_strips_jdbc_params() {
        let url = "postgresql://user:pass@aws-1-eu-west-1.pooler.supabase.com:6543/postgres?sslmode=require&prepareThreshold=0";
        let (opts, disabled) = build_connect_options(url).expect("should parse supabase url");
        assert!(disabled);
        assert_eq!(opts.get_port(), 6543);
        assert_eq!(opts.get_database(), Some("postgres"));
    }

    #[test]
    fn direct_postgres_url_keeps_statement_cache_enabled() {
        let url = "postgres://postgres:test@127.0.0.1:5432/smartcheckin";
        let (opts, disabled) = build_connect_options(url).expect("should parse local url");
        assert!(!disabled);
        assert_eq!(opts.get_port(), 5432);
        assert_eq!(opts.get_database(), Some("smartcheckin"));
    }

    #[test]
    fn pgbouncer_query_param_disables_statement_cache() {
        let url = "postgres://user:pass@db.example.com:5432/mydb?pgbouncer=true&sslmode=require";
        let (_opts, disabled) = build_connect_options(url).expect("should parse pgbouncer url");
        assert!(disabled);
    }

    #[test]
    fn supabase_session_mode_5432_keeps_statement_cache_enabled() {
        let url = "postgresql://user:pass@aws-1-eu-west-1.pooler.supabase.com:5432/postgres?sslmode=require";
        let (opts, disabled) = build_connect_options(url).expect("should parse session mode url");
        assert!(!disabled);
        assert_eq!(opts.get_port(), 5432);
    }
}
