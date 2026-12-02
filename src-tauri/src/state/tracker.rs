use crate::models::{AppSettings, ParsedApplePacket, PodsSnapshot};

/// After this many milliseconds without packets, the snapshot is marked stale (`is_live = false`).
pub const STALE_TIMEOUT_MS: u64 = 30_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerDecision {
    pub snapshot: PodsSnapshot,
    pub should_popup: bool,
}

#[derive(Debug, Default)]
pub struct DeviceTracker {
    current: Option<PodsSnapshot>,
    last_popup_ms: Option<u64>,
}

impl DeviceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn snapshot(&self, now_ms: u64) -> Option<PodsSnapshot> {
        let mut snap = self.current.clone()?;
        if !snap.is_demo && now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            snap.is_live = false;
        }
        Some(snap)
    }

    /// Processes an incoming BLE advertisement packet and returns an updated snapshot plus
    /// whether the popup window should be triggered.
    pub fn ingest(
        &mut self,
        packet: ParsedApplePacket,
        rssi: i16,
        now_ms: u64,
        settings: &AppSettings,
        is_demo: bool,
    ) -> Option<TrackerDecision> {
        if !is_demo {
            if rssi < settings.rssi_threshold {
                return None;
            }
            if let Some(locked_id) = settings.locked_model_id {
                if packet.model_id != locked_id {
                    return None;
                }
            }
        }

        let prev = self.current.as_ref();
        let prev_stale = match prev {
            None => true,
            Some(p) => !p.is_demo && now_ms.saturating_sub(p.last_seen_ms) > STALE_TIMEOUT_MS,
        };

        let is_open_edge = if is_demo {
            true
        } else if !packet.lid_open {
            false
        } else {
            match prev {
                None => true,
                Some(_) if prev_stale => true,
                Some(p) if p.model_id != packet.model_id => true,
                Some(p) if !p.lid_open && packet.lid_open => true,
                Some(p) if p.lid_counter != packet.lid_counter => true,
                Some(_) => false,
            }
        };

        let cooldown_ms = settings.cooldown_secs * 1000;
        let cooldown_passed = match self.last_popup_ms {
            None => true,
            Some(last) => now_ms.saturating_sub(last) >= cooldown_ms,
        };

        let should_popup = is_demo || (is_open_edge && cooldown_passed);
        if should_popup {
            self.last_popup_ms = Some(now_ms);
        }

        let snapshot = PodsSnapshot::from_packet(packet, rssi, now_ms, is_demo);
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
        if snap.is_live && !snap.is_demo && now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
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

        let decision = tracker.ingest(sample_packet(0x2420, true, 1), -72, 1000, &settings, false);
        assert!(decision.is_none());
        assert!(tracker.snapshot(1000).is_none());
    }

    #[test]
    fn respects_locked_model_id() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            locked_model_id: Some(0x2420),
            ..Default::default()
        };

        // Different model ignored
        assert!(tracker
            .ingest(sample_packet(0x1320, true, 1), -50, 1000, &settings, false)
            .is_none());
        // Matching model accepted
        let decision = tracker
            .ingest(sample_packet(0x2420, true, 1), -50, 1100, &settings, false)
            .expect("locked model should pass");
        assert!(decision.should_popup);
    }

    #[test]
    fn triggers_popup_only_on_open_edge_and_respects_cooldown() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            cooldown_secs: 8,
            ..Default::default()
        };

        // 1. Initial open lid triggers popup
        let d1 = tracker
            .ingest(sample_packet(0x2420, true, 1), -52, 10_000, &settings, false)
            .unwrap();
        assert!(d1.should_popup);

        // 2. Steady-state heartbeat while still open should NOT re-trigger
        let d2 = tracker
            .ingest(sample_packet(0x2420, true, 1), -53, 12_000, &settings, false)
            .unwrap();
        assert!(!d2.should_popup);

        // 3. Close lid -> does not trigger
        let d3 = tracker
            .ingest(sample_packet(0x2420, false, 1), -53, 13_000, &settings, false)
            .unwrap();
        assert!(!d3.should_popup);

        // 4. Re-open lid within 8s cooldown -> suppressed
        let d4 = tracker
            .ingest(sample_packet(0x2420, true, 2), -53, 15_000, &settings, false)
            .unwrap();
        assert!(!d4.should_popup);

        // 5. Close and re-open after cooldown elapsed -> triggers again
        tracker.ingest(sample_packet(0x2420, false, 2), -53, 18_500, &settings, false);
        let d5 = tracker
            .ingest(sample_packet(0x2420, true, 3), -53, 19_000, &settings, false)
            .unwrap();
        assert!(d5.should_popup);
    }

    #[test]
    fn marks_snapshot_stale_after_timeout_and_retriggers_on_return() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();

        tracker.ingest(sample_packet(0x2420, true, 1), -55, 1_000, &settings, false);
        assert!(tracker.check_staleness(20_000).is_none());

        let stale = tracker
            .check_staleness(35_000)
            .expect("should transition to stale");
        assert!(!stale.is_live);

        // Second check should not emit duplicate transition
        assert!(tracker.check_staleness(40_000).is_none());

        // Returning with open lid after staleness triggers popup again
        let returned = tracker
            .ingest(sample_packet(0x2420, true, 1), -52, 45_000, &settings, false)
            .unwrap();
        assert!(returned.should_popup);
        assert!(returned.snapshot.is_live);
    }
}
