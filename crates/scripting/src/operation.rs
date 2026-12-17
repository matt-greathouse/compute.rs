use super::*;
pub(super) fn terminal(path: &Path, result: Value) -> Result<Value> {
    write_json(&path.join("result.json"), &result)?;
    let mut state = read_json(&path.join("operation.json"))?;
    state["finished"] = json!(now());
    state["status"] = json!(if result["ok"] == true {
        "completed"
    } else if result["error"]["code"] == "operation_cancelled" {
        "cancelled"
    } else {
        "failed"
    });
    write_json(&path.join("operation.json"), &state)?;
    Ok(result)
}
pub fn operation_dir(id: Uuid) -> Result<PathBuf> {
    Ok(home()?.join("operations").join(id.to_string()))
}
pub fn operation(id: Uuid, action: &str, opts: &Value) -> Result<Value> {
    let dir = operation_dir(id)?;
    let mut state = read_json(&dir.join("operation.json"))?;
    let cfg = Settings::load()?;
    cfg.configured()?;
    if action != "cancel" && (!cfg.full() || state.get("policy").is_some()) {
        permit(
            state["policy"] == cfg.policy_id(),
            "Operation belongs to another access policy.",
        )?;
    }
    if state["status"] == "running"
        && (dir.join("ready").exists()
            || now() - state["started"].as_i64().unwrap_or_default() > 10000)
    {
        let guard = fs::File::create(dir.join("supervisor.lock"))?;
        if guard.try_lock().is_ok() {
            state = read_json(&dir.join("operation.json"))?;
            let cfg = Settings::load()?;
            cfg.configured()?;
            if action != "cancel" && (!cfg.full() || state.get("policy").is_some()) {
                permit(
                    state["policy"] == cfg.policy_id(),
                    "Operation belongs to another access policy.",
                )?;
            }
            if state["status"] == "running" {
                let result = read_json(&dir.join("result.json"))
                    .unwrap_or_else(|_| error("supervisor_lost", "operation supervisor exited"));
                terminal(&dir, result)?;
                state = read_json(&dir.join("operation.json"))?;
            }
        }
    }
    let pending = state["status"] == "running";
    match action {
        "get" => {
            state["cancel_requested"] = json!(dir.join("cancel").exists());
            for key in ["progress", "approval"] {
                if let Ok(v) = read_json(&dir.join(format!("{key}.json"))) {
                    state[key] = v
                }
            }
            Ok(ok(state))
        }
        "result" => {
            if pending {
                Ok(ok(state))
            } else {
                read_json(&dir.join("result.json"))
            }
        }
        "cancel" => {
            ensure!(pending, "operation already ended");
            atomic(&dir.join("cancel"), b"1")?;
            Ok(ok(json!({"cancel_requested":true})))
        }
        "approve" | "deny" => {
            let lock = fs::File::create(dir.join("approval.lock"))?;
            lock.lock()?;
            let path = dir.join("approval.json");
            let mut v = read_json(&path)?;
            ensure!(
                pending
                    && !dir.join("cancel").exists()
                    && v["id"] == field(opts, "approval_id")?
                    && v["status"] == "pending"
                    && v["expires_at"].as_i64().unwrap_or(0) > now() / 1000,
                "approval missing or expired"
            );
            v["status"] = json!(if action == "approve" {
                "approved"
            } else {
                "denied"
            });
            v["note"] = opts["note"].clone();
            v["responded_at"] = json!(now() / 1000);
            write_json(&path, &v)?;
            Ok(ok(v))
        }
        _ => bail!("unknown operation action"),
    }
}
