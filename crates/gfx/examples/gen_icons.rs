//! Generates `assets/icons/png/*.png` (224 px LA8 alpha masks) from the SVG sources.
//! Run from the repo root: `cargo run -p nuvio_gfx --features svg-raster --example gen_icons`.
use std::fs;
use std::path::Path;

fn main() {
    let root = Path::new("assets/icons");
    let out = root.join("png");
    fs::create_dir_all(&out).unwrap();
    let mut count = 0;
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("svg") {
            continue;
        }
        let svg = fs::read_to_string(&path).unwrap();
        let rgba = nuvio_gfx::svg::rasterize(&svg, 224, 224).expect("rasterize");
        let name = path.file_stem().unwrap().to_str().unwrap();
        let dest = out.join(format!("{name}.png"));
        // Luminance = 255 (white mask), alpha = coverage: smaller PNG, same decoded RGBA.
        let mut la = Vec::with_capacity(224 * 224 * 2);
        for px in rgba.as_chunks::<4>().0 {
            la.push(255);
            la.push(px[3]);
        }
        image::save_buffer(&dest, &la, 224, 224, image::ColorType::La8).unwrap();
        count += 1;
    }
    println!("wrote {count} icon PNGs");
}
