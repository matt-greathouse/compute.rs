use super::*;
use enigo::{Coordinate, Direction, InputError, InputResult};
use libxdo::XDo;

struct X11(XDo);

pub(super) fn input(method: &str, p: &Value, guard: &mut InputGuard<'_>) -> Result<Value> {
    thread_local! {
        static DISPLAY: std::cell::RefCell<Option<X11>> = const { std::cell::RefCell::new(None) };
    }
    DISPLAY.with_borrow_mut(|display| {
        if display.is_none() {
            *display = Some(X11(XDo::new(None)?));
        }
        let result = deliver(display.as_mut().unwrap(), method, p, guard);
        if result.is_err() {
            *display = None;
        }
        result
    })
}

fn key_name(key: Key) -> InputResult<&'static str> {
    xkeysym::Keysym::from(key)
        .name()
        .and_then(|name| name.strip_prefix("XK_"))
        .ok_or(InputError::InvalidInput("unsupported X11 key"))
}

impl Keyboard for X11 {
    fn fast_text(&mut self, text: &str) -> InputResult<Option<()>> {
        self.0
            .enter_text(text, 1000)
            .map_err(|_| InputError::Simulate("X11 typing failed"))?;
        Ok(Some(()))
    }

    fn key(&mut self, key: Key, direction: Direction) -> InputResult<()> {
        let name = key_name(key)?;
        match direction {
            Press => self.0.send_keysequence_down(name, 1000),
            Release => self.0.send_keysequence_up(name, 1000),
            Click => self.0.send_keysequence(name, 1000),
        }
        .map_err(|_| InputError::Simulate("X11 key event failed"))
    }

    fn raw(&mut self, _: u16, _: Direction) -> InputResult<()> {
        Err(InputError::InvalidInput("use named keys on X11"))
    }
}

impl Mouse for X11 {
    fn button(&mut self, button: Button, direction: Direction) -> InputResult<()> {
        let number = match button {
            Button::Left => 1,
            Button::Middle => 2,
            Button::Right => 3,
            _ => return Err(InputError::InvalidInput("unsupported X11 button")),
        };
        match direction {
            Press => self.0.mouse_down(number),
            Release => self.0.mouse_up(number),
            Click => self.0.click(number),
        }
        .map_err(|_| InputError::Simulate("X11 button event failed"))
    }

    fn move_mouse(&mut self, x: i32, y: i32, coordinate: Coordinate) -> InputResult<()> {
        match coordinate {
            Abs => self.0.move_mouse(x, y, 0),
            Coordinate::Rel => self.0.move_mouse_relative(x, y),
        }
        .map_err(|_| InputError::Simulate("X11 pointer movement failed"))
    }

    fn scroll(&mut self, length: i32, axis: Axis) -> InputResult<()> {
        let number = match (axis, length < 0) {
            (Axis::Vertical, true) => 4,
            (Axis::Vertical, false) => 5,
            (Axis::Horizontal, true) => 6,
            (Axis::Horizontal, false) => 7,
        };
        for _ in 0..length.unsigned_abs() {
            self.0
                .click(number)
                .map_err(|_| InputError::Simulate("X11 scroll failed"))?;
        }
        Ok(())
    }

    fn main_display(&self) -> InputResult<(i32, i32)> {
        let err = || InputError::Simulate("cannot query X11 display size");
        let geometry = linux::run("xdotool", &["getdisplaygeometry"]).map_err(|_| err())?;
        let (w, h) = geometry.split_once(' ').ok_or_else(err)?;
        Ok((w.parse().map_err(|_| err())?, h.parse().map_err(|_| err())?))
    }

    fn location(&self) -> InputResult<(i32, i32)> {
        let err = || InputError::Simulate("cannot query X11 pointer location");
        let output = linux::run("xdotool", &["getmouselocation", "--shell"]).map_err(|_| err())?;
        let coord = |prefix: &str| {
            output
                .lines()
                .find_map(|line| line.strip_prefix(prefix)?.parse().ok())
                .ok_or_else(err)
        };
        Ok((coord("X=")?, coord("Y=")?))
    }
}

#[test]
fn translates_keys_for_xdo() {
    assert_eq!(key_name(Key::Return).unwrap(), "Return");
    assert_eq!(key_name(Key::Control).unwrap(), "Control_L");
    assert_eq!(key_name(Key::Unicode('v')).unwrap(), "v");
}
