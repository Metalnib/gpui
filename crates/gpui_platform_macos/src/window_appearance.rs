use gpui::WindowAppearance;
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAccessibilityHighContrastAqua,
    NSAppearanceNameAccessibilityHighContrastDarkAqua,
    NSAppearanceNameAccessibilityHighContrastVibrantDark,
    NSAppearanceNameAccessibilityHighContrastVibrantLight, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, NSAppearanceNameVibrantDark, NSAppearanceNameVibrantLight,
};
use objc2_foundation::NSString;

pub(crate) fn window_appearance_from_native(appearance: Option<&NSAppearance>) -> WindowAppearance {
    let Some(appearance) = appearance else {
        return WindowAppearance::Light;
    };
    let name = appearance.name();
    appearance_from_name(&name).unwrap_or_else(|| {
        log::warn!("unknown appearance: {name}");
        WindowAppearance::Light
    })
}

/// Increase Contrast swaps in the high-contrast names; each keeps its light or dark side. Names are
/// compared by value: AppKit hands back copies, which a pointer comparison would never match.
fn appearance_from_name(name: &NSString) -> Option<WindowAppearance> {
    let is = |other: &NSString| name.isEqualToString(other);
    // SAFETY: AppKit's appearance-name constants are valid for the life of the process.
    unsafe {
        if is(NSAppearanceNameVibrantLight)
            || is(NSAppearanceNameAccessibilityHighContrastVibrantLight)
        {
            Some(WindowAppearance::VibrantLight)
        } else if is(NSAppearanceNameVibrantDark)
            || is(NSAppearanceNameAccessibilityHighContrastVibrantDark)
        {
            Some(WindowAppearance::VibrantDark)
        } else if is(NSAppearanceNameAqua) || is(NSAppearanceNameAccessibilityHighContrastAqua) {
            Some(WindowAppearance::Light)
        } else if is(NSAppearanceNameDarkAqua)
            || is(NSAppearanceNameAccessibilityHighContrastDarkAqua)
        {
            Some(WindowAppearance::Dark)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_maps_by_value_and_high_contrast_keeps_its_side() {
        // SAFETY: AppKit's appearance-name constants are valid for the life of the process.
        let names = unsafe {
            [
                (NSAppearanceNameAqua, WindowAppearance::Light),
                (NSAppearanceNameDarkAqua, WindowAppearance::Dark),
                (NSAppearanceNameVibrantLight, WindowAppearance::VibrantLight),
                (NSAppearanceNameVibrantDark, WindowAppearance::VibrantDark),
                (
                    NSAppearanceNameAccessibilityHighContrastAqua,
                    WindowAppearance::Light,
                ),
                (
                    NSAppearanceNameAccessibilityHighContrastDarkAqua,
                    WindowAppearance::Dark,
                ),
                (
                    NSAppearanceNameAccessibilityHighContrastVibrantLight,
                    WindowAppearance::VibrantLight,
                ),
                (
                    NSAppearanceNameAccessibilityHighContrastVibrantDark,
                    WindowAppearance::VibrantDark,
                ),
            ]
        };
        for (constant, expected) in names {
            // A copy, so only a comparison by value can match it.
            let copy = NSString::from_str(&constant.to_string());
            assert_eq!(appearance_from_name(&copy), Some(expected), "{constant}");
        }
        assert_eq!(appearance_from_name(&NSString::from_str("Unknown")), None);
    }
}
