use super::*;
pub fn worker(work: &Path) -> Result<()> {
    let run = || -> Result<Value> {
        let job = read_json(&work.join("job.json"))?;
        let path = field(&job, "path")?;
        let cfg = Settings::load()?;
        cfg.check_policy(job["policy"].as_str())?;
        let policy = cfg.policy_id();
        let builtin = path.strip_prefix("builtin:");
        let restricted = !cfg.full() && builtin.is_none();
        let mut info = json!({});
        let text = if let Some(id) = builtin {
            let app = compute_platform::catalog::built_in(&cfg, id);
            permit(
                compute_platform::catalog::reserved(id) && app.available,
                "Integration is unavailable",
            )?;
            info = json!({"id":app.id,"title":app.title,"capabilities":app.capabilities,"pointer":app.capabilities.iter().any(|v|v=="click"),"web":app.capabilities.iter().any(|v|v=="open_website")});
            if id == "desktop" {
                if cfg.full() {
                    DESKTOP.into()
                } else {
                    include_str!("../../../apps/limited.lua").into()
                }
            } else if id == "amazon" {
                info["browser"] = json!(cfg.browser);
                if cfg.full() {
                    info["back_keys"] = json!(compute_platform::BROWSER_BACK);
                }
                include_str!("../../../apps/amazon.lua").into()
            } else {
                include_str!("../../../apps/integration.lua").into()
            }
        } else {
            fs::read_to_string(path).with_context(|| format!("cannot read {path}"))?
        };
        let mut modules = std::collections::BTreeMap::new();
        if cfg.apps.values().any(|v| {
            Path::new(v).file_name().is_some_and(|n| n == "app.toml")
                && Path::new(v).with_file_name("main.lua") == Path::new(path)
        }) {
            let dir = Path::new(path).with_file_name("modules");
            if dir.is_dir() && !dir.is_symlink() {
                for file in fs::read_dir(dir)? {
                    let file = file?;
                    let p = file.path();
                    if file.file_type()?.is_file()
                        && p.extension().is_some_and(|v| v == "lua")
                        && let Some(name) = p
                            .file_stem()
                            .and_then(|v| v.to_str())
                            .filter(|s| valid_name(s) && *s != "compute")
                    {
                        modules.insert(name.to_string(), fs::read_to_string(p)?);
                    }
                }
            }
        }
        let session = field(&job["context"], "session")?.to_owned();
        let key = work.join("lease");
        let schema = job["schema"] == true;
        let operation_id = serde_json::from_value::<Option<Uuid>>(job["operation_id"].clone())?;
        let deadline_ms = job["deadline_ms"].as_i64();
        let lua = mlua::Lua::new();
        if restricted {
            lua.set_memory_limit(32 * 1024 * 1024)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
        }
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
                    req.policy = Some(policy.clone());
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
            lua.globals().set("__context", {
                let ctx = lua.to_value(&job["context"])?;
                ctx.as_table().unwrap().set("restricted", restricted)?;
                ctx
            })?;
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
                .call(runtime.clone())?;
            let api: mlua::Table = runtime.get("ac")?;
            api.set("integration_info", lua.to_value(&info)?)?;
            let chunk = lua
                .load(&text)
                .set_name(path)
                .set_mode(mlua::ChunkMode::Text);
            let chunk = if restricted {
                let env: mlua::Table = lua
                    .load(include_str!("../lua/restricted.lua"))
                    .call((api, lua.to_value(&modules)?))?;
                chunk.set_environment(env).into_function()?
            } else {
                let preload: mlua::Table = lua
                    .globals()
                    .get::<mlua::Table>("package")?
                    .get("preload")?;
                for (id, src) in modules {
                    preload.set(
                        id,
                        lua.load(src)
                            .set_mode(mlua::ChunkMode::Text)
                            .into_function()?,
                    )?;
                }
                chunk.into_function()?
            };
            let mut params = mlua::MultiValue::new();
            params.push_back(mlua::Value::Function(chunk));
            for a in args {
                params.push_back(mlua::Value::String(lua.create_string(a)?))
            }
            lua.from_value(runner.call(params)?)
        };
        let mut result = execute().map_err(|e| anyhow::anyhow!("{e}"))?;
        if restricted && result["data"]["result"]["__ac_mcp_result"] == true {
            return Ok(error(
                "permission_denied",
                "Custom file attachments are disabled in Limited Access",
            ));
        }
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
