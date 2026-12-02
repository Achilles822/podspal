use std::collections::HashMap;

use crate::ble::paired::PairedAppleDevice;
use crate::models::{AppSettings, ParsedApplePacket, PodsSnapshot};

/// After this many milliseconds without packets from a paired device, clear active snapshot
/// so the panel returns cleanly to its "耳机未在附近" state.
pub const STALE_TIMEOUT_MS: u64 = 30_000;
/// Maximum window between consecutive confirmation frames for a lid-open transition.
const CONFIRM_WINDOW_MS: u64 = 3_000;
/// Minimum RSSI required when accepting an open-case packet from a currently-disconnected model,
/// preventing nearby strangers wearing the same popular AirPods model from spoofing the panel.
const DISCONNECTED_OPEN_CASE_MIN_RSSI: i16 = -58;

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
    /// Anti-stranger & anti-false-popup rules:
    /// 1. Only accept packets whose `model_id` exists in `paired_devices`.
    /// 2. If the paired device is currently DISCONNECTED from Windows, ignore earbud-only /
    ///    weak packets (e.g. a neighbor wearing the same AirPods Pro 2 model at -63 dBm);
    ///    only accept a close-range open-case packet with valid case battery (`>= -58 dBm`).
    /// 3. If the paired device IS connected to Windows, accept packets meeting `rssi_threshold`.
    /// 4. Require an explicit lid-open transition confirmed by 2 consecutive frames + cooldown.
    pub fn ingest(
        &mut self,
        mut packet: ParsedApplePacket,
        rssi: i16,
        now_ms: u64,
        settings: &AppSettings,
        paired_devices: &[PairedAppleDevice],
    ) -> Option<TrackerDecision> {
        let matching_paired: Vec<&PairedAppleDevice> = paired_devices
            .iter()
            .filter(|d| d.model_id == packet.model_id)
            .collect();
        if matching_paired.is_empty() {
            return None;
        }

        if let Some(locked_id) = settings.locked_model_id {
            if packet.model_id != locked_id {
                return None;
            }
        }

        let is_connected = matching_paired.iter().any(|d| d.connected);
        let preferred_name = matching_paired
            .iter()
            .find(|d| d.connected)
            .or_else(|| matching_paired.first())
            .map(|d| d.name.as_str())
            .unwrap_or_default();

        if is_connected {
            if rssi < settings.rssi_threshold {
                return None;
            }
        } else {
            // Device is NOT connected to this PC: only accept close-range open-case packets
            // that include a valid charging-case reading, blocking strangers wearing the same model.
            let min_rssi = settings.rssi_threshold.max(DISCONNECTED_OPEN_CASE_MIN_RSSI);
            let is_close_open_case =
                !packet.is_single_unit && packet.lid_open && packet.case.level.is_some();
            if !is_close_open_case || rssi < min_rssi {
                return None;
            }
        }

        if !preferred_name.is_empty() {
            packet.model_name = preferred_name.to_string();
        }

        let model_id = packet.model_id;
        let has_valid_case_open =
            !packet.is_single_unit && packet.lid_open && packet.case.level.is_some();

        let confirmed_open_edge = match self.history_by_model.get_mut(&model_id) {
            None => {
                // If an unconnected paired device opens its case right next to the PC,
                // start confirmation tracking so a real 2-frame lid-open can still pop up.
                let pending = if !is_connected && has_valid_case_open {
                    Some(PendingOpen {
                        lid_counter: packet.lid_counter,
                        first_seen_ms: now_ms,
                    })
                } else {
                    None
                };
                self.history_by_model.insert(
                    model_id,
                    DeviceHistory {
                        last_lid_open: if pending.is_some() {
                            false
                        } else {
                            packet.lid_open
                        },
                        last_lid_counter: packet.lid_counter,
                        pending_open: pending,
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
    pub fn prune_unpaired(&mut self, paired_devices: &[PairedAppleDevice]) -> bool {
        let Some(snap) = self.current.as_ref() else {
            return false;
        };
        if !paired_devices.iter().any(|d| d.model_id == snap.model_id) {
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

    fn paired_list(entries: &[(u16, &str, bool)]) -> Vec<PairedAppleDevice> {
        entries
            .iter()
            .enumerate()
            .map(|(idx, &(id, name, connected))| PairedAppleDevice {
                mac: format!("40B3FA1209{:02X}", idx),
                model_id: id,
                name: name.to_string(),
                connected,
            })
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
    fn ignores_stranger_wearing_same_model_when_paired_device_disconnected() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "洋的AirPods Pro", false)]);

        // Reproduces neighbor wearing same AirPods Pro 2 model (left=40%, no case, -63 dBm)
        let mut stranger_earbud = sample_packet(0x2420, true, 1);
        stranger_earbud.left.level = Some(40);
        stranger_earbud.right = BatteryReading::UNAVAILABLE;
        stranger_earbud.case = BatteryReading::UNAVAILABLE;

        assert!(tracker
            .ingest(stranger_earbud, -63, 1_000, &settings, &paired)
            .is_none());
        assert!(tracker.snapshot(1_000).is_none());

        // Even with case battery, a distant packet (-63 dBm < -58 dBm) while disconnected is ignored
        assert!(tracker
            .ingest(sample_packet(0x2420, true, 1), -63, 1_500, &settings, &paired)
            .is_none());
    }

    #[test]
    fn allows_close_open_case_popup_even_before_windows_connects() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "洋的AirPods Pro", false)]);

        // User opens their own charging case right beside PC (-48 dBm, valid case battery)
        let d1 = tracker
            .ingest(sample_packet(0x2420, true, 2), -48, 1_000, &settings, &paired)
            .expect("close open case accepted");
        assert!(!d1.should_popup);
        assert_eq!(d1.snapshot.model_name, "洋的AirPods Pro");

        let d2 = tracker
            .ingest(sample_packet(0x2420, true, 2), -48, 1_150, &settings, &paired)
            .expect("confirmed on 2nd frame");
        assert!(d2.should_popup);
    }

    #[test]
    fn accepts_connected_headset_and_ignores_unpaired_models() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);

        assert!(tracker
            .ingest(sample_packet(0x1420, true, 1), -50, 1_000, &settings, &paired)
            .is_none());

        let d = tracker
            .ingest(sample_packet(0x2420, false, 1), -62, 1_200, &settings, &paired)
            .expect("connected paired device accepted");
        assert_eq!(d.snapshot.model_name, "洋的AirPods Pro");
        assert!(!d.should_popup);
    }

    #[test]
    fn requires_two_consecutive_frames_for_closed_to_open_and_respects_cooldown() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            cooldown_secs: 15,
            ..Default::default()
        };
        let paired = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);

        tracker.ingest(sample_packet(0x2420, false, 1), -52, 1_000, &settings, &paired);

        let stray = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 2_000, &settings, &paired)
            .unwrap();
        assert!(!stray.should_popup);
        tracker.ingest(sample_packet(0x2420, false, 1), -52, 2_200, &settings, &paired);

        let open1 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_000, &settings, &paired)
            .unwrap();
        assert!(!open1.should_popup);
        let open2 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_150, &settings, &paired)
            .unwrap();
        assert!(open2.should_popup);

        tracker.ingest(sample_packet(0x2420, false, 2), -52, 8_000, &settings, &paired);
        tracker.ingest(sample_packet(0x2420, true, 3), -52, 10_000, &settings, &paired);
        let suppressed = tracker
            .ingest(sample_packet(0x2420, true, 3), -52, 10_150, &settings, &paired)
            .unwrap();
        assert!(!suppressed.should_popup);

        tracker.ingest(sample_packet(0x2420, false, 3), -52, 20_500, &settings, &paired);
        tracker.ingest(sample_packet(0x2420, true, 4), -52, 21_000, &settings, &paired);
        let reopened = tracker
            .ingest(sample_packet(0x2420, true, 4), -52, 21_150, &settings, &paired)
            .unwrap();
        assert!(reopened.should_popup);
    }

    #[test]
    fn clears_snapshot_to_empty_state_after_stale_timeout() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);

        tracker.ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings, &paired);
        assert!(tracker.snapshot(20_000).is_some());
        assert!(!tracker.expire_stale(20_000));

        assert!(tracker.expire_stale(35_000));
        assert!(tracker.snapshot(35_000).is_none());
        assert!(!tracker.expire_stale(40_000));
    }
}
