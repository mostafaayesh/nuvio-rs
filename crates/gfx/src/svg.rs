//! Runtime SVG rasterizer (resvg, pure Rust). Rasterizes a vector icon *asset* to an RGBA mask at
//! a target pixel size; `nuvio_ui::icons` uploads that as a GL texture and tints it per state.
//! White where drawn (author icons in #ffffff), alpha = coverage.
use resvg::{tiny_skia, usvg};

/// Rasterize `svg` to a `w*h` RGBA buffer (row-major, 4 bytes/px, straight alpha), scaled to FIT
/// `w*h` uniformly and centered. `None` on bad args or a parse/alloc failure.
pub fn rasterize(svg: &str, w: i32, h: i32) -> Option<Vec<u8>> {
    if svg.is_empty() || w <= 0 || h <= 0 {
        return None;
    }
    let tree =
        usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let (sw, sh) = (size.width(), size.height());
    if sw <= 0.0 || sh <= 0.0 {
        return None;
    }
    let (fw, fh) = (w as f32, h as f32);
    let scale = (fw / sw).min(fh / sh);
    let tx = (fw - sw * scale) * 0.5;
    let ty = (fh - sh * scale) * 0.5;
    let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(
        pixmap
            .pixels()
            .iter()
            .flat_map(|px| {
                let c = px.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    )
}
