//! Iced `tiny-skia` disposable UI skeleton (window + faceplates land in Milestone 2).

use krakel_model::FaceplateId;

pub const RENDERER: &str = "iced tiny-skia software renderer";
pub const VRAM_MEGABYTES: u32 = 0;
pub const BRAND_STAMP: &str = "KRAKEL";

/// Asset directory for the active faceplate; no runtime blur is permitted.
pub fn faceplate_asset_dir(faceplate: FaceplateId) -> &'static str {
    faceplate.asset_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faceplate_paths_match_asset_tree() {
        assert_eq!(
            faceplate_asset_dir(FaceplateId::OlivePoly),
            "assets/faceplates/olive_poly"
        );
        assert_eq!(
            faceplate_asset_dir(FaceplateId::AquaticOel),
            "assets/faceplates/aquatic_oel"
        );
        assert_eq!(VRAM_MEGABYTES, 0);
        assert_eq!(BRAND_STAMP, "KRAKEL");
    }
}
