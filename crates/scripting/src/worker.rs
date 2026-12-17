use super::*;
pub fn worker(work: &Path) -> Result<()> {
    let run = || -> Result<Value> {
        let job = read_json(&work.join("job.json"))?;
        let path = field(&job, "path")?;
        let text = if path == "builtin:desktop" {
            DESKTOP.into()
        } else {
            fs::read_to_string(path).with_context(|| format!("cannot read {path}"))?
        };
        let session = field(&job["context"], "session")?.to_owned();
        let key = work.join("lease");
        let schema = job["schema"] == true;
        let operation_id = serde_json::from_value::<Option<Uuid>>(job["operation_id"].clone())?;
        let deadline_ms = job["deadline_ms"].as_i64();
        let lua = mlua::Lua::new();
        let send = lua
            .create_function(move |lua, (raw, t): (mlua::Value, String)| {
                let mut steps: Value = lua.from_value(raw)?;
                let request = || -> Result<Value> {
                    ensure!(!schema, "actions are disabled during schema discovery");

                    for step in steps.as_array_mut().context("expected array")? {
                        if step["params"] == json!([]) {
                            step["params"] = json!({})
                        }
                    }
                    let transitions = steps.as_array().unwrap().iter().any(|s| {
                        matches!(
                            s["method"].as_str(),
                            Some("session.acquire" | "session.resume" | "session.release")
                        )
                    });
                    let _transition = if transitions {
                        let f = fs::File::create(key.with_extension("lock"))?;
                        f.lock()?;
                        Some(f)
                    } else {
                        None
                    };
                    let mut req = Request::new(
                        &session,
                        "batch",
                        json!({"steps":steps}),
                        (!t.is_empty()).then_some(t),
                    );
                    req.operation_id = operation_id;
                    req.deadline_ms = deadline_ms;
                    let r = daemon::send(&req)?;
                    if let Some(rows) = r["data"]["results"].as_array() {
                        for (step, row) in steps.as_array().unwrap().iter().zip(rows) {
                            if row["ok"] != true {
                                continue;
                            }
                            match step["method"].as_str() {
                                Some("session.acquire" | "session.resume") => atomic(
                                    &key,
                                    field(&row["data"]["session"], "token")?.as_bytes(),
                                )?,
                                Some("session.release") => atomic(&key, b"")?,
                                _ => {}
                            }
                        }
                    }
                    Ok(r)
                };
                lua.to_value(&request().map_err(mlua::Error::external)?)
            })
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let execute = || -> mlua::Result<Value> {
            bindings::install(&lua)?;
            lua.globals().set("__compute_batch", send)?;
            lua.globals().set(
                "__compute_write_json",
                lua.create_function(|_, (path, contents): (String, String)| {
                    atomic(Path::new(&path), contents.as_bytes()).map_err(mlua::Error::external)
                })?,
            )?;
            lua.globals()
                .set("__context", lua.to_value(&job["context"])?)?;
            let args: Vec<String> =
                serde_json::from_value(job["args"].clone()).map_err(mlua::Error::external)?;
            let arg = lua.create_sequence_from(args.clone())?;
            arg.set(0, path)?;
            lua.globals().set("arg", arg)?;
            let runtime = lua.create_table()?;
            runtime.set(
                "methods",
                lua.create_sequence_from(protocol::METHODS.iter().copied())?,
            )?;
            for &(name, src) in MODULES {
                lua.load(src)
                    .set_name(format!("compute/{name}.lua"))
                    .call::<()>(runtime.clone())?;
            }
            let runner: mlua::Function = lua
                .load(include_str!("../lua/init.lua"))
                .set_name("compute/init.lua")
                .call(runtime)?;
            let chunk = lua.load(&text).set_name(path).into_function()?;
            let mut params = mlua::MultiValue::new();
            params.push_back(mlua::Value::Function(chunk));
            for a in args {
                params.push_back(mlua::Value::String(lua.create_string(a)?))
            }
            lua.from_value(runner.call(params)?)
        };
        let mut result = execute().map_err(|e| anyhow::anyhow!("{e}"))?;
        if result["ok"] == false && result["error"].is_string() {
            let mut failed = error(
                result["code"].as_str().unwrap_or("script_failed"),
                result["error"].as_str().unwrap_or_default(),
            );
            if let Some(d) = result.get_mut("data") {
                failed["data"] = d.take();
            }
            result = failed;
        }
        Ok(result)
    };
    let result = run().unwrap_or_else(|e| error("script_failed", format!("{e:#}")));
    write_json(&work.join("reply.json"), &result)
}
