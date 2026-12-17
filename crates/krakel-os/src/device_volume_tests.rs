use super::*;

#[test]
fn switching_endpoints_saves_old_and_restores_new_volume() {
    let mut memory = DeviceVolumeMemory::new(true, 40);

    let first = memory.on_default_endpoint_changed(Some("endpoint-a"));
    assert_eq!(first.previous, None);
    assert_eq!(first.current.as_deref(), Some("endpoint-a"));
    assert_eq!(first.saved_volume, None);
    assert_eq!(first.restored_volume, Some(40));
    assert_eq!(memory.current_volume(), 40);

    assert_eq!(memory.on_volume_changed(72), 72);
    assert_eq!(memory.remembered_volume("endpoint-a"), Some(72));

    let second = memory.on_default_endpoint_changed(Some("endpoint-b"));
    assert_eq!(second.previous.as_deref(), Some("endpoint-a"));
    assert_eq!(second.current.as_deref(), Some("endpoint-b"));
    assert_eq!(second.saved_volume, Some(72));
    assert_eq!(second.restored_volume, Some(40));
    assert_eq!(memory.current_volume(), 40);

    assert_eq!(memory.on_volume_changed(33), 33);
    let back = memory.on_default_endpoint_changed(Some("endpoint-a"));
    assert_eq!(back.previous.as_deref(), Some("endpoint-b"));
    assert_eq!(back.saved_volume, Some(33));
    assert_eq!(back.restored_volume, Some(72));
    assert_eq!(memory.current_volume(), 72);
    assert_eq!(memory.remembered_volume("endpoint-b"), Some(33));
    assert_eq!(memory.remembered_count(), 2);
}

#[test]
fn unchanged_or_blank_endpoints_are_noops() {
    let mut memory = DeviceVolumeMemory::new(true, 40);
    memory.on_default_endpoint_changed(Some("  endpoint-a  "));
    memory.on_volume_changed(55);

    let same = memory.on_default_endpoint_changed(Some("endpoint-a"));
    assert!(same.is_noop());
    assert_eq!(same.saved_volume, None);
    assert_eq!(same.restored_volume, None);
    assert_eq!(memory.current_volume(), 55);

    let before = memory.clone();
    let blank = memory.on_default_endpoint_changed(Some("   "));
    assert!(blank.is_noop());
    assert_eq!(memory, before);
}

#[test]
fn unknown_endpoint_uses_configured_fallback() {
    let mut memory = DeviceVolumeMemory::new(true, 65);
    let change = memory.on_default_endpoint_changed(Some("brand-new"));
    assert_eq!(change.restored_volume, Some(65));
    assert_eq!(memory.current_volume(), 65);
    assert_eq!(memory.remembered_volume("brand-new"), None);

    assert_eq!(memory.remember("brand-new", 90), Some(90));
    assert_eq!(memory.current_volume(), 90);
    assert_eq!(memory.remembered_volume("brand-new"), Some(90));
}

#[test]
fn disabled_memory_tracks_endpoint_without_saving_or_restoring() {
    let mut memory = DeviceVolumeMemory::new(false, 40);
    let change = memory.on_default_endpoint_changed(Some("endpoint-a"));
    assert_eq!(change.saved_volume, None);
    assert_eq!(change.restored_volume, None);

    memory.on_volume_changed(80);
    let second = memory.on_default_endpoint_changed(Some("endpoint-b"));
    assert_eq!(second.previous.as_deref(), Some("endpoint-a"));
    assert_eq!(second.saved_volume, None);
    assert_eq!(second.restored_volume, None);
    assert_eq!(memory.current_volume(), 80);
    assert_eq!(memory.remembered_volume("endpoint-a"), None);
    assert_eq!(memory.remembered_count(), 0);

    memory.set_enabled(true);
    assert_eq!(memory.remembered_volume("endpoint-b"), Some(80));
}

#[test]
fn volumes_are_clamped_to_0_100() {
    assert_eq!(clamp_volume(0), 0);
    assert_eq!(clamp_volume(100), 100);
    assert_eq!(clamp_volume(150), 100);

    let mut memory = DeviceVolumeMemory::new(true, 250);
    assert_eq!(memory.fallback_volume(), 100);
    assert_eq!(memory.on_volume_changed(160), 100);
    assert_eq!(memory.remember("endpoint", 255), Some(100));
    assert_eq!(memory.remember("   ", 50), None);
    assert_eq!(memory.remembered_count(), 1);
}

#[test]
fn encode_decode_roundtrips_sorted_entries() {
    let mut memory = DeviceVolumeMemory::new(true, 40);
    memory.remember("endpoint-b", 25);
    memory.remember("endpoint-a", 75);

    let encoded = memory.encode();
    assert!(encoded.starts_with(VOLUME_MEMORY_HEADER));
    let mut lines = encoded.lines();
    assert_eq!(lines.next(), Some(VOLUME_MEMORY_HEADER));
    assert_eq!(lines.next(), Some("endpoint-a\t75"));
    assert_eq!(lines.next(), Some("endpoint-b\t25"));

    let decoded = DeviceVolumeMemory::decode(&encoded, true, 40);
    assert_eq!(decoded.remembered_volume("endpoint-a"), Some(75));
    assert_eq!(decoded.remembered_volume("endpoint-b"), Some(25));
    assert_eq!(decoded.current_volume(), 40);
    assert_eq!(decoded.remembered_count(), 2);
}

#[test]
fn decode_skips_malformed_lines_and_clamps() {
    let text = format!(
        "{VOLUME_MEMORY_HEADER}\nendpoint-a\t120\nendpoint-b\tnot-a-number\n\
         malformed\n\t50\n  endpoint-c  \t3\n"
    );
    let decoded = DeviceVolumeMemory::decode(&text, true, 40);
    assert_eq!(decoded.remembered_volume("endpoint-a"), Some(100));
    assert_eq!(decoded.remembered_volume("endpoint-b"), None);
    assert_eq!(decoded.remembered_volume("endpoint-c"), Some(3));
    assert_eq!(decoded.remembered_count(), 2);

    let wrong = DeviceVolumeMemory::decode("other-header\nendpoint-a\t50\n", true, 40);
    assert_eq!(wrong.remembered_count(), 0);
}

#[test]
fn default_is_disabled_with_initial_volume_fallback() {
    let memory = DeviceVolumeMemory::default();
    assert!(!memory.is_enabled());
    assert_eq!(memory.fallback_volume(), DEFAULT_REMEMBERED_VOLUME);
    assert_eq!(memory.current_volume(), 40);
    assert_eq!(memory.active_endpoint(), None);
}
