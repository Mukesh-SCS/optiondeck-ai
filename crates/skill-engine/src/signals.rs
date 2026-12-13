//! Persistent research signal lifecycle (SQLite via rusqlite).

use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::schemas::SetupLifecycle;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalRecord {
    pub signal_id: String,
    pub created_at: DateTime<Utc>,
    pub trigger_timestamp: DateTime<Utc>,
    pub last_evaluation_timestamp: DateTime<Utc>,
    pub session_id: String,
    pub strategy_id: String,
    pub strategy_version: String,
    pub direction: String,
    pub lifecycle_state: SetupLifecycle,
    pub supporting_evidence: Value,
    pub contradicting_evidence: Value,
    pub invalidation_condition: String,
    pub expiration_condition: String,
    pub data_quality_status: String,
    pub symbol: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalTransition {
    pub signal_id: String,
    pub from_state: Option<String>,
    pub to_state: String,
    pub at: DateTime<Utc>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalEvent {
    pub id: i64,
    pub signal_id: String,
    pub from_state: Option<String>,
    pub to_state: String,
    pub at: DateTime<Utc>,
    pub note: String,
}

pub struct SignalStore {
    conn: Mutex<Connection>,
}

impl SignalStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(path)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS research_signals (
                signal_id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                trigger_timestamp TEXT NOT NULL,
                last_evaluation_timestamp TEXT NOT NULL,
                session_id TEXT NOT NULL,
                strategy_id TEXT NOT NULL,
                strategy_version TEXT NOT NULL,
                direction TEXT NOT NULL,
                lifecycle_state TEXT NOT NULL,
                supporting_evidence TEXT NOT NULL,
                contradicting_evidence TEXT NOT NULL,
                invalidation_condition TEXT NOT NULL,
                expiration_condition TEXT NOT NULL,
                data_quality_status TEXT NOT NULL,
                symbol TEXT NOT NULL,
                payload TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS signal_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                signal_id TEXT NOT NULL,
                from_state TEXT,
                to_state TEXT NOT NULL,
                at TEXT NOT NULL,
                note TEXT NOT NULL,
                FOREIGN KEY(signal_id) REFERENCES research_signals(signal_id)
            );
            CREATE INDEX IF NOT EXISTS idx_signals_session ON research_signals(session_id);
            CREATE INDEX IF NOT EXISTS idx_events_signal ON signal_events(signal_id);
            "#,
        )?;
        Ok(())
    }

    pub fn upsert_signal(&self, rec: &SignalRecord) -> rusqlite::Result<bool> {
        Ok(self.upsert_signal_atomic(rec)?.is_some())
    }

    pub fn upsert_signal_atomic(
        &self,
        rec: &SignalRecord,
    ) -> rusqlite::Result<Option<SignalTransition>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        let existing = get_signal_conn(&tx, &rec.signal_id)?;
        if let Some(ref ex) = existing {
            if is_terminal_lifecycle(ex.lifecycle_state)
                && !is_terminal_lifecycle(rec.lifecycle_state)
            {
                return Ok(None);
            }
        }

        let changed = existing
            .as_ref()
            .map(|e| e.lifecycle_state != rec.lifecycle_state)
            .unwrap_or(true);

        tx.execute(
            r#"
            INSERT INTO research_signals (
                signal_id, created_at, trigger_timestamp, last_evaluation_timestamp,
                session_id, strategy_id, strategy_version, direction, lifecycle_state,
                supporting_evidence, contradicting_evidence, invalidation_condition,
                expiration_condition, data_quality_status, symbol, payload
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
            ON CONFLICT(signal_id) DO UPDATE SET
                last_evaluation_timestamp=excluded.last_evaluation_timestamp,
                lifecycle_state=excluded.lifecycle_state,
                supporting_evidence=excluded.supporting_evidence,
                contradicting_evidence=excluded.contradicting_evidence,
                invalidation_condition=excluded.invalidation_condition,
                expiration_condition=excluded.expiration_condition,
                data_quality_status=excluded.data_quality_status,
                payload=excluded.payload
            "#,
            params![
                rec.signal_id,
                rec.created_at.to_rfc3339(),
                rec.trigger_timestamp.to_rfc3339(),
                rec.last_evaluation_timestamp.to_rfc3339(),
                rec.session_id,
                rec.strategy_id,
                rec.strategy_version,
                rec.direction,
                format!("{:?}", rec.lifecycle_state),
                rec.supporting_evidence.to_string(),
                rec.contradicting_evidence.to_string(),
                rec.invalidation_condition,
                rec.expiration_condition,
                rec.data_quality_status,
                rec.symbol,
                rec.payload.to_string(),
            ],
        )?;

        let transition = if changed {
            let from = existing
                .as_ref()
                .map(|e| format!("{:?}", e.lifecycle_state));
            let to_state = format!("{:?}", rec.lifecycle_state);
            let note = if existing.is_none() {
                "created"
            } else {
                "state_transition"
            };
            let at = rec.last_evaluation_timestamp;
            tx.execute(
                r#"INSERT INTO signal_events (signal_id, from_state, to_state, at, note)
                   VALUES (?1,?2,?3,?4,?5)"#,
                params![rec.signal_id, from, to_state, at.to_rfc3339(), note],
            )?;
            Some(SignalTransition {
                signal_id: rec.signal_id.clone(),
                from_state: from,
                to_state,
                at,
                note: note.into(),
            })
        } else {
            None
        };

        tx.commit()?;
        Ok(transition)
    }

    pub fn touch_evaluation(&self, signal_id: &str, at: DateTime<Utc>) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE research_signals SET last_evaluation_timestamp=?1 WHERE signal_id=?2",
            params![at.to_rfc3339(), signal_id],
        )?;
        Ok(())
    }

    pub fn get_signal(&self, id: &str) -> rusqlite::Result<Option<SignalRecord>> {
        let conn = self.conn.lock().unwrap();
        get_signal_conn(&conn, id)
    }

    pub fn list_active(&self, symbol: &str) -> rusqlite::Result<Vec<SignalRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT signal_id, created_at, trigger_timestamp, last_evaluation_timestamp,
                    session_id, strategy_id, strategy_version, direction, lifecycle_state,
                    supporting_evidence, contradicting_evidence, invalidation_condition,
                    expiration_condition, data_quality_status, symbol, payload
             FROM research_signals WHERE symbol=?1
             AND lifecycle_state NOT IN ('Invalidated', 'Expired', 'Blocked')
             ORDER BY last_evaluation_timestamp DESC",
        )?;
        let rows = stmt.query_map(params![symbol], row_to_record)?;
        rows.collect()
    }

    pub fn list_current(&self, symbol: &str, limit: usize) -> rusqlite::Result<Vec<SignalRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT signal_id, created_at, trigger_timestamp, last_evaluation_timestamp,
                    session_id, strategy_id, strategy_version, direction, lifecycle_state,
                    supporting_evidence, contradicting_evidence, invalidation_condition,
                    expiration_condition, data_quality_status, symbol, payload
             FROM research_signals WHERE symbol=?1
             ORDER BY last_evaluation_timestamp DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![symbol, limit as i64], row_to_record)?;
        rows.collect()
    }

    pub fn list_history(&self, symbol: &str, limit: usize) -> rusqlite::Result<Vec<SignalRecord>> {
        self.list_current(symbol, limit)
    }

    pub fn events_for(&self, signal_id: &str) -> rusqlite::Result<Vec<SignalEvent>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, signal_id, from_state, to_state, at, note FROM signal_events
             WHERE signal_id=?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![signal_id], |row| {
            Ok(SignalEvent {
                id: row.get(0)?,
                signal_id: row.get(1)?,
                from_state: row.get(2)?,
                to_state: row.get(3)?,
                at: DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                note: row.get(5)?,
            })
        })?;
        rows.collect()
    }
}

