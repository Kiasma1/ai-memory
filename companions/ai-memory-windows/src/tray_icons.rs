use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HBITMAP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO,
};
use windows_core::BOOL;

use crate::logic::TrayDot;

pub struct StatusIcons {
    pub green: HICON,
    pub amber: HICON,
    pub red: HICON,
}

impl StatusIcons {
    pub fn create() -> windows_core::Result<Self> {
        Ok(Self {
            green: create_dot_icon((34, 197, 94), (21, 128, 61))?,
            amber: create_dot_icon((245, 158, 11), (180, 83, 9))?,
            red: create_dot_icon((239, 68, 68), (185, 28, 28))?,
        })
    }

    pub fn for_dot(&self, dot: TrayDot) -> HICON {
        match dot {
            TrayDot::Green => self.green,
            TrayDot::Amber => self.amber,
            TrayDot::Red => self.red,
        }
    }
}

impl Drop for StatusIcons {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.green);
            let _ = DestroyIcon(self.amber);
            let _ = DestroyIcon(self.red);
        }
    }
}

/// Render a crisp 32x32 anti-aliased RGBA status dot into a native Win32 `HICON`.
fn create_dot_icon(fill: (u8, u8, u8), border: (u8, u8, u8)) -> windows_core::Result<HICON> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    unsafe {
        let mut bits_ptr = std::ptr::null_mut();
        let hbm_color: HBITMAP =
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)?;
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbm_color.into());
            return Err(windows_core::Error::from_thread());
        }

        let pixels =
            std::slice::from_raw_parts_mut(bits_ptr.cast::<u8>(), (SIZE * SIZE * 4) as usize);
        let center = (SIZE as f32 - 1.0) / 2.0;
        let outer_r = 12.5_f32;
        let inner_r = 9.5_f32;

        for y in 0..SIZE {
            for x in 0..SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();
                let idx = ((y * SIZE + x) * 4) as usize;

                // Anti-aliased coverage across the outer circle edge.
                let alpha_f = (outer_r + 0.75 - dist).clamp(0.0, 1.0);
                if alpha_f <= 0.0 {
                    pixels[idx..idx + 4].fill(0);
                    continue;
                }
                // Blend smoothly between inner fill and border ring.
                let border_t = (dist - (inner_r - 0.5)).clamp(0.0, 1.0);
                let r = lerp_u8(fill.0, border.0, border_t);
                let g = lerp_u8(fill.1, border.1, border_t);
                let b = lerp_u8(fill.2, border.2, border_t);
                let a = (alpha_f * 255.0).round() as u8;
                // Win32 ARGB cursor/icon DIB uses premultiplied BGRA bytes.
                pixels[idx] = premul(b, a);
                pixels[idx + 1] = premul(g, a);
                pixels[idx + 2] = premul(r, a);
                pixels[idx + 3] = a;
            }
        }

        let hbm_mask: HBITMAP = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&icon_info);
        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        icon
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

fn premul(c: u8, a: u8) -> u8 {
    ((u16::from(c) * u16::from(a) + 127) / 255) as u8
}
