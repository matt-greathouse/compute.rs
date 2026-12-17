use mlua::{Lua, LuaSerdeExt, Result, Value};
use serde_json::Value as Json;
use std::time::Instant;

pub fn install(lua: &Lua) -> Result<()> {
    let api = lua.create_table()?;
    api.set("null", lua.null())?;
    api.set("array_mt", lua.array_metatable())?;
    api.set(
        "encode",
        lua.create_function(|lua, value: Value| {
            let json: Json = lua.from_value(value)?;
            serde_json::to_string(&json).map_err(mlua::Error::external)
        })?,
    )?;
    api.set(
        "decode",
        lua.create_function(|lua, text: String| {
            let v: Json = serde_json::from_str(&text).map_err(mlua::Error::external)?;
            lua.to_value(&v)
        })?,
    )?;
    let start = Instant::now();
    lua.globals().set(
        "__clock",
        lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64()))?,
    )?;
    lua.globals().set("__json", api)?;
    lua.globals().set(
        "__validate",
        lua.create_function(
            |lua, (schema, v, path, defaults): (Value, Value, String, bool)| {
                let spec: Json = lua.from_value(schema)?;
                let mut obj: Json = lua.from_value(v)?;
                match super::schema::validate(&spec, &mut obj, &path, defaults) {
                    Ok(()) => Ok((true, lua.to_value(&obj)?)),
                    Err(e) => Ok((false, Value::String(lua.create_string(e.to_string())?))),
                }
            },
        )?,
    )?;
    Ok(())
}