fn is_terminal_lifecycle(s: SetupLifecycle) -> bool {
    matches!(
        s,
        SetupLifecycle::Invalidated | SetupLifecycle::Expired | SetupLifecycle::Blocked
    )
}

fn get_signal_conn(conn: &Connection, id: &str) -> rusqlite::Result<Option<SignalRecord>> {
    let mut stmt = conn.prepare(
        "SELECT signal_id, created_at, trigger_timestamp, last_evaluation_timestamp,
                session_id, strategy_id, strategy_version, direction, lifecycle_state,
                supporting_evidence, contradicting_evidence, invalidation_condition,
                expiration_condition, data_quality_status, symbol, payload
         FROM research_signals WHERE signal_id=?1",
    )?;
    let mut rows = stmt.query(params![id])?;
    if let Some(row) = rows.next()? {
        Ok(Some(row_to_record(row)?))
    } else {
        Ok(None)
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<SignalRecord> {
    let parse_dt = |s: String| {
        DateTime::parse_from_rfc3339(&s)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now())
    };
    let lifecycle = match row.get::<_, String>(8)?.as_str() {
        "Detected" => SetupLifecycle::Detected,
        "Watching" => SetupLifecycle::Watching,
        "ConfirmedResearch" => SetupLifecycle::ConfirmedResearch,
        "PlanReady" => SetupLifecycle::PlanReady,
        "Invalidated" => SetupLifecycle::Invalidated,
        "Expired" => SetupLifecycle::Expired,
        "Blocked" => SetupLifecycle::Blocked,
        _ => SetupLifecycle::Watching,
    };
    Ok(SignalRecord {
        signal_id: row.get(0)?,
        created_at: parse_dt(row.get(1)?),
        trigger_timestamp: parse_dt(row.get(2)?),
        last_evaluation_timestamp: parse_dt(row.get(3)?),
        session_id: row.get(4)?,
        strategy_id: row.get(5)?,
        strategy_version: row.get(6)?,
        direction: row.get(7)?,
        lifecycle_state: lifecycle,
        supporting_evidence: serde_json::from_str(&row.get::<_, String>(9)?).unwrap_or(Value::Null),
        contradicting_evidence: serde_json::from_str(&row.get::<_, String>(10)?)
            .unwrap_or(Value::Null),
        invalidation_condition: row.get(11)?,
        expiration_condition: row.get(12)?,
        data_quality_status: row.get(13)?,
        symbol: row.get(14)?,
        payload: serde_json::from_str(&row.get::<_, String>(15)?).unwrap_or(Value::Null),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_upsert_no_duplicate_events_same_state() {
        let store = SignalStore::open_in_memory().unwrap();
        let rec = SignalRecord {
            signal_id: "sig1".into(),
            created_at: Utc::now(),
            trigger_timestamp: Utc::now(),
            last_evaluation_timestamp: Utc::now(),
            session_id: "2024-01-02".into(),
            strategy_id: "vwap_reclaim".into(),
            strategy_version: "1.0.0".into(),
            direction: "Bullish".into(),
            lifecycle_state: SetupLifecycle::ConfirmedResearch,
            supporting_evidence: json!([]),
            contradicting_evidence: json!([]),
            invalidation_condition: "x".into(),
            expiration_condition: "y".into(),
            data_quality_status: "Ok".into(),
            symbol: "SPY".into(),
            payload: json!({}),
        };
        assert!(store.upsert_signal(&rec).unwrap());
        assert!(!store.upsert_signal(&rec).unwrap());
        assert_eq!(store.events_for("sig1").unwrap().len(), 1);
        assert!(store.get_signal("sig1").unwrap().is_some());
    }
}
