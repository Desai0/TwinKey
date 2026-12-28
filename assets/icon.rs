// Two independent shift arrows. Rasterize the same mark for the title bar,
// Windows Explorer, the notification area and Finder.
use std::{fs, path::Path};
fn segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (u, v) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * u + (y - a.1) * v) / (u * u + v * v)).clamp(0., 1.);
    (x - a.0 - t * u).hypot(y - a.1 - t * v)
}
fn arrow(x: f32, y: f32) -> f32 {
    segment(x, y, (16., 24.), (47., 24.))
        .min(segment(x, y, (47., 24.), (37., 14.)))
        .min(segment(x, y, (47., 24.), (37., 34.)))
}
fn raster(n: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    let step = 64. / n as f32;
    for row in 0..n {
        for col in 0..n {
            let x = (col as f32 + 0.5) * step;
            let y = (row as f32 + 0.5) * step;
            let corner = ((x - 32.).abs() - 16.)
                .max(0.)
                .hypot(((y - 32.).abs() - 16.).max(0.));
            let coverage = |d: f32| (0.5 + d / step).clamp(0., 1.);
            let alpha = coverage(15. - corner);
            let top = coverage(2.85 - arrow(x, y));
            let bottom = coverage(2.85 - arrow(64. - x, 64. - y));
            let k = (x + y) / 128.;
            let base = [255., 166. - k * 76., 77. - k * 59.];
            for component in base {
                raw.push((component * (1. - top - bottom) + 20. * top + 20. * bottom) as u8);
            }
            raw.push((alpha * 255.) as u8);
        }
    }
    raw
}

pub fn generate(out: &Path) {
    let mut ico = vec![0, 0, 1, 0, 4, 0];
    let mut payload = Vec::new();
    let mut family = Vec::new();
    for (n, id) in [
        (16, b"icp4"),
        (32, b"icp5"),
        (64, b"icp6"),
        (128, b"ic07"),
        (256, b"ic08"),
        (512, b"ic09"),
    ] {
        let raw = raster(n);
        if n == 32 || n == 128 {
            fs::write(out.join(format!("icon{n}.rgba")), &raw).unwrap();
        }
        let mut bytes = Vec::new();
        {
            let mut png = png::Encoder::new(&mut bytes, n, n);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header().unwrap().write_image_data(&raw).unwrap();
        }
        family.extend(id);
        family.extend((bytes.len() as u32 + 8).to_be_bytes());
        family.extend(&bytes);
        if matches!(n, 16 | 32 | 64 | 256) {
            ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
            ico.extend((bytes.len() as u32).to_le_bytes());
            ico.extend((70 + payload.len() as u32).to_le_bytes());
            payload.extend(bytes);
        }
    }
    ico.extend(payload);
    fs::write(out.join("twinkey.ico"), ico).unwrap();
    let mut icns = b"icns".to_vec();
    icns.extend((family.len() as u32 + 8).to_be_bytes());
    icns.extend(family);
    fs::write(out.join("twinkey.icns"), icns).unwrap();
}
