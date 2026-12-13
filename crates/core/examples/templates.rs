//! Draws every template into a folder, for looking them over:
//! `cargo run -p pubcraft-core --example templates -- <folder> [dpi]`
use pubcraft_core::model::{Publication, TemplateKind};
use pubcraft_core::{raster, render};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().ok_or("give a folder")?);
    let dpi = args.next().map_or(Ok(72.0), |d| d.parse())?;
    std::fs::create_dir_all(&dir)?;
    for kind in TemplateKind::ALL {
        let doc = Publication::from_template(kind);
        let r = render::Renderer::new(&doc, render::RenderOptions::default());
        for p in 0..doc.pages.len() {
            if let Some(img) = raster::to_image(&r.page(p), dpi, Some([255; 4])) {
                img.save(dir.join(format!("{kind:?}-{}.png", p + 1)))?;
            }
        }
    }
    Ok(())
}
