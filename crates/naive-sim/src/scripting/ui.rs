//! Lua ui API registration.

use super::ScriptRuntime;
use crate::presentation::{FontMetrics, UiFrame, UiIntent, Viewport};
use std::cell::RefCell;
use std::rc::Rc;

/// `ui.image(x, y, w, h, path [, r, g, b, a])` arguments.
type UiImageArgs = (
    f32,
    f32,
    f32,
    f32,
    String,
    Option<f32>,
    Option<f32>,
    Option<f32>,
    Option<f32>,
);

impl ScriptRuntime {
    /// Register UI overlay API (text, rect, rounded rect, image, flash, screen dimensions).
    pub fn register_ui_api(
        &self,
        ui_renderer: Rc<RefCell<UiFrame>>,
        bitmap_font: FontMetrics,
        surface_config: Rc<RefCell<Viewport>>,
    ) -> Result<(), String> {
        let globals = self.lua.globals();
        let ui_table = self.lua.create_table().map_err(|e| e.to_string())?;

        // ui.text(x, y, text, size, r, g, b, a)
        let ui = ui_renderer.clone();
        let text_fn = self
            .lua
            .create_function(
                move |_,
                      (x, y, text, size, r, g, b, a): (
                    f32,
                    f32,
                    String,
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                )| {
                    let mut ui = ui.borrow_mut();
                    ui.intents.push(UiIntent::Text {
                        x,
                        y,
                        text,
                        size,
                        color: [r, g, b, a],
                    });
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
        ui_table.set("text", text_fn).map_err(|e| e.to_string())?;

        // ui.rect(x, y, w, h, r, g, b, a)
        let ui = ui_renderer.clone();
        let rect_fn = self
            .lua
            .create_function(
                move |_, (x, y, w, h, r, g, b, a): (f32, f32, f32, f32, f32, f32, f32, f32)| {
                    let mut ui = ui.borrow_mut();
                    ui.intents.push(UiIntent::Rect {
                        x,
                        y,
                        width: w,
                        height: h,
                        color: [r, g, b, a],
                    });
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
        ui_table.set("rect", rect_fn).map_err(|e| e.to_string())?;

        // ui.rounded_rect(x, y, w, h, radius, r, g, b, a)
        let ui = ui_renderer.clone();
        let rounded_fn = self
            .lua
            .create_function(
                move |_,
                      (x, y, w, h, radius, r, g, b, a): (
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                )| {
                    let mut ui = ui.borrow_mut();
                    ui.intents.push(UiIntent::RoundedRect {
                        x,
                        y,
                        width: w,
                        height: h,
                        radius,
                        color: [r, g, b, a],
                    });
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
        ui_table
            .set("rounded_rect", rounded_fn)
            .map_err(|e| e.to_string())?;

        // ui.image(x, y, w, h, path [, r, g, b, a])
        let ui = ui_renderer.clone();
        let image_fn = self
            .lua
            .create_function(move |_, (x, y, w, h, path, r, g, b, a): UiImageArgs| {
                let mut ui = ui.borrow_mut();
                ui.intents.push(UiIntent::Image {
                    x,
                    y,
                    width: w,
                    height: h,
                    path,
                    color: [
                        r.unwrap_or(1.0),
                        g.unwrap_or(1.0),
                        b.unwrap_or(1.0),
                        a.unwrap_or(1.0),
                    ],
                });
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        ui_table.set("image", image_fn).map_err(|e| e.to_string())?;

        // ui.flash(r, g, b, a, duration)
        let ui = ui_renderer.clone();
        let flash_fn = self
            .lua
            .create_function(move |_, (r, g, b, a, dur): (f32, f32, f32, f32, f32)| {
                let mut ui = ui.borrow_mut();
                ui.set_flash([r, g, b, a], dur);
                Ok(())
            })
            .map_err(|e| e.to_string())?;
        ui_table.set("flash", flash_fn).map_err(|e| e.to_string())?;

        // ui.text_width(text, font_size) -> pixels
        let font = bitmap_font;
        let text_width_fn = self
            .lua
            .create_function(move |_, (text, font_size): (String, f32)| {
                Ok(font.text_width(&text, font_size))
            })
            .map_err(|e| e.to_string())?;
        ui_table
            .set("text_width", text_width_fn)
            .map_err(|e| e.to_string())?;

        // ui.screen_width() -> number
        let config = surface_config.clone();
        let width_fn = self
            .lua
            .create_function(move |_, ()| {
                let config = config.borrow();
                Ok(config.width as f32)
            })
            .map_err(|e| e.to_string())?;
        ui_table
            .set("screen_width", width_fn)
            .map_err(|e| e.to_string())?;

        // ui.screen_height() -> number
        let config = surface_config.clone();
        let height_fn = self
            .lua
            .create_function(move |_, ()| {
                let config = config.borrow();
                Ok(config.height as f32)
            })
            .map_err(|e| e.to_string())?;
        ui_table
            .set("screen_height", height_fn)
            .map_err(|e| e.to_string())?;

        globals.set("ui", ui_table).map_err(|e| e.to_string())?;
        Ok(())
    }
}
