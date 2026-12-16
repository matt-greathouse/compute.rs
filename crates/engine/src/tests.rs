use super::*;
fn engine() -> (tempfile::TempDir, Engine) {
    let d = tempfile::tempdir().unwrap();
    let e = Engine::new(d.path().to_owned()).unwrap();
    (d, e)
}
fn request(m: &str, p: Value) -> Request {
    Request::new("default", m, p, None)
}
#[test]
fn check_all_protected_routes() {
    let (_d, mut e) = engine();
    for m in METHODS.split_whitespace() {
        if matches!(
            m,
            "permissions" | "ping" | "shutdown" | "schema" | "capabilities" | "batch"
        ) || m.starts_with("control_session_")
        {
            continue;
        }
        let res = e.handle(&request(m, json!({})));
        assert_eq!(res["code"], "invalid_lease", "{m}: {res}");
        let res = e.handle(&request(
            "batch",
            json!({"steps":[{"method":m,"id":"blocked"}]}),
        ));
        assert_eq!(
            res["data"]["results"][0]["code"], "invalid_lease",
            "{m}: {res}"
        );
    }
    assert_eq!(
        e.handle(&request("permissions", json!({"request":true})))["code"],
        "invalid_lease"
    );
}
#[test]
fn forbidden_batches_and_order() {
    let (_d, mut e) = engine();
    for stop in [true, false] {
        let v=e.handle(&request("batch",json!({"stopOnError":stop,"steps":[{"method":"ping"},{"method":"shutdown"},{"method":"batch"},{"method":"ping"}]})));
        assert_eq!(v["data"]["executed"], if stop { 2 } else { 4 });
        assert_eq!(v["data"]["failed"], if stop { 1 } else { 2 })
    }
}
#[test]
fn bad_protocol() {
    let (_d, mut e) = engine();
    let mut req = request("ping", json!({}));
    req.version = 2;
    assert_eq!(e.handle(&req)["code"], "invalid_request");
    req.version = 1;
    req.session = "..".into();
    assert_eq!(e.handle(&req)["code"], "invalid_request");
    assert!(
        serde_json::from_value::<Request>(
            json!({"version":1,"session":"a","method":"ping","params":{},"extra":1})
        )
        .is_err()
    );
}
#[test]
fn split_png() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("src.png");
    image::RgbImage::new(10, 37).save(&path).unwrap();
    let mut p = json!({"path":path,"outputDir":d.path(),"chunkHeight":16,"overlap":4});
    let v = images("image_split", &p).unwrap();
    assert_eq!(v["chunks"][2]["height"], 13);
    assert_eq!(v["chunks"][1]["y"], 12);
    p["overlap"] = json!(16);
    assert!(images("image_split", &p).is_err())
}
#[test]
fn timed_wait_guard() {
    let (_d, mut e) = engine();
    assert_eq!(
        e.handle(&request("wait", json!({"delayMs":1001})))["code"],
        "invalid_lease"
    );
    assert_eq!(e.handle(&request("wait", json!({"delayMs":0})))["ok"], true)
}
