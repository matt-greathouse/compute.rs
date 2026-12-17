use super::*;
use enigo::{Coordinate, Direction, InputResult};

#[derive(Default)]
struct Sink {
    events: Vec<&'static str>,
}
impl Keyboard for Sink {
    fn fast_text(&mut self, _: &str) -> InputResult<Option<()>> {
        self.events.push("text");
        Ok(Some(()))
    }
    fn key(&mut self, _: Key, _: Direction) -> InputResult<()> {
        self.events.push("key");
        Ok(())
    }
    fn raw(&mut self, _: u16, _: Direction) -> InputResult<()> {
        unreachable!()
    }
}
impl Mouse for Sink {
    fn button(&mut self, _: Button, d: Direction) -> InputResult<()> {
        self.events.push(if matches!(d, Release) {
            "release"
        } else {
            "press"
        });
        Ok(())
    }
    fn move_mouse(&mut self, _: i32, _: i32, _: Coordinate) -> InputResult<()> {
        self.events.push("move");
        Ok(())
    }
    fn scroll(&mut self, _: i32, _: Axis) -> InputResult<()> {
        self.events.push("scroll");
        Ok(())
    }
    fn main_display(&self) -> InputResult<(i32, i32)> {
        Ok((1024, 768))
    }
    fn location(&self) -> InputResult<(i32, i32)> {
        Ok((20, 30))
    }
}
#[test]
fn denied_input_never_reaches_backend() {
    for method in [
        "keyboard.type",
        "keyboard.press",
        "clipboard.paste",
        "mouse.down",
        "mouse.up",
        "mouse.move",
        "mouse.click",
        "mouse.drag",
        "mouse.scroll",
    ] {
        let mut sink = Sink::default();
        let params = json!({"text":"secret","keys":"ctrl+l","x":100,"y":100,"from_x":1,"from_y":1,"to_x":20,"to_y":10,"dy":20});
        let mut checked = false;
        let result = deliver(&mut sink, method, &params, &mut |point| {
            checked = true;
            assert_eq!(method.starts_with("mouse."), point.is_some());
            bail!("unpaired")
        });
        assert!(
            checked && result.is_err() && sink.events.is_empty(),
            "{method}"
        );
    }
}
#[test]
fn interrupted_pointer_path_never_clicks() {
    let mut sink = Sink::default();
    let mut points = Vec::new();
    let result = deliver(
        &mut sink,
        "mouse.click",
        &json!({"x":450,"y":500,"steps":6,"duration_ms":10}),
        &mut |point| {
            points.push(point.unwrap());
            ensure!(points.len() < 3, "lost focus");
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(sink.events, ["move", "move"]);
    assert!(!points.contains(&(450, 500)));
}
#[test]
fn interrupted_gestures_clean_up() {
    let mut sink = Sink::default();
    let mut calls = 0;
    let p = json!({"from_x":20,"from_y":30,"to_x":100,"to_y":200,"instant":true});
    let result = deliver(&mut sink, "mouse.drag", &p, &mut |_| {
        calls += 1;
        ensure!(calls < 3, "disconnected");
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(sink.events, ["move", "press", "release"]);
    let mut sink = Sink::default();
    let result = deliver(
        &mut sink,
        "keyboard.type",
        &json!({"text":"abc"}),
        &mut |_| {
            calls += 1;
            ensure!(calls < 6, "changed document");
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(sink.events, ["text"]);
}
