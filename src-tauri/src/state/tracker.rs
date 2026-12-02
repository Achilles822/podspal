use std::collections::HashMap;

use crate::models::{AppSettings, ParsedApplePacket, PodsSnapshot};

/// After this many milliseconds without packets, the active snapshot is marked stale (`is_live = false`).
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
        let mut snap = self.current.clone()?;
        if now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            snap.is_live = false;
        }
        Some(snap)
    }

    /// Processes an incoming BLE advertisement packet and returns an updated snapshot plus
    /// whether the popup window should be triggered.
    ///
    /// Anti-false-popup rules:
    /// 1. First observation of a model silently records baseline state (no popup spam on startup
    ///    or when walking past an already-active headset).
    /// 2. Track each `model_id` independently so multiple nearby Apple devices never thrash state.
    /// 3. Require an explicit lid-open transition (`closed -> open` or `lid_counter` increment while
    ///    case battery is reported) confirmed by 2 consecutive frames within `CONFIRM_WINDOW_MS`.
    /// 4. Enforce global cooldown between automatic popups.
    pub fn ingest(
        &mut self,
        packet: ParsedApplePacket,
        rssi: i16,
        now_ms: u64,
        settings: &AppSettings,
    ) -> Option<TrackerDecision> {
        if rssi < settings.rssi_threshold {
            return None;
        }
        if let Some(locked_id) = settings.locked_model_id {
            if packet.model_id != locked_id {
                return None;
            }
        }

        let model_id = packet.model_id;
        let has_valid_case_open =
            !packet.is_single_unit && packet.lid_open && packet.case.level.is_some();

        let confirmed_open_edge = match self.history_by_model.get_mut(&model_id) {
            None => {
                // First time seeing this model: capture baseline silently without popping up.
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
                                // Confirmed by a 2nd consecutive frame -> commit new state & fire.
                                history.last_lid_open = true;
                                history.last_lid_counter = packet.lid_counter;
                                history.pending_open = None;
                                true
                            }
                            _ => {
                                // First frame of a potential open edge -> wait for confirmation frame.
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

    /// Marks the active snapshot stale if the timeout has elapsed. Returns `Some(snapshot)` only
    /// on the transition from live -> stale so callers can emit a state update once.
    pub fn check_staleness(&mut self, now_ms: u64) -> Option<PodsSnapshot> {
        let snap = self.current.as_mut()?;
        if snap.is_live && now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            snap.is_live = false;
            return Some(snap.clone());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BatteryReading, HeadphoneCategory};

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
    fn filters_out_weak_rssi_packets() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            rssi_threshold: -65,
            ..Default::default()
        };

        let decision = tracker.ingest(sample_packet(0x2420, true, 1), -72, 1_000, &settings);
        assert!(decision.is_none());
        assert!(tracker.snapshot(1_000).is_none());
    }

    #[test]
    fn does_not_spam_on_first_discovery_or_steady_open_heartbeats() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();

        // First sighting silently records baseline even if lid_open is true
        let d1 = tracker
            .ingest(sample_packet(0x2420, true, 1), -50, 1_000, &settings)
            .unwrap();
        assert!(!d1.should_popup);

        // Ongoing heartbeats with unchanged counter do not trigger
        let d2 = tracker
            .ingest(sample_packet(0x2420, true, 1), -51, 2_000, &settings)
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

        // Baseline: lid closed
        tracker.ingest(sample_packet(0x2420, false, 1), -52, 1_000, &settings);

        // Single stray open frame followed by closed -> rejected (no false popup)
        let stray = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 2_000, &settings)
            .unwrap();
        assert!(!stray.should_popup);
        tracker.ingest(sample_packet(0x2420, false, 1), -52, 2_200, &settings);

        // Genuine open: two consecutive frames within window -> triggers on 2nd frame
        let open1 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_000, &settings)
            .unwrap();
        assert!(!open1.should_popup);
        let open2 = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_150, &settings)
            .unwrap();
        assert!(open2.should_popup);

        // Steady open heartbeat after trigger -> silent
        let steady = tracker
            .ingest(sample_packet(0x2420, true, 2), -52, 5_500, &settings)
            .unwrap();
        assert!(!steady.should_popup);

        // Close and reopen within 15s cooldown -> suppressed
        tracker.ingest(sample_packet(0x2420, false, 2), -52, 8_000, &settings);
        tracker.ingest(sample_packet(0x2420, true, 3), -52, 10_000, &settings);
        let suppressed = tracker
            .ingest(sample_packet(0x2420, true, 3), -52, 10_150, &settings)
            .unwrap();
        assert!(!suppressed.should_popup);

        // Close and reopen after cooldown -> triggers again
        tracker.ingest(sample_packet(0x2420, false, 3), -52, 20_500, &settings);
        tracker.ingest(sample_packet(0x2420, true, 4), -52, 21_000, &settings);
        let reopened = tracker
            .ingest(sample_packet(0x2420, true, 4), -52, 21_150, &settings)
            .unwrap();
        assert!(reopened.should_popup);
    }

    #[test]
    fn alternating_nearby_models_do_not_trigger_false_popups() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();

        // Both models seen in open steady state
        assert!(!tracker
            .ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings)
            .unwrap()
            .should_popup);
        assert!(!tracker
            .ingest(sample_packet(0x1320, true, 3), -58, 1_500, &settings)
            .unwrap()
            .should_popup);

        // Alternating packets between the two models must never re-trigger popups
        for i in 0..4 {
            let t = 2_000 + i * 500;
            assert!(!tracker
                .ingest(sample_packet(0x2420, true, 1), -55, t, &settings)
                .unwrap()
                .should_popup);
            assert!(!tracker
                .ingest(sample_packet(0x1320, true, 3), -58, t + 200, &settings)
                .unwrap()
                .should_popup);
        }
    }

    #[test]
    fn returning_after_staleness_does_not_popup_without_new_lid_event() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();

        tracker.ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings);
        let stale = tracker
            .check_staleness(35_000)
            .expect("should transition to stale");
        assert!(!stale.is_live);

        // Returning with same unchanged open state updates live status silently (no popup spam)
        let returned = tracker
            .ingest(sample_packet(0x2420, true, 1), -52, 45_000, &settings)
            .unwrap();
        assert!(!returned.should_popup);
        assert!(returned.snapshot.is_live);
    }

    #[test]
    fn respects_locked_model_id() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            locked_model_id: Some(0x2420),
            ..Default::default()
        };

        assert!(tracker
            .ingest(sample_packet(0x1320, true, 1), -50, 1_000, &settings)
            .is_none());
        assert!(tracker
            .ingest(sample_packet(0x2420, false, 1), -50, 1_100, &settings)
            .is_some());
    }
}
