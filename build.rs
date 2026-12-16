use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let sizes: &[u32] = &[16, 32, 48, 64, 128];
    let dibs: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, render_icon_dib(s))).collect();

    // 1. Save standalone multi-resolution assets/app.ico in workspace
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    let assets_dir = manifest_dir.join("assets");
    let _ = fs::create_dir_all(&assets_dir);
    let ico_bytes = build_ico_file(&dibs);
    let _ = fs::write(assets_dir.join("app.ico"), &ico_bytes);

    // 2. Write Win32 binary .res file (RT_ICON + RT_GROUP_ICON ID 1) and link into binary target
    //    (Does not include RT_MANIFEST because gpui already embeds the DPI/CommonControls manifest)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Ok(out_dir) = env::var("OUT_DIR")
    {
        let res_path = Path::new(&out_dir).join("win_install_optimizer_icon.res");
        let res_bytes = build_win32_res_file(&dibs);
        if fs::write(&res_path, res_bytes).is_ok() {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
    }
}

/// Renders a minimalist cyber-obsidian squircle with a crisp electric-cyan/emerald glowing border
/// and geometric lightning bolt emblem using 4x4 MSAA supersampling, returning a Win32 32-bpp DIB
/// (BITMAPINFOHEADER + bottom-up BGRA XOR mask + 1-bpp AND mask).
fn render_icon_dib(size: u32) -> Vec<u8> {
    let mut bgra_top_down = vec![0u8; (size * size * 4) as usize];

    for py in 0..size {
        for px in 0..size {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut a_acc = 0.0f32;

            // 4x4 supersampling for razor-sharp vector anti-aliasing at all sizes (16px..128px)
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = ((px as f32) + (sx as f32 + 0.5) * 0.25) / (size as f32);
                    let v = ((py as f32) + (sy as f32 + 0.5) * 0.25) / (size as f32);
                    let (r, g, b, a) = sample_minimalist_icon(u, v);
                    r_acc += r * a;
                    g_acc += g * a;
                    b_acc += b * a;
                    a_acc += a;
                }
            }

            let alpha = (a_acc / 16.0).clamp(0.0, 1.0);
            let (r, g, b) = if a_acc > 1e-4 {
                (
                    (r_acc / a_acc).clamp(0.0, 1.0),
                    (g_acc / a_acc).clamp(0.0, 1.0),
                    (b_acc / a_acc).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };

            let idx = ((py * size + px) * 4) as usize;
            bgra_top_down[idx] = (b * 255.0 + 0.5) as u8;
            bgra_top_down[idx + 1] = (g * 255.0 + 0.5) as u8;
            bgra_top_down[idx + 2] = (r * 255.0 + 0.5) as u8;
            bgra_top_down[idx + 3] = (alpha * 255.0 + 0.5) as u8;
        }
    }

    // Build BITMAPINFOHEADER (40 bytes), height = size * 2 (XOR + AND masks)
    let and_row_bytes = size.div_ceil(32) * 4;
    let xor_size = size * size * 4;
    let and_size = and_row_bytes * size;
    let mut dib = Vec::with_capacity((40 + xor_size + and_size) as usize);

    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(xor_size + and_size).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // Write bottom-up BGRA XOR pixels
    for row in (0..size).rev() {
        let start = (row * size * 4) as usize;
        let end = start + (size * 4) as usize;
        dib.extend_from_slice(&bgra_top_down[start..end]);
    }

    // Write bottom-up 1-bpp AND mask (1 = transparent when alpha == 0)
    for row in (0..size).rev() {
        let mut mask_row = vec![0u8; and_row_bytes as usize];
        for col in 0..size {
            let alpha = bgra_top_down[((row * size + col) * 4 + 3) as usize];
            if alpha < 8 {
                mask_row[(col / 8) as usize] |= 0x80 >> (col % 8);
            }
        }
        dib.extend_from_slice(&mask_row);
    }

    dib
}

