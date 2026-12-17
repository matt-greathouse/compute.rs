use anyhow::{Result, bail, ensure};
use serde_json::Value;

pub fn validate(schema: &Value, v: &mut Value, path: &str, defaults: bool) -> Result<()> {
    if let Some(choices) = schema["enum"].as_array() {
        ensure!(choices.contains(v), "{path} is not an allowed choice");
    }
    match schema["type"].as_str() {
        None => {}
        Some("string") => ensure!(v.is_string(), "{path} must be a string"),
        Some("boolean") => ensure!(v.is_boolean(), "{path} must be a boolean"),
        Some("null") => ensure!(v.is_null(), "{path} must be null"),
        Some(kind @ ("integer" | "number")) => {
            let Some(n) = v.as_f64() else {
                bail!("{path} must be a {kind}")
            };
            ensure!(
                kind != "integer" || n.fract() == 0.,
                "{path} must be an integer"
            );
            if let Some(min) = schema["minimum"].as_f64() {
                ensure!(n >= min, "{path} must be at least {min}")
            }
            if let Some(max) = schema["maximum"].as_f64() {
                ensure!(n <= max, "{path} must be at most {max}")
            }
        }
        Some("array") => {
            let Some(a) = v.as_array_mut() else {
                bail!("{path} must be an array")
            };
            if let Some(spec) = schema.get("items") {
                for (i, item) in a.iter_mut().enumerate() {
                    validate(spec, item, &format!("{path}[{}]", i + 1), defaults)?
                }
            }
        }
        Some("object") => {
            let Some(obj) = v.as_object_mut() else {
                bail!("{path} must be an object")
            };
            let props = &schema["properties"];
            if defaults && let Some(fields) = props.as_object() {
                for (name, spec) in fields {
                    if let Some(d) = spec.get("default") {
                        obj.entry(name).or_insert_with(|| d.clone());
                    }
                }
            }
            if let Some(required) = schema["required"].as_array() {
                for key in required.iter().filter_map(Value::as_str) {
                    ensure!(obj.contains_key(key), "{path}.{key} is required")
                }
            }
            for (k, item) in obj {
                if let Some(spec) = props.get(k) {
                    validate(spec, item, &format!("{path}.{k}"), defaults)?
                } else {
                    ensure!(
                        schema["additionalProperties"] != false,
                        "{path}.{k} is not allowed"
                    )
                }
            }
        }
        Some(kind) => bail!("unknown schema type {kind}"),
    }
    Ok(())
}

#[test]
fn checks_nested_values_and_defaults() {
    use serde_json::json;
    let schema = json!({"type":"object","properties":{"list":{"type":"array","items":{"type":"integer","minimum":1}},"mode":{"enum":["on","off"],"default":"off"}},"additionalProperties":false});
    let mut v = json!({"list":[1,2]});
    validate(&schema, &mut v, "input", true).unwrap();
    assert_eq!(v["mode"], "off");
    for mut bad in [
        json!({"list":[0]}),
        json!({"mode":"x"}),
        json!({"missing":1}),
    ] {
        assert!(validate(&schema, &mut bad, "input", true).is_err());
    }
}
