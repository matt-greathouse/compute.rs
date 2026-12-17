use super::*;

pub fn resolve(p: &Value, refs: &[Value]) -> Result<Value> {
    if p.get("x").is_some() && p.get("y").is_some() {
        return Ok(json!({"x":native::integer(p,"x")?,"y":native::integer(p,"y")?}));
    }
    let target = p["target"].as_str().unwrap_or("");
    if let Some(pair) = target.strip_prefix("point:") {
        let (x, y) = pair.split_once(',').context("invalid point")?;
        let x = x.trim().parse::<f64>()?;
        let y = y.trim().parse::<f64>()?;
        ensure!(x.is_finite() && y.is_finite(), "invalid point");
        return Ok(json!({"x":x,"y":y}));
    }
    let mut out = if let Some(rect) = target.strip_prefix("rect:") {
        let v = rect
            .split(',')
            .map(|n| n.trim().parse::<f64>())
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            v.len() == 4 && v.iter().all(|n| n.is_finite()),
            "expected left,top,right,bottom"
        );
        json!({"bounds":{"left":v[0],"top":v[1],"right":v[2],"bottom":v[3]}})
    } else if p["rect"].is_object() {
        json!({"bounds":p["rect"]})
    } else if let Some(id) = target.strip_prefix('@') {
        refs.iter()
            .find(|v| v["ref"] == id)
            .cloned()
            .context("unknown reference")?
    } else {
        ensure!(
            target.starts_with("role:"),
            "expected @reference, role:, point: or rect"
        );
        let found = find(target, refs);
        ensure!(
            found.len() == 1,
            "expected one matching element, got {}",
            found.len()
        );
        found[0].clone()
    };
    let b = &out["bounds"];
    let x = b["x"]
        .as_f64()
        .or(b["left"].as_f64())
        .context("missing left")?;
    let y = b["y"]
        .as_f64()
        .or(b["top"].as_f64())
        .context("missing top")?;
    let w = b["width"]
        .as_f64()
        .or_else(|| b["right"].as_f64().map(|r| r - x))
        .context("missing width")?;
    let h = b["height"]
        .as_f64()
        .or_else(|| b["bottom"].as_f64().map(|r| r - y))
        .context("missing height")?;
    ensure!(w > 0. && h > 0., "invalid bounds");
    let fx = p["rect_click_x_fraction"].as_f64().unwrap_or(0.5);
    let fy = p["rect_click_y_fraction"].as_f64().unwrap_or(0.5);
    ensure!(
        (0.0..=1.).contains(&fx) && (0.0..=1.).contains(&fy),
        "invalid click fraction"
    );
    out["x"] = json!((x + fx * w).round());
    out["y"] = json!((y + fy * h).round());
    Ok(out)
}
pub fn resolve_drag(params: &mut Value, refs: &[Value]) -> Result<()> {
    for endpoint in ["from", "to"] {
        if let Some(spec) = params[endpoint].as_str() {
            let pos = resolve(&json!({"target": spec}), refs)?;
            if let Some(pid) = pos["pid"].as_u64() {
                ensure!(
                    native::active()?["pid"] == pid,
                    "target application lost focus"
                );
            }
            for axis in ["x", "y"] {
                params[format!("{endpoint}_{axis}")] = json!(native::integer(&pos, axis)?);
            }
        }
    }
    Ok(())
}

pub fn find(q: &str, refs: &[Value]) -> Vec<Value> {
    let lower = q.to_lowercase();
    let (role, name) = if let Some(r) = lower.strip_prefix("role:") {
        r.split_once("[name=")
            .map(|(a, b)| (a, b.trim_end_matches(']').trim_matches('"')))
            .unwrap_or((r, ""))
    } else {
        ("", lower.as_str())
    };
    refs.iter()
        .filter(|v| {
            let r = v["role"].as_str().unwrap_or("").to_lowercase();
            let n = v["name"].as_str().unwrap_or("").to_lowercase();
            (role.is_empty() || r.trim_start_matches("ax") == role) && n.contains(name)
        })
        .map(|v| {
            let mut row = v.clone();
            row["target"] = json!(format!("@{}", v["ref"].as_str().unwrap_or("")));
            row
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_endpoints_use_native_coordinate_fields() {
        let mut params = json!({"from":"@e1", "to":"point:-8,7"});
        let refs = [json!({"ref":"e1", "bounds":{"x":5,"y":10,"width":10,"height":20}})];
        resolve_drag(&mut params, &refs).unwrap();
        assert_eq!(params["from_x"], 10);
        assert_eq!(params["from_y"], 20);
        assert_eq!(params["to_x"], -8);
        assert_eq!(params["to_y"], 7);
        Command::parse("mouse.drag", &params).unwrap();
    }
    #[test]
    fn role() {
        let r = json!({"role":"AXButton","name":"Accept","ref":"e1","bounds":{"x":2,"y":6,"width":10,"height":20}});
        for t in ["@e1", "role:button[name=\"Accept\"]"] {
            let a = resolve(&json!({"target":t}), std::slice::from_ref(&r)).unwrap();
            assert_eq!(a["x"], 7.);
            assert_eq!(a["y"], 16.);
        }
        assert!(resolve(&json!({"target":"role:button"}), &[r.clone(), r]).is_err());
    }
    #[test]
    fn point_and_rect() {
        assert!(resolve(&json!({"target":"point:NaN,3"}), &[]).is_err());
        assert_eq!(
            resolve(&json!({"target":"rect:2,5,6,9"}), &[]).unwrap()["y"],
            7.
        );
        assert!(resolve(&json!({"target":"rect:0,0,0,8"}), &[]).is_err());
        assert!(resolve(&json!({"target":"point:x,3"}), &[]).is_err());
        assert_eq!(
            resolve(
                &json!({"rect":{"left":0,"top":10,"right":12,"bottom":14}}),
                &[]
            )
            .unwrap()["x"],
            6.
        );
    }
}
