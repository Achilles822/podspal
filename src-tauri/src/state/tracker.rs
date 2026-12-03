use std::collections::{HashMap, HashSet};

use crate::ble::paired::PairedAppleDevice;
use crate::models::{AppSettings, BatteryReading, ParsedApplePacket, PodsSnapshot};

/// After this many milliseconds without packets from a paired device, clear active snapshot
/// so the panel returns cleanly to its "耳机未在附近" state.
pub const STALE_TIMEOUT_MS: u64 = 30_000;
/// Maximum window between consecutive confirmation frames for a lid-open transition.
const CONFIRM_WINDOW_MS: u64 = 3_000;
/// Minimum RSSI required when accepting an open-case packet from a currently-disconnected model,
/// preventing nearby strangers wearing the same popular AirPods model from spoofing the panel.
const DISCONNECTED_OPEN_CASE_MIN_RSSI: i16 = -58;
/// Ambient glow accent used for brand-neutral third-party Bluetooth headphones.
const GENERIC_ACCENT_HEX: &str = "#5E9EFF";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerDecision {
    pub snapshot: PodsSnapshot,
    pub should_popup: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenericSyncOutcome {
    NoChange,
    Updated(TrackerDecision),
    Cleared,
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
    known_connected_generic: HashSet<String>,
    last_popup_ms: Option<u64>,
}

fn generic_snapshot(device: &PairedAppleDevice, now_ms: u64) -> PodsSnapshot {
    PodsSnapshot {
        mac: Some(device.mac.clone()),
        model_id: 0,
        model_name: device.name.clone(),
        category: device.category,
        is_single_unit: true,
        left: BatteryReading {
            level: device.battery_level,
            charging: false,
        },
        right: BatteryReading::UNAVAILABLE,
        case: BatteryReading::UNAVAILABLE,
        lid_open: true,
        lid_counter: 0,
        accent_hex: GENERIC_ACCENT_HEX.to_string(),
        rssi: 0,
        last_seen_ms: now_ms,
        is_live: true,
    }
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

    /// Seeds already-connected third-party Bluetooth headphones at startup without triggering
    /// an unsolicited popup, so the tray panel displays their live status immediately.
    pub fn seed_connected_generic(&mut self, paired_devices: &[PairedAppleDevice], now_ms: u64) {
        self.known_connected_generic = paired_devices
            .iter()
            .filter(|d| !d.is_apple && d.connected)
            .map(|d| d.mac.clone())
            .collect();

        if self.current.is_none() {
            if let Some(dev) = paired_devices.iter().find(|d| !d.is_apple && d.connected) {
                self.current = Some(generic_snapshot(dev, now_ms));
            }
        }
    }

    /// Synchronizes non-Apple Bluetooth headphones (Sony, Bose, Huawei, Xiaomi, etc.) based on
    /// Windows Classic Bluetooth connection state and `DEVPKEY_Bluetooth_Battery`:
    /// - Newly connected (`disconnected -> connected`): becomes active snapshot & triggers popup.
    /// - Staying connected: keeps snapshot fresh (never expires) and updates native battery level.
    /// - Disconnected: clears active generic snapshot if it was displayed.
    pub fn sync_connected_generic(
        &mut self,
        paired_devices: &[PairedAppleDevice],
        now_ms: u64,
        settings: &AppSettings,
    ) -> GenericSyncOutcome {
        let connected_generic: Vec<&PairedAppleDevice> = paired_devices
            .iter()
            .filter(|d| !d.is_apple && d.connected)
            .collect();

        let next_macs: HashSet<String> = connected_generic.iter().map(|d| d.mac.clone()).collect();
        let newly_connected = connected_generic
            .iter()
            .copied()
            .find(|d| !self.known_connected_generic.contains(&d.mac));

        self.known_connected_generic = next_macs;

        // 1. A third-party headphone just transitioned disconnected -> connected: pop up!
        if let Some(dev) = newly_connected {
            let cooldown_ms = settings.cooldown_secs * 1000;
            let cooldown_passed = match self.last_popup_ms {
                None => true,
                Some(last) => now_ms.saturating_sub(last) >= cooldown_ms,
            };
            if cooldown_passed {
                self.last_popup_ms = Some(now_ms);
            }
            let snap = generic_snapshot(dev, now_ms);
            self.current = Some(snap.clone());
            return GenericSyncOutcome::Updated(TrackerDecision {
                snapshot: snap,
                should_popup: cooldown_passed,
            });
        }

        // 2. If currently showing a generic snapshot, refresh it or clear it on disconnect.
        if let Some(curr) = self.current.as_mut() {
            if curr.model_id == 0 {
                if let Some(dev) = connected_generic
                    .iter()
                    .copied()
                    .find(|d| curr.mac.as_deref() == Some(d.mac.as_str()))
                {
                    let changed = curr.left.level != dev.battery_level
                        || curr.model_name != dev.name
                        || curr.category != dev.category;
                    curr.last_seen_ms = now_ms;
                    curr.left.level = dev.battery_level;
                    curr.model_name = dev.name.clone();
                    curr.category = dev.category;
                    if changed {
                        return GenericSyncOutcome::Updated(TrackerDecision {
                            snapshot: curr.clone(),
                            should_popup: false,
                        });
                    }
                    return GenericSyncOutcome::NoChange;
                }

                // Displayed generic headset disconnected: switch to another connected generic or clear.
                if let Some(fallback) = connected_generic.first().copied() {
                    let snap = generic_snapshot(fallback, now_ms);
                    self.current = Some(snap.clone());
                    return GenericSyncOutcome::Updated(TrackerDecision {
                        snapshot: snap,
                        should_popup: false,
                    });
                }
                self.current = None;
                return GenericSyncOutcome::Cleared;
            }
        }

        // 3. No active Apple snapshot right now, but a generic headset is connected: display quietly.
        if self.current.is_none() {
            if let Some(dev) = connected_generic.first().copied() {
                let snap = generic_snapshot(dev, now_ms);
                self.current = Some(snap.clone());
                return GenericSyncOutcome::Updated(TrackerDecision {
                    snapshot: snap,
                    should_popup: false,
                });
            }
        }

        GenericSyncOutcome::NoChange
    }

    /// Processes an incoming BLE advertisement packet and returns an updated snapshot plus
    /// whether the popup window should be triggered.
    ///
    /// Anti-stranger & anti-false-popup rules:
    /// 1. Only accept packets whose `model_id` exists in paired Apple devices.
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
            .filter(|d| d.is_apple && d.model_id == packet.model_id)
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
        let preferred_device = matching_paired
            .iter()
            .find(|d| d.connected)
            .or_else(|| matching_paired.first())
            .copied();
        let preferred_name = preferred_device.map(|d| d.name.as_str()).unwrap_or_default();
        let preferred_mac = preferred_device.map(|d| d.mac.clone());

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

        let snapshot = PodsSnapshot::from_packet(packet, preferred_mac, rssi, now_ms);
        self.current = Some(snapshot.clone());

        Some(TrackerDecision {
            snapshot,
            should_popup,
        })
    }

    /// Records an explicit user-triggered disconnect so a nearby open-case BLE packet
    /// does not immediately trigger a surprise popup right after disconnecting.
    pub fn record_manual_disconnect(&mut self, now_ms: u64) {
        self.last_popup_ms = Some(now_ms);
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

    /// Clears current snapshot if its paired device is no longer present in `paired_devices`.
    pub fn prune_unpaired(&mut self, paired_devices: &[PairedAppleDevice]) -> bool {
        let Some(snap) = self.current.as_ref() else {
            return false;
        };
        let still_paired = if snap.model_id == 0 {
            paired_devices
                .iter()
                .any(|d| !d.is_apple && snap.mac.as_deref() == Some(d.mac.as_str()))
        } else {
            paired_devices
                .iter()
                .any(|d| d.is_apple && d.model_id == snap.model_id)
        };
        if !still_paired {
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
                is_apple: id != 0,
                category: if id != 0 {
                    HeadphoneCategory::AirPodsPro
                } else {
                    HeadphoneCategory::GenericOverEar
                },
                battery_level: None,
            })
            .collect()
    }

    fn generic_device(
        mac: &str,
        name: &str,
        connected: bool,
        battery_level: Option<u8>,
    ) -> PairedAppleDevice {
        PairedAppleDevice {
            mac: mac.to_string(),
            model_id: 0,
            name: name.to_string(),
            connected,
            is_apple: false,
            category: HeadphoneCategory::GenericOverEar,
            battery_level,
        }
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
        assert_eq!(d1.snapshot.mac.as_deref(), Some("40B3FA120900"));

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

    #[test]
    fn pops_up_on_generic_headphone_connect_refreshes_battery_and_clears_on_disconnect() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();

        // Initially disconnected
        let disconnected = vec![generic_device("AA11BB22CC33", "WH-1000XM5", false, None)];
        tracker.seed_connected_generic(&disconnected, 1_000);
        assert!(tracker.snapshot(1_000).is_none());

        // Transitions to connected -> pops up with battery 85%
        let connected = vec![generic_device("AA11BB22CC33", "WH-1000XM5", true, Some(85))];
        let outcome = tracker.sync_connected_generic(&connected, 5_000, &settings);
        let GenericSyncOutcome::Updated(decision) = outcome else {
            panic!("expected Updated decision on generic connect");
        };
        assert!(decision.should_popup);
        assert_eq!(decision.snapshot.model_name, "WH-1000XM5");
        assert_eq!(decision.snapshot.category, HeadphoneCategory::GenericOverEar);
        assert_eq!(decision.snapshot.left.level, Some(85));
        assert_eq!(decision.snapshot.mac.as_deref(), Some("AA11BB22CC33"));

        // Polling with same battery stays fresh (no popup, no stale expiry)
        assert_eq!(
            tracker.sync_connected_generic(&connected, 25_000, &settings),
            GenericSyncOutcome::NoChange
        );
        assert!(!tracker.expire_stale(30_000));

        // Battery drops to 80% -> silent update
        let drained = vec![generic_device("AA11BB22CC33", "WH-1000XM5", true, Some(80))];
        let GenericSyncOutcome::Updated(updated) =
            tracker.sync_connected_generic(&drained, 35_000, &settings)
        else {
            panic!("expected silent battery update");
        };
        assert!(!updated.should_popup);
        assert_eq!(updated.snapshot.left.level, Some(80));

        // Disconnected -> clears immediately
        assert_eq!(
            tracker.sync_connected_generic(&disconnected, 40_000, &settings),
            GenericSyncOutcome::Cleared
        );
        assert!(tracker.snapshot(40_000).is_none());
    }
}
