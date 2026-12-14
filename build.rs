use image::imageops::FilterType;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for variant in 1..=2 {
        let path = format!("assets/branding/iconvariant{variant}.png");
        println!("cargo:rerun-if-changed={path}");
        let image = image::open(path)?.into_rgba8();
        // Keep the glow while removing the transparent margins.
        let mut min = (image.width(), image.height());
        let mut max = (0, 0);
        for (x, y, pixel) in image.enumerate_pixels() {
            if pixel[3] > 32 {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
        let side = (max.0 - min.0 + 1)
            .max(max.1 - min.1 + 1)
            .min(image.width())
            .min(image.height());
        let x = ((max.0 + min.0).saturating_sub(side) / 2).min(image.width() - side);
        let y = ((max.1 + min.1).saturating_sub(side) / 2).min(image.height() - side);
        let crop = image::imageops::crop_imm(&image, x, y, side, side).to_image();
        let icon = image::imageops::resize(&crop, 128, 128, FilterType::Lanczos3);
        fs::write(dir.join(format!("icon{variant}.rgba")), icon.as_raw())?;
        if variant == 1 && env::var("CARGO_CFG_TARGET_OS")? == "windows" {
            let ico = dir.join("oxide.ico");
            icon.save(&ico)?;
            winresource::WindowsResource::new()
                .set_icon(ico.to_str().ok_or("icon path")?)
                .compile()?;
        }
    }
    Ok(())
}
