//! A picture of the plan larger than the screen: the view goes over it in steps, and the pieces are
//! put together.

use super::{RailApp, ToastKind};
use crate::camera::Camera;
use egui::{Align2, ColorImage, Rect, RichText};
use geom::{Bounds, Vec2};
use std::path::PathBuf;

/// More would not fit in memory on a small computer.
const MAX_PIXELS: f64 = 150e6;

pub struct Form {
    whole: bool,
    width: f64,
}

pub struct Big {
    path: PathBuf,
    area: Bounds,
    /// Picture pixels per millimetre, and per screen point.
    px: f64,
    ppp: f64,
    /// Size of the view (points).
    view: Rect,
    image: image::RgbaImage,
    tile: usize,
    pub frames: u8,
    saved: Camera,
}

impl Big {
    fn new(path: PathBuf, area: Bounds, width: f64, cam: Camera, ppp: f64) -> Big {
        let px = width / area.size().x;
        let size = (width.round() as u32, (area.size().y * px).round().max(1.0) as u32);
        let image = image::RgbaImage::new(size.0, size.1);
        Big { path, area, px, ppp, view: cam.viewport, image, tile: 0, frames: 0, saved: cam }
    }

    /// Whole pixels shown by the view at once.
    fn step(&self) -> (f64, f64) {
        let whole = |points: f32| (f64::from(points) * self.ppp).floor().max(1.0);
        (whole(self.view.width()), whole(self.view.height()))
    }

    fn grid(&self) -> (usize, usize) {
        let (w, h) = self.step();
        ((f64::from(self.image.width()) / w).ceil() as usize, (f64::from(self.image.height()) / h).ceil() as usize)
    }

    fn corner(&self) -> (f64, f64) {
        let ((w, h), cols) = (self.step(), self.grid().0);
        ((self.tile % cols) as f64 * w, (self.tile / cols) as f64 * h)
    }

    /// The camera for the piece being taken.
    fn camera(&self) -> Camera {
        let (x, y) = self.corner();
        let scale = self.px / self.ppp;
        let at = Vec2::new(self.area.min.x + x / self.px, self.area.max.y - y / self.px);
        let half = Vec2::new(f64::from(self.view.width()), -f64::from(self.view.height())) * (0.5 / scale);
        Camera { center: at + half, scale, viewport: self.view }
    }

    /// Put a piece in its place. False once it was the last.
    fn paste(&mut self, piece: &ColorImage) -> bool {
        let (x, y) = self.corner();
        let [w, _] = piece.resolution();
        for (i, c) in piece.pixels().iter().enumerate() {
            let (px, py) = (x as u32 + (i % w) as u32, y as u32 + (i / w) as u32);
            if px < self.image.width() && py < self.image.height() {
                self.image.put_pixel(px, py, image::Rgba([c.r(), c.g(), c.b(), 255]));
            }
        }
        self.tile += 1;
        self.frames = 0;
        let (cols, rows) = self.grid();
        self.tile < cols * rows
    }
}

impl RailApp {
    pub(super) fn ask_picture(&mut self) {
        if self.view3d.on {
            self.picture_dialog();
        } else {
            self.edit_ui.picture_form = Some(Form { whole: true, width: 4000.0 });
        }
    }

    fn picture_area(&self, whole: bool) -> Bounds {
        if whole {
            return self.layout.table.bounds().union(self.layout.bounds()).expand(40.0);
        }
        let v = self.cam.viewport;
        let mut b = Bounds::EMPTY;
        b.include(self.cam.to_world(v.min));
        b.include(self.cam.to_world(v.max));
        b
    }

