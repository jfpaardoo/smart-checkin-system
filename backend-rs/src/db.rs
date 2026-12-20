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

    let mut disable_prepared = base.to_ascii_lowercase().contains("pooler.supabase.com")
        || base.contains(":6543/")
        || base.ends_with(":6543");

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
    // On transaction poolers (e.g. Supabase :6543), avoid pinning idle connections forever
    // and skip extra pre-acquire ping round-trips.
    let min_connections = if disable_prepared { 0 } else { 1 };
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
        .idle_timeout(Duration::from_secs(30))
        .max_lifetime(Duration::from_secs(600))
        .acquire_timeout(Duration::from_secs(15))
        .test_before_acquire(!disable_prepared)
        .connect_with(opts)
        .await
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
}
