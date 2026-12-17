use serde::{Deserialize, Serialize};

/// Descriptor for a built-in or user-supplied Krakel skin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinManifest {
    pub id: String,
    pub name: String,
    pub is_builtin: bool,
}

impl SkinManifest {
    pub fn builtin(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            is_builtin: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_manifest_is_marked_builtin() {
        let skin = SkinManifest::builtin("olive_poly", "Scuffed Olive Polycarbonate");
        assert!(skin.is_builtin);
        assert_eq!(skin.id, "olive_poly");
    }

    #[test]
    fn manifest_roundtrips_json_and_defaults() {
        let skin = SkinManifest::builtin("aquatic_oel", "Frosted Aquatic OEL");
        let back: SkinManifest =
            serde_json::from_str(&serde_json::to_string(&skin).unwrap()).unwrap();
        assert_eq!(back, skin);

        let partial: SkinManifest = serde_json::from_str(r#"{"id":"custom"}"#).unwrap();
        assert_eq!(partial.id, "custom");
        assert!(!partial.is_builtin);
        assert!(partial.name.is_empty());
    }
}