    pub(super) fn picture_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.edit_ui.picture_form.take() else { return };
        let (mut open, mut go) = (true, false);
        let area = self.picture_area(form.whole);
        let ratio = area.size().y / area.size().x.max(1.0);
        egui::Window::new(lang::tr!("Image du plan", "Picture of the plan", "Bild des Plans"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    ui.label(lang::tr!("Montrer", "Show", "Zeigen"));
                    ui.selectable_value(
                        &mut form.whole,
                        true,
                        lang::tr!("tout le réseau", "the whole layout", "die ganze Anlage"),
                    );
                    ui.selectable_value(
                        &mut form.whole,
                        false,
                        lang::tr!("la vue actuelle", "the current view", "die aktuelle Ansicht"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(lang::tr!("Largeur", "Width", "Breite"));
                    for (w, label) in [
                        (2000.0, lang::tr!("écran", "screen", "Bildschirm")),
                        (4000.0, lang::tr!("grande", "large", "groß")),
                        (8000.0, lang::tr!("affiche", "poster", "Poster")),
                    ] {
                        ui.selectable_value(&mut form.width, w, label);
                    }
                    let most = (MAX_PIXELS / ratio).sqrt().min(16_000.0).floor();
                    form.width = form.width.min(most);
                    ui.add(crate::library::num(&mut form.width).range(500.0..=most).speed(20.0).suffix(" px"));
                });
                let size = lang::trf!(
                    "{:.0} × {:.0} pixels",
                    "{:.0} × {:.0} pixels",
                    "{0:.0} × {1:.0} Pixel",
                    form.width,
                    form.width * ratio
                );
                ui.label(RichText::new(size).small().color(self.pal.text_weak));
                ui.add_space(8.0);
                go = ui.button(lang::tr!("Enregistrer l'image…", "Save the picture…", "Bild speichern…")).clicked();
            });
        if go {
            if let Some(path) = self.picture_path() {
                self.start_big_picture(path, form.whole, form.width, f64::from(ctx.pixels_per_point()));
            }
        } else if open {
            self.edit_ui.picture_form = Some(form);
        }
    }

    pub(super) fn start_big_picture(&mut self, path: PathBuf, whole: bool, width: f64, ppp: f64) {
        // nothing chosen, nothing blinking on the picture
        self.selection.clear();
        self.decor.sel = None;
        self.decor.more.clear();
        self.build.active_end = None;
        self.fit_pending = false;
        let big = Big::new(path, self.picture_area(whole), width, self.cam, ppp);
        self.cam = big.camera();
        self.edit_ui.big = Some(big);
    }

    /// One frame of the picture being taken: draw, take, next piece.
    pub(super) fn big_picture_step(&mut self, ctx: &egui::Context) {
        // asked for at start-up: once the window is laid out
        if let Some((_, frames)) = &mut self.edit_ui.poster {
            *frames += 1;
            ctx.request_repaint();
            if *frames > 10
                && let Some((path, _)) = self.edit_ui.poster.take()
            {
                self.start_big_picture(path, true, 5000.0, f64::from(ctx.pixels_per_point()));
            }
        }
        let Some(mut big) = self.edit_ui.big.take() else { return };
        ctx.request_repaint();
        big.frames = big.frames.saturating_add(1);
        if big.frames == 2 {
            self.edit_ui.take_shot(ctx);
        }
        let result = match self.edit_ui.shot() {
            Some(shot) if big.paste(&shot.region(&big.view, Some(ctx.pixels_per_point()))) => {
                self.cam = big.camera();
                self.edit_ui.big = Some(big);
                return;
            }
            Some(_) => big.image.save(&big.path).map_err(|e| e.to_string()),
            None if big.frames > 120 => Err(lang::tr!(
                "le système n'a pas fourni l'image",
                "the system did not provide the picture",
                "das System hat kein Bild geliefert"
            )
            .to_owned()),
            None => {
                self.edit_ui.big = Some(big);
                return;
            }
        };
        self.cam = big.saved;
        match result {
            Ok(()) => {
                let (w, h) = big.image.dimensions();
                self.notify(
                    lang::trf!(
                        "Image enregistrée : {w} × {h} pixels",
                        "Picture saved: {w} × {h} pixels",
                        "Bild gespeichert: {w} × {h} Pixel"
                    ),
                    ToastKind::Success,
                );
            }
            Err(e) => self.notify(
                lang::trf!("Image impossible : {e}", "Cannot make the picture: {e}", "Bild nicht möglich: {e}"),
                ToastKind::Error,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, Pos2, pos2};

    #[test]
    fn the_pieces_fit_together() {
        let view = Rect::from_min_max(pos2(260.0, 48.0), pos2(711.3, 377.9));
        for (ppp, width) in [(1.0, 1500.0), (2.0, 3001.0)] {
            let area = Bounds { min: Vec2::new(-50.0, 20.0), max: Vec2::new(1950.0, 1020.0) };
            // a drawing where each place has its own colour
            let color = |p: Vec2| Color32::from_rgb((p.x / 10.0 + 10.0) as u8, (p.y / 5.0) as u8, 7);
            let cam = Camera { center: Vec2::ZERO, scale: 1.0, viewport: view };
            let mut big = Big::new("x.png".into(), area, width, cam, ppp);
            loop {
                let c = big.camera();
                let (w, h) = big.step();
                let at = |i: usize| {
                    let p = Vec2::new((i % w as usize) as f64 + 0.5, (i / w as usize) as f64 + 0.5) * (1.0 / ppp);
                    color(c.to_world(Pos2::new(view.min.x + p.x as f32, view.min.y + p.y as f32)))
                };
                let pixels = (0..(w * h) as usize).map(at).collect();
                if !big.paste(&ColorImage::new([w as usize, h as usize], pixels)) {
                    break;
                }
            }
            assert!(big.tile >= 12);
            for (x, y, p) in big.image.enumerate_pixels() {
                let w =
                    Vec2::new(area.min.x + (f64::from(x) + 0.5) / big.px, area.max.y - (f64::from(y) + 0.5) / big.px);
                let c = color(w);
                let near = |a: u8, b: u8| a.abs_diff(b) <= 1;
                assert!(near(p[0], c.r()) && near(p[1], c.g()) && p[2] == 7, "{x},{y}");
            }
        }
    }
}
