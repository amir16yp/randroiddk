use randroid::{rgb, App, Event};

randroid::main!(run);

fn run(app: &App) {
    let (mut x, mut y) = (100, 100);
    while app.running() {
        for event in app.events() {
            let Event::Touch { x: tx, y: ty, .. } = event else { continue };
            (x, y) = (tx as i32, ty as i32);
        }
        app.draw(|frame| {
            frame.clear(rgb(20, 24, 40));
            frame.fill_rect(x - 60, y - 60, 120, 120, rgb(255, 170, 60));
        });
    }
}
