pub fn relative_luminance(hex: u32) -> f32 {
    let r = linearize(((hex >> 16) & 0xff) as f32 / 255.0);
    let g = linearize(((hex >> 8) & 0xff) as f32 / 255.0);
    let b = linearize((hex & 0xff) as f32 / 255.0);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast_ratio(fg: u32, bg: u32) -> f32 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn is_light_surface(bg: u32) -> bool {
    relative_luminance(bg) > 0.40
}

pub fn ensure_min_contrast(fg: u32, bg_a: u32, bg_b: u32, target: f32) -> u32 {
    if min_contrast(fg, bg_a, bg_b) >= target {
        return fg;
    }
    let pole = if is_light_surface(bg_a) {
        0x000000
    } else {
        0xffffff
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut best = pole;
    for _ in 0..14 {
        let mid = (lo + hi) * 0.5;
        let candidate = blend_hex(fg, pole, mid);
        if min_contrast(candidate, bg_a, bg_b) >= target {
            best = candidate;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    best
}

pub fn blend_hex(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ar = ((a >> 16) & 0xff) as f32;
    let ag = ((a >> 8) & 0xff) as f32;
    let ab = (a & 0xff) as f32;
    let br = ((b >> 16) & 0xff) as f32;
    let bg = ((b >> 8) & 0xff) as f32;
    let bb = (b & 0xff) as f32;
    let r = (ar + (br - ar) * t).round().clamp(0.0, 255.0) as u32;
    let g = (ag + (bg - ag) * t).round().clamp(0.0, 255.0) as u32;
    let b_ch = (ab + (bb - ab) * t).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | b_ch
}

fn min_contrast(fg: u32, bg_a: u32, bg_b: u32) -> f32 {
    contrast_ratio(fg, bg_a).min(contrast_ratio(fg, bg_b))
}

fn linearize(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Hsla, rgb};

    use super::*;
    use crate::theme::ThemeTokens;
    use crate::theme_presets::{all_theme_presets, find_theme_preset};

    #[test]
    fn nord_dim_and_error_meet_wcag_aa_on_window_and_overlay() {
        let nord = find_theme_preset("nord");
        let dim = ensure_min_contrast(nord.text_dim, nord.bg_window, nord.bg_overlay, 4.5);
        let err = ensure_min_contrast(nord.ansi[1], nord.bg_window, nord.bg_overlay, 4.5);
        assert!(contrast_ratio(dim, nord.bg_window) >= 4.5);
        assert!(contrast_ratio(dim, nord.bg_overlay) >= 4.5);
        assert!(contrast_ratio(err, nord.bg_window) >= 4.5);
        assert!(contrast_ratio(err, nord.bg_overlay) >= 4.5);
    }

    #[test]
    fn all_presets_preserve_ansi_and_meet_ui_contrast_floor() {
        for preset in all_theme_presets() {
            let tokens = ThemeTokens::from_preset(preset);
            for (idx, &hex) in preset.ansi.iter().enumerate() {
                let expected: Hsla = rgb(hex).into();
                assert_eq!(tokens.ansi[idx], expected, "ANSI mutated for {}", preset.id);
            }
            let dim =
                ensure_min_contrast(preset.text_dim, preset.bg_window, preset.bg_overlay, 4.5);
            let err = ensure_min_contrast(preset.ansi[1], preset.bg_window, preset.bg_overlay, 4.5);
            assert!(
                contrast_ratio(dim, preset.bg_window) >= 4.5,
                "dim contrast failed for {}",
                preset.id
            );
            assert!(
                contrast_ratio(err, preset.bg_window) >= 4.5,
                "error contrast failed for {}",
                preset.id
            );
        }
    }

    #[test]
    fn ui_scale_clamps_rem_size_and_effective_viewport_width() {
        use crate::theme::{
            can_toggle_rail_for_viewport, effective_viewport_width, rem_size_for_scale,
        };
        assert_eq!(f32::from(rem_size_for_scale(100)), 16.0);
        assert_eq!(f32::from(rem_size_for_scale(50)), 12.8);
        assert_eq!(f32::from(rem_size_for_scale(200)), 24.0);
        assert!((effective_viewport_width(1600.0, 100) - 1600.0).abs() < 0.01);
        assert!((effective_viewport_width(1500.0, 150) - 1000.0).abs() < 0.01);
        assert!(!can_toggle_rail_for_viewport(1440.0, 125));
        assert!(can_toggle_rail_for_viewport(1440.0, 100));
        assert!(can_toggle_rail_for_viewport(1100.0, 80));
        assert!(!can_toggle_rail_for_viewport(1100.0, 100));
    }
}
