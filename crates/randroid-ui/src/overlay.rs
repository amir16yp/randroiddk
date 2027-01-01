use crate::{Color, Draw, Ui};
use randroid::TouchControls;

impl Ui<'_> {
    /// Updates on-screen game controls with this frame's touches and draws them
    /// above everything. Call it once a frame.
    ///
    /// Widgets underneath still see the first finger, so keep them clear of the
    /// controls.
    pub fn touch_controls(&mut self, controls: &mut TouchControls) {
        let input = self.input;
        controls.update(&self.events, (input.width, input.height), input.density, input.insets);
        let d = input.density;
        for shape in controls.shapes() {
            let (x, y, r) = (shape.x / d, shape.y / d, shape.radius / d);
            let color = match (shape.solid, shape.active) {
                (_, true) => self.theme.accent.alpha(if shape.solid { 0.85 } else { 0.28 }),
                (true, false) => self.theme.muted.alpha(0.55),
                (false, false) => self.theme.muted.alpha(0.22),
            };
            self.top.push(Draw::Rect { x: x - r, y: y - r, w: r * 2.0, h: r * 2.0, radius: r, blur: 0.0, color });
            if !shape.label.is_empty() {
                let size = (r * 0.8).round();
                let (w, h) = self.platform.text_size(shape.label, size, None);
                self.top.push(Draw::Text {
                    x: x - w / 2.0,
                    y: y - h / 2.0,
                    size,
                    width: None,
                    rtl: false,
                    color: Color::rgb(255, 255, 255),
                    text: shape.label.to_owned(),
                });
            }
        }
    }
}
