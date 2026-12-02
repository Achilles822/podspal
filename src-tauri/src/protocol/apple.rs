use crate::models::{BatteryReading, HeadphoneCategory, ParsedApplePacket};

/// Apple Bluetooth SIG Company Identifier.
pub const APPLE_COMPANY_ID: u16 = 0x004C;
/// Apple Continuity Proximity Pairing message type.
pub const PROXIMITY_PAIRING_TYPE: u8 = 0x07;
/// Expected remaining payload length byte for Proximity Pairing advertisements.
pub const PROXIMITY_PAIRING_LENGTH: u8 = 0x19;
/// Minimum raw manufacturer payload length (type + length + 25 bytes).
pub const MIN_PAYLOAD_LEN: usize = 27;

#[derive(Debug, Clone, Copy)]
struct ModelDescriptor {
    name: &'static str,
    category: HeadphoneCategory,
    is_single_unit: bool,
    default_accent: &'static str,
}

fn lookup_model(model_id: u16) -> ModelDescriptor {
    match model_id {
        0x0220 => ModelDescriptor {
            name: "AirPods (1st gen)",
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
        0x0F20 => ModelDescriptor {
            name: "AirPods (2nd gen)",
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
        0x1320 => ModelDescriptor {
            name: "AirPods (3rd gen)",
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            default_accent: "#64D2FF",
        },
        0x1920 => ModelDescriptor {
            name: "AirPods 4",
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            default_accent: "#64D2FF",
        },
        0x1B20 => ModelDescriptor {
            name: "AirPods 4 (ANC)",
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            default_accent: "#5E9EFF",
        },
        0x0E20 => ModelDescriptor {
            name: "AirPods Pro",
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
        0x1420 => ModelDescriptor {
            name: "AirPods Pro 2",
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
        0x2420 => ModelDescriptor {
            name: "AirPods Pro 2 (USB-C)",
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
        0x2720 => ModelDescriptor {
            name: "AirPods Pro 3",
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            default_accent: "#5E9EFF",
        },
        0x0A20 => ModelDescriptor {
            name: "AirPods Max",
            category: HeadphoneCategory::AirPodsMax,
            is_single_unit: true,
            default_accent: "#7AA7FF",
        },
        0x1F20 => ModelDescriptor {
            name: "AirPods Max (USB-C)",
            category: HeadphoneCategory::AirPodsMax,
            is_single_unit: true,
            default_accent: "#9B8CFF",
        },
        0x1220 => ModelDescriptor {
            name: "Beats Fit Pro",
            category: HeadphoneCategory::BeatsBuds,
            is_single_unit: false,
            default_accent: "#FF6B8B",
        },
        0x1120 => ModelDescriptor {
            name: "Beats Studio Buds",
            category: HeadphoneCategory::BeatsBuds,
            is_single_unit: false,
            default_accent: "#FF5E7E",
        },
        0x1620 => ModelDescriptor {
            name: "Beats Studio Buds +",
            category: HeadphoneCategory::BeatsBuds,
            is_single_unit: false,
            default_accent: "#C5B4FF",
        },
        0x0B20 => ModelDescriptor {
            name: "Powerbeats Pro",
            category: HeadphoneCategory::BeatsBuds,
            is_single_unit: false,
            default_accent: "#FF8A65",
        },
        0x1020 => ModelDescriptor {
            name: "Beats Flex",
            category: HeadphoneCategory::BeatsOverEar,
            is_single_unit: true,
            default_accent: "#FFCC66",
        },
        0x1720 => ModelDescriptor {
            name: "Beats Studio Pro",
            category: HeadphoneCategory::BeatsOverEar,
            is_single_unit: true,
            default_accent: "#C8A27A",
        },
        _ => ModelDescriptor {
            name: "Apple Audio Device",
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            default_accent: "#5AC8FA",
        },
    }
}

fn color_accent_override(color_code: u8, default_accent: &'static str) -> &'static str {
    match color_code {
        0x01 => "#8E8E93", // Black / Midnight
        0x02 => "#FF5A6E", // Red
        0x03 => "#4B9EFF", // Blue
        0x04 => "#FF85B3", // Pink
        0x0F => "#66D19E", // Green
        0x10 => "#A78BFA", // Purple
        _ => default_accent,
    }
}

fn decode_nibble(nibble: u8) -> Option<u8> {
    let val = nibble & 0x0F;
    if val <= 10 {
        Some(val * 10)
    } else {
        None
    }
}

/// Parses an Apple manufacturer-specific BLE advertisement payload (Company ID `0x004C`).
///
/// Returns `None` if the payload is not a valid Apple Proximity Pairing (`0x07 0x19`) packet.
pub fn parse_proximity_pairing(payload: &[u8]) -> Option<ParsedApplePacket> {
    if payload.len() < MIN_PAYLOAD_LEN {
        return None;
    }
    if payload[0] != PROXIMITY_PAIRING_TYPE || payload[1] != PROXIMITY_PAIRING_LENGTH {
        return None;
    }

    let model_id = u16::from_be_bytes([payload[3], payload[4]]);
    let descriptor = lookup_model(model_id);

    // Byte 5 bit 5 (0x20): 1 => Left is primary (lower nibble), 0 => Right is primary (flipped).
    let left_is_primary = (payload[5] & 0x20) != 0;

    // Byte 6: lower nibble = primary bud battery, upper nibble = secondary bud battery.
    let primary_level = decode_nibble(payload[6] & 0x0F);
    let secondary_level = decode_nibble((payload[6] >> 4) & 0x0F);

    // Byte 7: lower nibble = case battery; upper nibble bits 0/1/2 = primary/secondary/case charging.
    let case_level = decode_nibble(payload[7] & 0x0F);
    let charge_flags = (payload[7] >> 4) & 0x0F;
    let primary_charging = (charge_flags & 0x01) != 0;
    let secondary_charging = (charge_flags & 0x02) != 0;
    let case_charging = (charge_flags & 0x04) != 0;

    let (left, right, case) = if descriptor.is_single_unit {
        // Single-unit headsets (e.g. AirPods Max) report total battery in the primary nibble.
        let single_level = primary_level.or(secondary_level);
        let single_charging = primary_charging || secondary_charging;
        (
            BatteryReading {
                level: single_level,
                charging: single_charging,
            },
            BatteryReading::UNAVAILABLE,
            BatteryReading::UNAVAILABLE,
        )
    } else if left_is_primary {
        (
            BatteryReading {
                level: primary_level,
                charging: primary_charging,
            },
            BatteryReading {
                level: secondary_level,
                charging: secondary_charging,
            },
            BatteryReading {
                level: case_level,
                charging: case_charging,
            },
        )
    } else {
        (
            BatteryReading {
                level: secondary_level,
                charging: secondary_charging,
            },
            BatteryReading {
                level: primary_level,
                charging: primary_charging,
            },
            BatteryReading {
                level: case_level,
                charging: case_charging,
            },
        )
    };

    // Byte 8: bit 3 (0x08) == 0 means lid open; bits 0..2 are rolling lid-open counter.
    let lid_byte = payload[8];
    let lid_open = if descriptor.is_single_unit {
        true
    } else {
        (lid_byte & 0x08) == 0
    };
    let lid_counter = lid_byte & 0x07;

    let color_code = payload[9];
    let accent_hex = color_accent_override(color_code, descriptor.default_accent).to_string();

    Some(ParsedApplePacket {
        model_id,
        model_name: descriptor.name.to_string(),
        category: descriptor.category,
        is_single_unit: descriptor.is_single_unit,
        left,
        right,
        case,
        lid_open,
        lid_counter,
        color_code,
        accent_hex,
    })
}

/// Builds a synthetic valid Apple Proximity Pairing payload for demo mode and unit tests.
pub fn build_demo_packet(model_key: &str) -> ParsedApplePacket {
    match model_key {
        "airpods-4" => ParsedApplePacket {
            model_id: 0x1B20,
            model_name: "AirPods 4 (ANC)".into(),
            category: HeadphoneCategory::AirPods,
            is_single_unit: false,
            left: BatteryReading {
                level: Some(100),
                charging: false,
            },
            right: BatteryReading {
                level: Some(90),
                charging: false,
            },
            case: BatteryReading {
                level: Some(70),
                charging: true,
            },
            lid_open: true,
            lid_counter: 2,
            color_code: 0x00,
            accent_hex: "#5E9EFF".into(),
        },
        "airpods-max" => ParsedApplePacket {
            model_id: 0x1F20,
            model_name: "AirPods Max (USB-C)".into(),
            category: HeadphoneCategory::AirPodsMax,
            is_single_unit: true,
            left: BatteryReading {
                level: Some(80),
                charging: false,
            },
            right: BatteryReading::UNAVAILABLE,
            case: BatteryReading::UNAVAILABLE,
            lid_open: true,
            lid_counter: 1,
            color_code: 0x10,
            accent_hex: "#A78BFA".into(),
        },
        "beats-fit-pro" => ParsedApplePacket {
            model_id: 0x1220,
            model_name: "Beats Fit Pro".into(),
            category: HeadphoneCategory::BeatsBuds,
            is_single_unit: false,
            left: BatteryReading {
                level: Some(20),
                charging: false,
            },
            right: BatteryReading {
                level: Some(80),
                charging: true,
            },
            case: BatteryReading {
                level: Some(60),
                charging: false,
            },
            lid_open: true,
            lid_counter: 4,
            color_code: 0x04,
            accent_hex: "#FF85B3".into(),
        },
        _ => ParsedApplePacket {
            model_id: 0x2420,
            model_name: "AirPods Pro 2 (USB-C)".into(),
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            left: BatteryReading {
                level: Some(90),
                charging: true,
            },
            right: BatteryReading {
                level: Some(90),
                charging: true,
            },
            case: BatteryReading {
                level: Some(80),
                charging: false,
            },
            lid_open: true,
            lid_counter: 3,
            color_code: 0x00,
            accent_hex: "#5AC8FA".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_raw_packet(
        model_id: u16,
        status: u8,
        buds_byte: u8,
        case_and_charge: u8,
        lid_byte: u8,
        color: u8,
    ) -> [u8; 27] {
        let mut p = [0u8; 27];
        p[0] = 0x07;
        p[1] = 0x19;
        p[2] = 0x01;
        let [hi, lo] = model_id.to_be_bytes();
        p[3] = hi;
        p[4] = lo;
        p[5] = status;
        p[6] = buds_byte;
        p[7] = case_and_charge;
        p[8] = lid_byte;
        p[9] = color;
        p
    }

    #[test]
    fn parses_airpods_pro_2_left_primary_open_lid() {
        // Left is primary (bit 5 = 1 => 0x20)
        // Primary(L) = 9 (90%), Secondary(R) = 8 (80%) => buds_byte = 0x89
        // Case = 7 (70%), primary(L) charging (0x10) + case charging (0x40) => 0x57
        // Lid open (bit 3 = 0), counter = 5 => 0x05
        let raw = make_raw_packet(0x2420, 0x20, 0x89, 0x57, 0x05, 0x00);
        let parsed = parse_proximity_pairing(&raw).expect("valid AirPods Pro 2 packet");

        assert_eq!(parsed.model_id, 0x2420);
        assert_eq!(parsed.model_name, "AirPods Pro 2 (USB-C)");
        assert_eq!(parsed.category, HeadphoneCategory::AirPodsPro);
        assert!(!parsed.is_single_unit);
        assert_eq!(parsed.left, BatteryReading { level: Some(90), charging: true });
        assert_eq!(parsed.right, BatteryReading { level: Some(80), charging: false });
        assert_eq!(parsed.case, BatteryReading { level: Some(70), charging: true });
        assert!(parsed.lid_open);
        assert_eq!(parsed.lid_counter, 5);
    }

    #[test]
    fn parses_flipped_right_primary_orientation_correctly() {
        // Right is primary (bit 5 = 0 => 0x00)
        // Primary(R) = 10 (0xA => 100%), Secondary(L) = 6 (60%) => buds_byte = 0x6A
        // Primary(R) charging (0x10), Secondary(L) not charging, Case = 4 (40%) => 0x14
        // Lid closed (bit 3 = 1 => 0x08), counter = 2 => 0x0A
        let raw = make_raw_packet(0x1420, 0x00, 0x6A, 0x14, 0x0A, 0x00);
        let parsed = parse_proximity_pairing(&raw).expect("valid flipped packet");

        assert_eq!(parsed.left, BatteryReading { level: Some(60), charging: false });
        assert_eq!(parsed.right, BatteryReading { level: Some(100), charging: true });
        assert_eq!(parsed.case, BatteryReading { level: Some(40), charging: false });
        assert!(!parsed.lid_open);
        assert_eq!(parsed.lid_counter, 2);
    }

    #[test]
    fn decodes_unavailable_nibbles_as_none() {
        // Primary(L) = 0xF (disconnected), Secondary(R) = 5 (50%), Case = 0xF
        let raw = make_raw_packet(0x1320, 0x20, 0x5F, 0x2F, 0x01, 0x00);
        let parsed = parse_proximity_pairing(&raw).expect("valid partial packet");

        assert_eq!(parsed.left.level, None);
        assert_eq!(parsed.right.level, Some(50));
        assert!(parsed.right.charging);
        assert_eq!(parsed.case.level, None);
    }

    #[test]
    fn parses_airpods_max_as_single_unit() {
        let raw = make_raw_packet(0x1F20, 0x20, 0xF8, 0x1F, 0x08, 0x10);
        let parsed = parse_proximity_pairing(&raw).expect("valid AirPods Max packet");

        assert!(parsed.is_single_unit);
        assert_eq!(parsed.category, HeadphoneCategory::AirPodsMax);
        assert_eq!(parsed.left, BatteryReading { level: Some(80), charging: true });
        assert_eq!(parsed.right, BatteryReading::UNAVAILABLE);
        assert_eq!(parsed.case, BatteryReading::UNAVAILABLE);
        assert!(parsed.lid_open);
        assert_eq!(parsed.accent_hex, "#A78BFA");
    }

    #[test]
    fn rejects_non_proximity_or_truncated_payloads() {
        assert!(parse_proximity_pairing(&[0x07, 0x19, 0x01]).is_none());

        let mut wrong_type = make_raw_packet(0x2420, 0x20, 0x99, 0x08, 0x01, 0x00);
        wrong_type[0] = 0x10; // Nearby Info, not Proximity Pairing
        assert!(parse_proximity_pairing(&wrong_type).is_none());

        let mut wrong_len = make_raw_packet(0x2420, 0x20, 0x99, 0x08, 0x01, 0x00);
        wrong_len[1] = 0x12;
        assert!(parse_proximity_pairing(&wrong_len).is_none());
    }

    #[test]
    fn falls_back_gracefully_for_unknown_model_id() {
        let raw = make_raw_packet(0x9999, 0x20, 0x77, 0x05, 0x00, 0x00);
        let parsed = parse_proximity_pairing(&raw).expect("unknown model should still parse");
        assert_eq!(parsed.model_name, "Apple Audio Device");
        assert_eq!(parsed.left.level, Some(70));
    }
}
