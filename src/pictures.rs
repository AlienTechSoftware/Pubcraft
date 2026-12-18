//! Small pictures of pages, templates and shapes, drawn with the same renderer as the page and
//! kept until what they show changes.

use std::collections::HashMap;

use egui::{ColorImage, Rect, TextureHandle, TextureOptions, Ui, pos2};
use pubcraft_core::model::*;
use pubcraft_core::raster::{self, Target};
use pubcraft_core::render::{RenderOptions, Renderer};
use pubcraft_core::scene::Scene;

#[derive(Default)]
pub struct Pictures {
    kept: HashMap<String, (u64, u32, TextureHandle)>,
}

pub fn image_of(scene: &Scene, t: &Target, max_texture_side: usize) -> Option<ColorImage> {
    let max_side = max_texture_side.min(raster::MAX_SIDE as usize) as f32;
    let [_, _, width, height] = t.region;
    // A large or high-DPI viewport can cover more pixels than one GPU texture holds.
    let scale = t.scale.min(max_side / width.max(height));
    let map = raster::render(scene, &Target { scale, ..*t })?;
    Some(ColorImage::from_rgba_premultiplied([map.width() as usize, map.height() as usize], map.data()))
}

impl Pictures {
    /// Draw `make`'s scene into `r`, as large as fits. `version` changes when it has to be drawn
    /// anew; `wait` puts that off and shows the old one.
    pub fn show(&mut self, ui: &Ui, r: Rect, key: &str, version: u64, wait: bool, paper: bool, make: impl FnOnce() -> Scene) -> Rect {
        let ppp = ui.ctx().pixels_per_point();
        let wide = (r.width() * ppp).round() as u32;
        let fresh = self.kept.get(key).is_some_and(|k| (k.0 == version || wait) && k.1 == wide);
        if !fresh {
            let scene = make();
            let k = (r.width() / scene.size[0]).min(r.height() / scene.size[1]) * ppp;
            let t = Target { paper: paper.then_some([255; 4]), clip_to_page: paper, ..Target::page(&scene, k) };
            if let Some(img) = image_of(&scene, &t, ui.input(|i| i.max_texture_side)) {
                let tex = ui.ctx().load_texture(key, img, TextureOptions::LINEAR);
                self.kept.insert(key.to_owned(), (version, wide, tex));
            }
            if self.kept.len() > 600 {
                self.kept.retain(|k, _| k == key);
            }
        }
        let Some((_, _, tex)) = self.kept.get(key) else { return r };
        let size = tex.size_vec2() / ppp;
        let k = (r.width() / size.x).min(r.height() / size.y).min(1.0);
        let at = Rect::from_center_size(r.center(), size * k);
        ui.painter().image(tex.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        at
    }

    pub fn page(&mut self, ui: &Ui, r: Rect, key: &str, version: u64, wait: bool, doc: &Publication, index: usize) -> Rect {
        self.show(ui, r, key, version, wait, true, || {
            Renderer::new(doc, RenderOptions { record: doc.preview_record(), ..Default::default() }).page(index)
        })
    }

    /// Objects on their own, for galleries.
    pub fn objects(&mut self, ui: &Ui, r: Rect, key: &str, version: u64, make: impl FnOnce() -> Vec<PubObject>) {
        self.show(ui, r, key, version, false, false, || {
            let mut doc = Publication::from_template(TemplateKind::BlankLetter);
            let list = make();
            let ids = doc.paste(&list, [0.0, 0.0]);
            let b = doc.bounds_of(&ids).unwrap_or([0.0, 0.0, 10.0, 10.0]);
            let pad = 2.0;
            doc.move_by(&ids, pad - b[0], pad - b[1]);
            let opts = RenderOptions { on_screen: true, ..Default::default() };
            let nodes = {
                let r = Renderer::new(&doc, opts);
                let all = doc.objects();
                all.iter().enumerate().flat_map(|(i, o)| r.object(o, 0, &all[i + 1..])).collect()
            };
            Scene { size: [b[2] + 2.0 * pad, b[3] + 2.0 * pad], nodes }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_canvas_images_fit_the_texture_limit() {
        let scene = Scene { size: [100.0, 50.0], nodes: Vec::new() };
        let target = Target::page(&scene, 2.0);
        let image = image_of(&scene, &target, 64).unwrap();
        assert_eq!(image.size, [64, 32]);
    }
}
