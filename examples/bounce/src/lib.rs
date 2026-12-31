//! Tap to launch bouncing blocks.

use randroid::{rgb, App, Event, Touch};

randroid::main!(run);

const SIZE: i32 = 90;
const COLORS: [u32; 4] = [rgb(255, 110, 90), rgb(255, 200, 70), rgb(90, 220, 160), rgb(100, 170, 255)];

struct Block {
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
}

fn run(app: &App) {
    let mut blocks = vec![Block { x: 100, y: 200, dx: 9, dy: 7 }];
    while app.running() {
        for event in app.events() {
            if let Event::Touch { kind: Touch::Down, x, y, .. } = event {
                let n = blocks.len() as i32;
                let dir = if n % 2 == 0 { 1 } else { -1 };
                blocks.push(Block { x: x as i32, y: y as i32, dx: dir * (6 + n % 5), dy: 8 - n % 4 });
                randroid::log(&format!("blocks: {}", blocks.len()));
            }
        }
        app.draw(|frame| {
            frame.clear(rgb(18, 20, 34));
            for (i, b) in blocks.iter_mut().enumerate() {
                b.x += b.dx;
                b.y += b.dy;
                if b.x <= 0 || b.x + SIZE >= frame.width() {
                    b.dx = if b.x <= 0 { b.dx.abs() } else { -b.dx.abs() };
                }
                if b.y <= 0 || b.y + SIZE >= frame.height() {
                    b.dy = if b.y <= 0 { b.dy.abs() } else { -b.dy.abs() };
                }
                frame.fill_rect(b.x, b.y, SIZE, SIZE, COLORS[i % COLORS.len()]);
            }
        });
    }
}
