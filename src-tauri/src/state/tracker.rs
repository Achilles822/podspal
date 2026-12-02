use std::collections::HashMap;

use crate::models::{AppSettings, ParsedApplePacket, PodsSnapshot};

/// After this many milliseconds without packets from a paired device, clear active snapshot
/// so the panel returns cleanly to its empty state.
pub const STALE_TIMEOUT_MS: u64 = 30_000;
/// Maximum window between consecutive confirmation frames for a lid-open transition.
const CONFIRM_WINDOW_MS: u64 = 3_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerDecision {
    pub snapshot: PodsSnapshot,
    pub should_popup: bool,
}

#[derive(Debug, Clone, Copy)]
struct PendingOpen {
    lid_counter: u8,
    first_seen_ms: u64,
}

#[derive(Debug, Clone, Copy)]
struct DeviceHistory {
    last_lid_open: bool,
    last_lid_counter: u8,
    pending_open: Option<PendingOpen>,
}

#[derive(Debug, Default)]
pub struct DeviceTracker {
    current: Option<PodsSnapshot>,
    history_by_model: HashMap<u16, DeviceHistory>,
    last_popup_ms: Option<u64>,
}

impl DeviceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self, now_ms: u64) -> Option<PodsSnapshot> {
        let snap = self.current.as_ref()?;
        if now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            return None;
        }
        Some(snap.clone())
    }

    /// Processes an incoming BLE advertisement packet and returns an updated snapshot plus
    /// whether the popup window should be triggered.
    ///
    /// Filtering & anti-false-popup rules:
    /// 1. Only accept packets whose `model_id` exists in `paired_devices` (Windows paired Apple
    ///    headsets), preventing nearby strangers' AirPods from hijacking or flickering the panel.
    /// 2. Respect RSSI threshold and optional single-model lock.
    /// 3. First sighting of a model silently records baseline state without popping up.
    /// 4. Require an explicit lid-open transition (`closed -> open` or `lid_counter` increment
    ///    with valid case battery) confirmed by 2 consecutive frames within `CONFIRM_WINDOW_MS`.
    /// 5. Enforce global cooldown between automatic popups.
    pub fn ingest(
        &mut self,
        mut packet: ParsedApplePacket,
        rssi: i16,
        now_ms: u64,
        settings: &AppSettings,
        paired_devices: &HashMap<u16, String>,
    ) -> Option<TrackerDecision> {
        let paired_name = paired_devices.get(&packet.model_id)?;

        if rssi < settings.rssi_threshold {
            return None;
        }
        if let Some(locked_id) = settings.locked_model_id {
            if packet.model_id != locked_id {
                return None;
            }
        }

        // Display the user's real Bluetooth device name from Windows (e.g. "洋的AirPods Pro").
        if !paired_name.is_empty() {
            packet.model_name = paired_name.clone();
        }

        let model_id = packet.model_id;
        let has_valid_case_open =
            !packet.is_single_unit && packet.lid_open && packet.case.level.is_some();

        let confirmed_open_edge = match self.history_by_model.get_mut(&model_id) {
            None => {
                self.history_by_model.insert(
                    model_id,
                    DeviceHistory {
                        last_lid_open: packet.lid_open,
                        last_lid_counter: packet.lid_counter,
                        pending_open: None,
                    },
                );
                false
            }
            Some(history) => {
                if !has_valid_case_open {
                    history.last_lid_open = packet.lid_open;
                    history.last_lid_counter = packet.lid_counter;
                    history.pending_open = None;
                    false
                } else {
                    let is_transition = !history.last_lid_open
                        || history.last_lid_counter != packet.lid_counter;

                    if is_transition {
                        match history.pending_open {
                            Some(pending)
                                if pending.lid_counter == packet.lid_counter
                                    && now_ms.saturating_sub(pending.first_seen_ms)
                                        <= CONFIRM_WINDOW_MS =>
                            {
                                history.last_lid_open = true;
                                history.last_lid_counter = packet.lid_counter;
                                history.pending_open = None;
                                true
                            }
                            _ => {
                                history.pending_open = Some(PendingOpen {
                                    lid_counter: packet.lid_counter,
                                    first_seen_ms: now_ms,
                                });
                                false
                            }
                        }
                    } else {
                        history.pending_open = None;
                        false
                    }
                }
            }
        };

        let cooldown_ms = settings.cooldown_secs * 1000;
        let cooldown_passed = match self.last_popup_ms {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= cooldown_ms,
        };

        let should_popup = confirmed_open_edge && cooldown_passed;
        if should_popup {
            self.last_popup_ms = Some(now_ms);
        }

        let snapshot = PodsSnapshot::from_packet(packet, rssi, now_ms);
        self.current = Some(snapshot.clone());

        Some(TrackerDecision {
            snapshot,
            should_popup,
        })
    }

    /// Clears the active snapshot once `STALE_TIMEOUT_MS` elapses without packets.
    /// Returns `true` only on the transition from active -> empty so callers emit once.
    pub fn expire_stale(&mut self, now_ms: u64) -> bool {
        let Some(snap) = self.current.as_ref() else {
            return false;
        };
        if now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            self.current = None;
            return true;
        }
        false
    }

    /// Clears current snapshot if its model is no longer present in `paired_devices`.
    pub fn prune_unpaired(&mut self, paired_devices: &HashMap<u16, String>) -> bool {
        let Some(snap) = self.current.as_ref() else {
            return false;
        };
        if !paired_devices.contains_key(&snap.model_id) {
            self.current = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BatteryReading, HeadphoneCategory};

    fn paired_map(entries: &[(u16, &str)]) -> HashMap<u16, String> {
        entries
            .iter()
            .map(|&(id, name)| (id, name.to_string()))
            .collect()
    }

    fn sample_packet(model_id: u16, lid_open: bool, lid_counter: u8) -> ParsedApplePacket {
        ParsedApplePacket {
            model_id,
            model_name: "AirPods Pro 2 (USB-C)".into(),
            category: HeadphoneCategory::AirPodsPro,
            is_single_unit: false,
            left: BatteryReading {
                level: Some(90),
                charging: false,
            },
            right: BatteryReading {
                level: Some(80),
                charging: false,
            },
            case: BatteryReading {
                level: Some(70),
                charging: false,
            },
            lid_open,
            lid_counter,
            color_code: 0,
            accent_hex: "#5AC8FA".into(),
        }
    }

    #[test]
    fn ignores_unpaired_nearby_headphones_and_uses_paired_friendly_name() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_map(&[(0x2420, "洋的AirPods Pro")]);

        // Unpaired neighbor AirPods Pro 2 Lightning (0x1420) must be completely ignored
        assert!(tracker
            .ingest(sample_packet(0x1420, true, 1), -50, 1_000, &settings, &paired)
            .is_none());
        assert!(tracker.snapshot(1_000).is_none());

        // Paired device (0x2420) is accepted and adopts Windows paired name
        let d = tracker
            .ingest(sample_packet(0x2420, false, 1), -50, 1_200, &settings, &paired)
            .expect("paired device should be accepted");
        assert_eq!(d.snapshot.model_name, "洋的AirPods Pro");
        assert!(!d.should_popup);
    }

    #[test]
    fn filters_out_weak_rssi_packets() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            rssi_threshold: -65,
            ..Default::default()
        };
        let paired = paired_map(&[(0x2420, "洋的AirPods Pro")]);

        let decision =
            tracker.ingest(sample_packet(0x2420, true, 1), -72, 1_000, &settings, &paired);
        assert!(decision.is_none());
        assert!(tracker.snapshot(1_000).is_none());
    }

    #[test]
    fn does_not_spam_on_first_discovery_or_steady_open_heartbeats() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_map(&[(0x2420, "洋的AirPods Pro")]);

        let d1 = tracker
            .ingest(sample_packet(0x2420, true, 1), -50, 1_000, &settings, &paired)
            .unwrap();
        assert!(!d1.should_popup);

        let d2 = tracker
            .ingest(sample_packet(0x2420, true, 1), -51, 2_000, &settings, &paired)
            .unwrap();
        assert!(!d2.should_popup);
    }

    #[test]
    fn requires_two_consecutive_frames_for_closed_to_open_and_respects_cooldown() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            cooldown_secs: 15,
            ..Default::default()
        };
        let paired = paired_map(&[(0x2420, "洋的AirPods Pro")]);

        tracker.ingest(sample_packet(0x2420, false, 1), -52, 1_000, &settings, &paired);

        // Single stray frame rejected
        let stray = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 2_000, &settings, &paired)
            .unwrap();
        assert!(!stray.should_popup);
        tracker.ingest(sample_packet(0x2420, false, 1), -52, 2_200, &settings, &paired);

        // Two consecutive frames confirm genuine lid open
        let open1 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_000, &settings, &paired)
            .unwrap();
        assert!(!open1.should_popup);
        let open2 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_150, &settings, &paired)
            .unwrap();
        assert!(open2.should_popup);

        // Reopen within 15s cooldown suppressed
        tracker.ingest(sample_packet(0x2420, false, 2), -52, 8_000, &settings, &paired);
        tracker.ingest(sample_packet(0x2420, true, 3), -52, 10_000, &settings, &paired);
        let suppressed = tracker
            .ingest(sample_packet(0x2420, true, 3), -52, 10_150, &settings, &paired)
            .unwrap();
        assert!(!suppressed.should_popup);

        // Reopen after cooldown triggers again
        tracker.ingest(sample_packet(0x2420, false, 3), -52, 20_500, &settings, &paired);
        tracker.ingest(sample_packet(0x2420, true, 4), -52, 21_000, &settings, &paired);
        let reopened = tracker
            .ingest(sample_packet(0x2420, true, 4), -52, 21_150, &settings, &paired)
            .unwrap();
        assert!(reopened.should_popup);
    }

    #[test]
    fn alternating_two_paired_models_do_not_trigger_false_popups() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_map(&[(0x2420, "Pro 2"), (0x1320, "AirPods 3")]);

        tracker.ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings, &paired);
        tracker.ingest(sample_packet(0x1320, true, 3), -58, 1_500, &settings, &paired);

        for i in 0..4 {
            let t = 2_000 + i * 500;
            assert!(!tracker
                .ingest(sample_packet(0x2420, true, 1), -55, t, &settings, &paired)
                .unwrap()
                .should_popup);
            assert!(!tracker
                .ingest(sample_packet(0x1320, true, 3), -58, t + 200, &settings, &paired)
                .unwrap()
                .should_popup);
        }
    }

    #[test]
    fn clears_snapshot_to_empty_state_after_stale_timeout() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_map(&[(0x2420, "洋的AirPods Pro")]);

        tracker.ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings, &paired);
        assert!(tracker.snapshot(20_000).is_some());
        assert!(!tracker.expire_stale(20_000));

        assert!(tracker.expire_stale(35_000));
        assert!(tracker.snapshot(35_000).is_none());
        // Second expire call returns false (no duplicate empty event)
        assert!(!tracker.expire_stale(40_000));

        // Returning with unchanged state restores snapshot silently without popup
        let returned = tracker
            .ingest(sample_packet(0x2420, true, 1), -52, 45_000, &settings, &paired)
            .unwrap();
        assert!(!returned.should_popup);
    }
}
