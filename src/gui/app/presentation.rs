use super::*;

impl App {
    pub(super) fn render(
        &mut self,
        b: &mut Booth,
        ui: &mut Loading,
        f: &Frame,
        fonts: [&Font; 4],
    ) -> Result<(), String> {
        ui.renderer.set_low_performance(self.prefs.low_performance);
        if self.invalidate {
            ui.renderer.cache.invalidate_thumbs();
            self.invalidate = false;
        }
        ui.renderer
            .cache
            .pump(f, matches!(self.screen, Screen::Wardrobe(_)))?;
        layout::begin_frame();
        clear_background(color_u8!(18, 20, 19, 255));
        match &mut self.screen {
            Screen::Hub => ui.lobby.draw(),
            Screen::Wardrobe(s) => {
                let camera =
                    layout::PreviewCamera::new(vec2(screen_width(), screen_height()), s.lab());
                ui.renderer.wardrobe(camera);
                s.render(b, camera)?;
            }
            Screen::Studio | Screen::Hidden => draw_canvas(
                b,
                self.studio.preview_canvas(f.size),
                f.size.x,
                f.move_marker.zip(ui.renderer.cache.get(MOVE_ICON)),
            )?,
        }
        ui.renderer.draw(f, fonts, self.router.focus_hit(f));
        layout::present_frame();
        Ok(())
    }
}

fn draw_canvas(
    b: &mut Booth,
    canvas: Rect,
    logical_width: f32,
    marker: Option<(Rect, &Texture2D)>,
) -> Result<(), String> {
    let scale = screen_width() / logical_width * screen_dpi_scale();
    let width = (canvas.w * scale).round().max(1.) as u32;
    let height = (canvas.h * scale).round().max(1.) as u32;
    let marker = marker.map(|(r, texture)| {
        let x = width as f32 / canvas.w;
        let y = height as f32 / canvas.h;
        (Rect::new(r.x * x, r.y * y, r.w * x, r.h * y), texture)
    });
    b.render_with_marker(width, height, false, marker)?;
    layout::begin();
    draw_texture_ex(
        &b.target.texture,
        canvas.x,
        canvas.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(canvas.w, canvas.h)),
            flip_y: true,
            ..Default::default()
        },
    );
    Ok(())
}
