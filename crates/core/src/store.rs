use super::*;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

pub struct Store(Connection);
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let db = Connection::open(root.join("compute.sqlite"))?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS lease (id INTEGER PRIMARY KEY CHECK(id=1),session TEXT,token TEXT,owner TEXT,purpose TEXT,expires INTEGER,deadline INTEGER);
 CREATE TABLE IF NOT EXISTS events (id INTEGER PRIMARY KEY,session TEXT,ts INTEGER,kind TEXT,detail TEXT);
 CREATE INDEX IF NOT EXISTS by_session ON events(session,id);")?;
        Ok(Self(db))
    }
    pub fn record(&self, session: &str, kind: &str, detail: &Value) -> Result<i64> {
        self.0.execute(
            "INSERT INTO events(session,ts,kind,detail) VALUES(?,?,?,?)",
            params![session, now(), kind, detail.to_string()],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn events(&self, session: &str, limit: i64) -> Result<Value> {
        let mut q = self.0.prepare(
            "SELECT id,ts,kind,detail FROM events WHERE session=? ORDER BY id DESC LIMIT ?",
        )?;
        let rows=q.query_map(params![session,limit.clamp(1,1000)],|row|Ok(json!({"id":row.get::<_,i64>(0)?,"timestamp":row.get::<_,i64>(1)?,"kind":row.get::<_,String>(2)?,"detail":serde_json::from_str::<Value>(&row.get::<_,String>(3)?).unwrap_or_default()})))?;
        Ok(json!({"events":rows.collect::<Result<Vec<_>,_>>()?}))
    }
    pub fn authorize(&self, s: &str, token: Option<&str>) -> Result<()> {
        let count: i32 = self.0.query_row(
            "SELECT count(*) FROM lease WHERE session=? AND token=? AND expires>?",
            params![s, token, now()],
            |r| r.get(0),
        )?;
        ensure!(count == 1, ComputeError::LeaseRequired);
        Ok(())
    }
    pub fn control(&mut self, s: &str, op: &str, p: &Value, auth: Option<&str>) -> Result<Value> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let t = now();
        tx.execute("INSERT INTO events(session,ts,kind,detail) SELECT session,?,'expired','{}' FROM lease WHERE expires<=?",[t,t])?;
        tx.execute("DELETE FROM lease WHERE expires<=?", [t])?;
        let existing = tx
            .query_row(
                "SELECT session,token,owner,purpose,expires,deadline FROM lease",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .optional()?;
        let token = p["token"].as_str().or(auth);
        let ttl = p["ttl_ms"].as_i64().unwrap_or(600000);
        let max = match p["max_runtime_ms"].as_i64() {
            Some(0) | None => 14400000,
            Some(v) => v,
        };
        ensure!(
            (1..=86400000).contains(&ttl) && (1..=86400000).contains(&max),
            "invalid lease duration"
        );
        let owner = p["owner"].as_str().unwrap_or("cli");
        let purpose = p["purpose"].as_str().unwrap_or("desktop automation");
        let mut log = true;
        let result = match op {
            "status" => {
                log = false;
                json!({"active":existing.is_some(),"session":existing.map(|(s,_,o,p,e,d)|json!({"session":s,"owner":o,"purpose":p,"expires_at":e,"deadline":d}))})
            }
            "metrics" => {
                log = false;
                let mut q =
                    tx.prepare("SELECT kind,count(*) FROM events WHERE session=? GROUP BY kind")?;
                let counts = q
                    .query_map([s], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                json!({"active":existing.is_some(),"counts":counts,"remaining_ms":existing.as_ref().map(|l|l.4-t).unwrap_or_default()})
            }
            "acquire" | "resume" if existing.is_none() => {
                ensure!(
                    !owner.trim().is_empty() && !purpose.trim().is_empty(),
                    "owner and purpose required"
                );
                let key = Uuid::new_v4().to_string();
                let e = t + ttl.min(max);
                tx.execute(
                    "INSERT INTO lease VALUES(1,?,?,?,?,?,?)",
                    params![s, key, owner, purpose, e, t + max],
                )?;
                json!({"session":{"token":key,"expires_at":e,"owner":owner,"purpose":purpose}})
            }
            "acquire" => anyhow::bail!(ComputeError::DesktopBusy),
            "renew" | "resume" | "release" => {
                let (session, key, _, _, _, deadline) =
                    existing.context(ComputeError::LeaseExpired)?;
                ensure!(
                    session == s && token == Some(key.as_str()),
                    ComputeError::InvalidLease
                );
                if op == "release" {
                    tx.execute("DELETE FROM lease", [])?;
                    json!({"released":true})
                } else {
                    let e = (t + ttl).min(deadline);
                    tx.execute("UPDATE lease SET expires=?", [e])?;
                    json!({"session":{"token":key,"expires_at":e}})
                }
            }
            _ => anyhow::bail!("unknown session command"),
        };
        if log {
            tx.execute(
                "INSERT INTO events(session,ts,kind,detail) VALUES(?,?,?,?)",
                params![s, t, op, json!({"owner":owner}).to_string()],
            )?;
        }
        tx.commit()?;
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusivity() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut db = Store::open(dir.path())?;
        let mut other = Store::open(dir.path())?;
        let r = db.control("a", "acquire", &json!({}), None)?;
        let key = r["session"]["token"].as_str();
        assert!(other.control("b", "acquire", &json!({}), None).is_err());
        assert!(other.authorize("b", key).is_err());
        assert!(db.control("a", "release", &json!({}), Some("bad")).is_err());
        db.control("a", "renew", &json!({}), key)?;
        db.authorize("a", key)?;
        assert!(
            !other
                .control("a", "status", &json!({}), None)?
                .to_string()
                .contains(key.unwrap())
        );
        db.control("a", "release", &json!({}), key)?;
        other.control("b", "acquire", &json!({}), None)?;
        assert_eq!(db.events("a", 20)?["events"].as_array().unwrap().len(), 3);
        Ok(())
    }
    #[test]
    fn simultaneous_acquisition_has_a_single_winner() -> Result<()> {
        let d = tempfile::tempdir()?;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(5));
        let mut clients = vec![];
        for i in 0..5 {
            let mut db = Store::open(d.path())?;
            let start = barrier.clone();
            clients.push(std::thread::spawn(move || {
                start.wait();
                db.control(&format!("demo{i}"), "acquire", &json!({}), None)
                    .is_ok()
            }));
        }
        let winners = clients
            .into_iter()
            .map(|c| c.join().unwrap())
            .filter(|x| *x)
            .count();
        assert_eq!(winners, 1);
        Ok(())
    }
    #[test]
    fn expiry() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut db = Store::open(d.path())?;
        db.control("a", "acquire", &json!({"max_runtime_ms":1}), None)?;
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(
            db.control("a", "status", &json!({}), None)?["active"],
            false
        );
        Ok(())
    }
}
