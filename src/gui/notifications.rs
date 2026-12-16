use super::{design::*, frame::Frame};
use macroquad::prelude::*;
use std::{cell::RefCell, time::Instant};
struct Notice {
    message: String,
    created: Instant,
    color: Color,
}
thread_local! {static ACTIVE:RefCell<Option<Notice>>=const{RefCell::new(None)};}
fn show(message: String, color: Color) {
    ACTIVE.set(Some(Notice {
        message,
        created: Instant::now(),
        color,
    }));
}
pub fn error(message: impl Into<String>) {
    let text = message.into();
    tracing::error!("{text}");
    show(text, FLAME);
}
pub fn success(message: impl Into<String>) {
    let text = message.into();
    tracing::info!("{text}");
    show(text, MINT);
}
pub fn append(f: &mut Frame) {
    ACTIVE.with_borrow(|notice| {
        if let Some(n) = notice
            && n.created.elapsed().as_secs() < 5
        {
            let age = n.created.elapsed().as_secs_f32();
            let a = (age.min(5. - age) / CLOSED).clamp(0., 1.);
            let r = Rect::new(f.size.x / 2. - 310., 12., 620., 38.);
            f.shape(r, Shape::Button, Color { a, ..n.color });
            f.label(r, &n.message, BODY, Color { a, ..WHITE });
        }
    });
}
