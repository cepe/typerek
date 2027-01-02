//! The demo data has to keep up with the schema and the features.

use typerek::domain::Username;
use typerek::services::accounts;
use typerek::store::Db;

/// Tables that only a browser with push notifications or a merge of accounts fills.
const FILLED_BY_USE: [&str; 4] =
    ["account_merges", "match_reminders", "push_outbox", "push_subscriptions"];

#[test]
fn the_demo_data_loads_and_fills_every_table() {
    let db = Db::open_in_memory().unwrap();
    let mut conn = db.lock();
    accounts::create_admin(&mut conn, &Username::new("Ania-admin").unwrap(), "digest").unwrap();
    conn.execute_batch(include_str!("../demo/data.sql")).unwrap();

    let mut tables = conn
        .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .unwrap();
    let tables: Vec<String> =
        tables.query_map([], |row| row.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
    for table in tables.iter().filter(|table| !FILLED_BY_USE.contains(&table.as_str())) {
        let sql = format!("SELECT count(*) FROM {table}");
        let rows: i64 = conn.query_row(&sql, [], |row| row.get(0)).unwrap();
        assert!(rows > 0, "add demo data for the table {table}");
    }
}