/// Evaluates normalized `(u, v)` in `[0, 1] x [0, 1]` for our minimalist vector emblem.
fn sample_minimalist_icon(u: f32, v: f32) -> (f32, f32, f32, f32) {
    // Rounded squircle SDF centered at (0.5, 0.5)
    let cx = u - 0.5;
    let cy = v - 0.5;
    let half = 0.44;
    let radius = 0.20;
    let qx = cx.abs() - (half - radius);
    let qy = cy.abs() - (half - radius);
    let outside = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - radius;

    if outside > 0.008 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    // Deep obsidian background gradient (#09101F -> #101D36)
    let t_diag = ((u * 0.65) + (v * 0.35)).clamp(0.0, 1.0);
    let mut r = lerp(0.036, 0.068, t_diag);
    let mut g = lerp(0.062, 0.118, t_diag);
    let mut b = lerp(0.125, 0.215, t_diag);

    // Subtle radial cyan-emerald core glow behind the bolt
    let dist_center = (cx * cx + cy * cy).sqrt();
    let glow = (1.0 - (dist_center / 0.42)).clamp(0.0, 1.0).powi(2);
    r += 0.03 * glow;
    g += 0.19 * glow;
    b += 0.28 * glow;

    // Electric cyan (#0EA5E9) -> emerald (#10B981) crisp inner rim border
    let border_dist = (outside + 0.030).abs();
    if outside <= 0.0 && outside >= -0.055 {
        let rim = (1.0 - (border_dist / 0.028)).clamp(0.0, 1.0);
        let br = lerp(0.055, 0.063, v);
        let bg = lerp(0.647, 0.725, v);
        let bb = lerp(0.914, 0.506, v);
        r = lerp(r, br, rim * 0.92);
        g = lerp(g, bg, rim * 0.92);
        b = lerp(b, bb, rim * 0.92);
    }

    // Minimalist geometric lightning bolt polygon (two crisp triangles forming the iconic bolt):
    // Upper triangle: Top(0.56, 0.19) -> MidLeft(0.30, 0.54) -> MidCenter(0.51, 0.54)
    // Lower triangle: Bottom(0.44, 0.81) -> MidRight(0.70, 0.46) -> MidCenter2(0.49, 0.46)
    let in_upper = point_in_triangle(u, v, (0.57, 0.18), (0.29, 0.545), (0.525, 0.545));
    let in_lower = point_in_triangle(u, v, (0.43, 0.82), (0.71, 0.455), (0.475, 0.455));

    if in_upper || in_lower {
        // Crisp bright white-cyan -> emerald-mint bolt gradient
        let bt = ((v - 0.18) / 0.64).clamp(0.0, 1.0);
        r = lerp(0.96, 0.32, bt * 0.45);
        g = lerp(0.99, 0.96, bt);
        b = lerp(1.00, 0.84, bt);
    }

    let alpha = if outside > 0.0 {
        (1.0 - (outside / 0.008)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    (r, g, b, alpha)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn point_in_triangle(
    px: f32,
    py: f32,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
) -> bool {
    let sign = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| -> f32 {
        (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1)
    };
    let d1 = sign((px, py), a, b);
    let d2 = sign((px, py), b, c);
    let d3 = sign((px, py), c, a);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

fn build_ico_file(dibs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let count = dibs.len() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // Type = 1 (ICON)
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (dibs.len() as u32) * 16;
    for (sz, data) in dibs {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim); // bWidth
        out.push(dim); // bHeight
        out.push(0); // bColorCount
        out.push(0); // bReserved
        out.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // dwBytesInRes
        out.extend_from_slice(&offset.to_le_bytes()); // dwImageOffset
        offset += data.len() as u32;
    }

    for (_, data) in dibs {
        out.extend_from_slice(data);
    }
    out
}

/// Builds a standard 32-bit Win32 `.res` file containing `RT_ICON` entries (IDs 1..=N)
/// and `RT_GROUP_ICON` entry (ID 1).
fn build_win32_res_file(dibs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut res = Vec::new();

    // Standard 32-byte empty Win32 .res file magic header
    append_res_record(&mut res, 0, 0, 0x0000, &[]);

    // Individual RT_ICON (type = 3) records, IDs 1..=N
    for (i, (_, dib)) in dibs.iter().enumerate() {
        let icon_id = (i + 1) as u16;
        append_res_record(&mut res, 3, icon_id, 0x1010, dib);
    }

    // RT_GROUP_ICON (type = 14), ID = 1 (primary executable icon)
    let mut grp = Vec::with_capacity(6 + dibs.len() * 14);
    grp.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    grp.extend_from_slice(&1u16.to_le_bytes()); // idType = 1
    grp.extend_from_slice(&(dibs.len() as u16).to_le_bytes()); // idCount
    for (i, (sz, dib)) in dibs.iter().enumerate() {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        let icon_id = (i + 1) as u16;
        grp.push(dim); // bWidth
        grp.push(dim); // bHeight
        grp.push(0); // bColorCount
        grp.push(0); // bReserved
        grp.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        grp.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        grp.extend_from_slice(&(dib.len() as u32).to_le_bytes()); // dwBytesInRes
        grp.extend_from_slice(&icon_id.to_le_bytes()); // nID (u16 in GRPICONDIRENTRY!)
    }
    append_res_record(&mut res, 14, 1, 0x1030, &grp);

    res
}

fn append_res_record(out: &mut Vec<u8>, res_type: u16, res_id: u16, mem_flags: u16, data: &[u8]) {
    let header_size = 32u32;
    let data_size = data.len() as u32;
    let lang_id: u16 = if res_type == 0 { 0 } else { 0x0409 };

    out.extend_from_slice(&data_size.to_le_bytes()); // DataSize
    out.extend_from_slice(&header_size.to_le_bytes()); // HeaderSize
    // Ordinal Type: 0xFFFF followed by u16 type
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    // Ordinal Name: 0xFFFF followed by u16 id
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&mem_flags.to_le_bytes()); // MemoryFlags
    out.extend_from_slice(&lang_id.to_le_bytes()); // LanguageId
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics

    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}
