use std::collections::{HashMap, HashSet};

use crate::ble::paired::PairedAppleDevice;
use crate::models::{AppSettings, BatteryReading, ParsedApplePacket, PodsSnapshot};
use crate::settings::CachedCaseBattery;

/// After this many milliseconds without packets from a DISCONNECTED device, clear active snapshot
/// so the panel returns cleanly to its "耳机未在附近" state. Connected devices keep their last
/// known battery visible (switching `is_live = false`) until they actually disconnect.
pub const STALE_TIMEOUT_MS: u64 = 30_000;
/// Maximum window between consecutive confirmation frames for a lid-open transition.
/// Set generously (8s) so Passive BLE scan duty cycles on Windows still confirm reliably.
const CONFIRM_WINDOW_MS: u64 = 8_000;
/// If no open-case BLE packet is seen for this long (e.g. user closed the lid and AirPods
/// stopped advertising before a closed-lid packet arrived), reset lid state to Unknown so the
/// next lid open always triggers a fresh popup (matching AirPodsDesktop LidTracker semantics).
const LID_SILENCE_RESET_MS: u64 = 12_000;
/// Minimum RSSI for a high-confidence close-range open-case lock / takeover.
const CLOSE_CASE_LOCK_MIN_RSSI: i16 = -55;
/// Minimum RSSI to cache an unpaired pairing-mode open-case beacon for post-pairing hydration.
const UNPAIRED_CACHE_MIN_RSSI: i16 = -65;
/// How long a locked BLE address is held against conflicting rival same-model transmitters.
const ADDR_HOLD_MS: u64 = 45_000;
/// Short cold-start wait ONLY for weak distant single-bud-only packets (< -58 dBm with one bud
/// missing) so a closer owned full pair wins over a distant office neighbor. Complete reports
/// (both earbuds or valid case) and fast-sync frames lock IMMEDIATELY on frame 1 (like AirPodsDesktop).
const WEAK_SINGLE_BUD_WAIT_MS: u64 = 2_500;
/// Threshold separating a genuinely close desk-range headset from a distant office neighbor.
const CLOSE_OWNED_MIN_RSSI: f32 = -54.0;
/// Threshold below which a partial single-bud-only cold-start packet waits briefly for confirmation.
const WEAK_SINGLE_BUD_RSSI: f32 = -58.0;
/// Minimum RSSI advantage (dB) required for a closer transmitter to preempt an unverified lock.
const STRONGER_PREEMPT_DELTA_DB: f32 = 8.0;
/// Maximum RSSI drop (dB) allowed during an unverified BLE RPA handoff from a close headset.
const MAX_HANDOFF_RSSI_DROP_DB: f32 = 12.0;
/// Active rival comparison window for RSSI competition during cold-start election.
const CANDIDATE_TTL_MS: u64 = 6_000;
/// How long a quiet low-power worn AirPods candidate retains its frame count before resetting
/// (worn AirPods with closed case can broadcast as infrequently as once every 6-15s).
const CANDIDATE_RETENTION_MS: u64 = 25_000;
fn trace_reject(ble_addr: u64, model_id: u16, rssi: i16, now_ms: u64, reason: &str) {
    if !crate::ble::trace::is_enabled() {
        return;
    }
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct RejectTrace<'a> {
        ts: u64,
        kind: &'static str,
        ble_addr: String,
        model_id: String,
        rssi: i16,
        reason: &'a str,
    }
    crate::ble::trace::record(&RejectTrace {
        ts: now_ms,
        kind: "tracker_reject",
        ble_addr: format!("{ble_addr:012X}"),
        model_id: format!("0x{model_id:04X}"),
        rssi,
        reason,
    });
}

/// Window within which sudden battery jumps from a different BLE address are
/// rejected as a neighboring stranger's same-model headset (not an RPA rotation).
const BATTERY_CONTINUITY_WINDOW_MS: u64 = 600_000;
const MAX_CONTINUITY_BATTERY_DELTA: u8 = 10;
/// Short-term debounce for transient single-earbud `0x0F` (`None`) BLE frames:
/// AirPods Pro frequently emit occasional frames missing the secondary earbud during role
/// switches or brief internal sync gaps. Hold the last valid earbud reading across a single
/// transient dropout, then converge promptly once missing across 2 frames and >= 6s.
const BUD_MISSING_CONFIRM_MS: u64 = 6_000;
const BUD_MISSING_CONFIRM_FRAMES: u32 = 2;
const BUD_CACHE_MAX_HOLD_MS: u64 = 30_000;
/// Prevent a partial single-bud frame from another RPA from hijacking an actively tracked
/// dual-bud session within this window.
const DUAL_BUD_PARTIAL_LOCK_HOLD_MS: u64 = 15_000;
/// Allowed RSSI slack (dB) for a complete dual-bud report to recover a session currently
/// missing one earbud (prevents a slightly stronger partial-bud RPA from locking out full data).
const COMPLETE_RECOVERY_RSSI_MARGIN_DB: f32 = 6.0;
/// Minimum interval between disk persists of an unchanged case battery level (5 minutes).
const CASE_PERSIST_REFRESH_MS: u64 = 300_000;
/// Retention window for close-range open-case packets captured right before initial pairing completes.
const RECENT_UNPAIRED_TTL_MS: u64 = 60_000;
/// Duration of the fast-sync window triggered after pairing, connecting, panel open, or manual refresh.
const FAST_SYNC_WINDOW_MS: u64 = 15_000;
/// Ambient glow accent used for brand-neutral third-party Bluetooth headphones.
const GENERIC_ACCENT_HEX: &str = "#5E9EFF";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerDecision {
    pub snapshot: PodsSnapshot,
    pub should_popup: bool,
    /// True when the persisted per-MAC charging-case cache changed and should be saved to disk.
    pub case_cache_dirty: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenericSyncOutcome {
    NoChange,
    Updated(TrackerDecision),
    Cleared,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppleConnectionDelta {
    pub newly_connected_models: Vec<u16>,
    pub any_apple_connected: bool,
}

#[derive(Debug, Clone, Copy)]
struct PendingOpen {
    lid_counter: u8,
    first_seen_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LidState {
    /// No known lid state (cold start, after disconnect, or after prolonged silence).
    #[default]
    Unknown,
    /// Case lid was explicitly observed closed.
    Closed,
    /// Earbuds are out of the case (no live case battery), so lid state is unobservable.
    Unobservable,
    /// Case lid is currently observed open with a given rolling counter.
    Open { lid_counter: u8 },
}

#[derive(Debug, Clone, Copy)]
struct CandidateAddr {
    ema_rssi: f32,
    first_seen_ms: u64,
    last_seen_ms: u64,
    frame_count: u32,
}

#[derive(Debug, Clone, Copy)]
struct LockedAddr {
    ble_addr: u64,
    last_seen_ms: u64,
    ema_rssi: f32,
    case_verified: bool,
}

#[derive(Debug, Clone, Copy)]
struct VerifiedBattery {
    left: Option<u8>,
    right: Option<u8>,
    seen_ms: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct BudMemory {
    last_level: Option<u8>,
    last_charging: bool,
    last_seen_ms: u64,
    missing_since_ms: Option<u64>,
    missing_frames: u32,
}

impl BudMemory {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn is_currently_missing(&self) -> bool {
        self.missing_since_ms.is_some()
    }

    fn stabilize(&mut self, incoming: BatteryReading, now_ms: u64) -> BatteryReading {
        if let Some(level) = incoming.level {
            self.last_level = Some(level);
            self.last_charging = incoming.charging;
            self.last_seen_ms = now_ms;
            self.missing_since_ms = None;
            self.missing_frames = 0;
            return incoming;
        }

        let Some(prev_level) = self.last_level else {
            return BatteryReading::UNAVAILABLE;
        };

        let missing_since = *self.missing_since_ms.get_or_insert(now_ms);
        self.missing_frames = self.missing_frames.saturating_add(1);
        let missing_elapsed = now_ms.saturating_sub(missing_since);
        let age_since_valid = now_ms.saturating_sub(self.last_seen_ms);

        let confirmed_missing = (self.missing_frames >= BUD_MISSING_CONFIRM_FRAMES
            && missing_elapsed >= BUD_MISSING_CONFIRM_MS)
            || age_since_valid > BUD_CACHE_MAX_HOLD_MS;

        if confirmed_missing {
            self.clear();
            BatteryReading::UNAVAILABLE
        } else {
            BatteryReading {
                level: Some(prev_level),
                charging: self.last_charging,
            }
        }
    }
}

#[derive(Debug, Default)]
struct ModelSession {
    locked: Option<LockedAddr>,
    last_verified_battery: Option<VerifiedBattery>,
    left_mem: BudMemory,
    right_mem: BudMemory,
    candidates: HashMap<u64, CandidateAddr>,
    /// Model-level lid state (immune to AirPods BLE RPA rotations and L/R alternating beacons).
    lid_state: LidState,
    last_lid_open_ms: u64,
    pending_open: Option<PendingOpen>,
}

impl ModelSession {
    fn clear_bud_memory(&mut self) {
        self.left_mem.clear();
        self.right_mem.clear();
    }

    fn record_candidate(&mut self, ble_addr: u64, rssi: i16, now_ms: u64) -> CandidateAddr {
        self.candidates
            .retain(|_, c| now_ms.saturating_sub(c.last_seen_ms) <= CANDIDATE_RETENTION_MS);

        let entry = self
            .candidates
            .entry(ble_addr)
            .and_modify(|c| {
                if now_ms.saturating_sub(c.last_seen_ms) > CANDIDATE_RETENTION_MS {
                    c.ema_rssi = f32::from(rssi);
                    c.first_seen_ms = now_ms;
                    c.frame_count = 1;
                } else {
                    c.ema_rssi = 0.4 * f32::from(rssi) + 0.6 * c.ema_rssi;
                    c.frame_count = c.frame_count.saturating_add(1);
                }
                c.last_seen_ms = now_ms;
            })
            .or_insert(CandidateAddr {
                ema_rssi: f32::from(rssi),
                first_seen_ms: now_ms,
                last_seen_ms: now_ms,
                frame_count: 1,
            });
        *entry
    }

    fn is_within_strongest_margin(&self, ble_addr: u64, now_ms: u64, margin_db: f32) -> bool {
        let Some(target) = self.candidates.get(&ble_addr) else {
            return false;
        };
        for (&other_addr, other) in &self.candidates {
            if other_addr == ble_addr {
                continue;
            }
            if now_ms.saturating_sub(other.last_seen_ms) <= CANDIDATE_TTL_MS
                && other.ema_rssi > target.ema_rssi + margin_db
            {
                return false;
            }
        }
        true
    }

    fn is_strongest_recent(&self, ble_addr: u64, now_ms: u64) -> bool {
        self.is_within_strongest_margin(ble_addr, now_ms, 1.5)
    }

    fn passes_battery_continuity(
        &self,
        packet: &ParsedApplePacket,
        candidate_ema_rssi: f32,
        now_ms: u64,
    ) -> bool {
        let Some(prev) = self.last_verified_battery else {
            return true;
        };
        let elapsed_ms = now_ms.saturating_sub(prev.seen_ms);
        if elapsed_ms > BATTERY_CONTINUITY_WINDOW_MS {
            return true;
        }
        // Allow gradual real-world discharge/fast-charge over multi-minute spans while
        // still blocking sudden neighbor jumps (e.g. 90% -> 20%).
        let max_drop: u8 = if elapsed_ms <= 120_000 {
            MAX_CONTINUITY_BATTERY_DELTA
        } else {
            MAX_CONTINUITY_BATTERY_DELTA
                .saturating_add(((elapsed_ms - 120_000) / 180_000) as u8 * 10)
                .min(30)
        };
        let max_rise: u8 = if elapsed_ms <= 60_000 {
            MAX_CONTINUITY_BATTERY_DELTA
        } else {
            MAX_CONTINUITY_BATTERY_DELTA
                .saturating_add(((elapsed_ms - 60_000) / 120_000) as u8 * 10)
                .min(30)
        };

        let reading_ok = |a: u8, b: u8| -> bool {
            if b >= a {
                (b - a) <= max_rise
            } else {
                (a - b) <= max_drop
            }
        };

        if let (Some(a), Some(b)) = (prev.left, packet.left.level) {
            if !reading_ok(a, b) {
                return false;
            }
        }
        if let (Some(a), Some(b)) = (prev.right, packet.right.level) {
            if !reading_ok(a, b) {
                return false;
            }
        }
        // If user's owned headset recently reported both earbuds, block a distant single-bud-only
        // neighbor (e.g. L:-- R:50% at -62 dBm) from hijacking the session on a quiet gap.
        let prev_had_both = prev.left.is_some() && prev.right.is_some();
        let next_missing_one = packet.left.level.is_none() || packet.right.level.is_none();
        if prev_had_both && next_missing_one && candidate_ema_rssi < CLOSE_OWNED_MIN_RSSI {
            return false;
        }
        true
    }

    fn update_verified_battery(&mut self, packet: &ParsedApplePacket, now_ms: u64) {
        if packet.left.level.is_some() || packet.right.level.is_some() {
            let prev = self.last_verified_battery;
            self.last_verified_battery = Some(VerifiedBattery {
                left: packet.left.level.or_else(|| prev.and_then(|p| p.left)),
                right: packet.right.level.or_else(|| prev.and_then(|p| p.right)),
                seen_ms: now_ms,
            });
        }
    }
}

#[derive(Debug, Clone)]
struct RecentUnpairedPacket {
    ble_addr: u64,
    packet: ParsedApplePacket,
    rssi: i16,
    seen_ms: u64,
}

#[derive(Debug, Default)]
pub struct DeviceTracker {
    current: Option<PodsSnapshot>,
    sessions_by_model: HashMap<u16, ModelSession>,
    known_paired_macs: HashSet<String>,
    known_connected_apple: HashSet<String>,
    known_connected_generic: HashSet<String>,
    recent_unpaired_open_case: HashMap<u16, RecentUnpairedPacket>,
    case_cache_by_mac: HashMap<String, CachedCaseBattery>,
    last_persisted_case: HashMap<String, (u8, u64)>,
    fast_sync_until_ms: u64,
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
        case_cached: false,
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

    pub fn seed_case_cache(&mut self, cache: HashMap<String, CachedCaseBattery>) {
        self.last_persisted_case = cache
            .iter()
            .map(|(mac, entry)| (mac.clone(), (entry.level, entry.recorded_at_ms)))
            .collect();
        self.case_cache_by_mac = cache;
    }

    pub fn export_case_cache(&self) -> HashMap<String, CachedCaseBattery> {
        self.case_cache_by_mac.clone()
    }

    pub fn snapshot(&self, now_ms: u64) -> Option<PodsSnapshot> {
        let mut snap = self.current.clone()?;
        let is_connected_apple = snap.model_id != 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_apple.contains(mac));
        let is_connected_generic = snap.model_id == 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_generic.contains(mac));

        if now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            if is_connected_apple || is_connected_generic {
                // Connected headsets often throttle BLE beacons while streaming audio;
                // keep showing the last known battery instead of wiping to blank.
                snap.is_live = false;
                return Some(snap);
            }
            return None;
        }
        Some(snap)
    }

    pub fn last_seen_age_ms(&self, now_ms: u64) -> Option<u64> {
        self.current
            .as_ref()
            .map(|snap| now_ms.saturating_sub(snap.last_seen_ms))
    }

    /// Seeds already-connected third-party Bluetooth headphones and known paired Apple MACs at startup
    /// without triggering an unsolicited popup.
    pub fn seed_connected_generic(&mut self, paired_devices: &[PairedAppleDevice], now_ms: u64) {
        self.known_paired_macs = paired_devices
            .iter()
            .filter(|d| d.is_apple)
            .map(|d| d.mac.clone())
            .collect();
        self.known_connected_apple = paired_devices
            .iter()
            .filter(|d| d.is_apple && d.connected)
            .map(|d| d.mac.clone())
            .collect();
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

    /// Synchronizes Classic Bluetooth connection transitions for paired Apple headsets.
    ///
    /// When AirPods close their lid, they typically drop the Bluetooth connection before a
    /// `closed` BLE packet reaches Windows. Resetting `lid_state` and stale BLE address locks
    /// on disconnect (mirroring `AirPodsDesktop::LidTracker::Reset`) ensures the next lid open
    /// always triggers a fresh popup immediately.
    pub fn sync_apple_connections(
        &mut self,
        paired_devices: &[PairedAppleDevice],
    ) -> AppleConnectionDelta {
        let next_connected: HashSet<String> = paired_devices
            .iter()
            .filter(|d| d.is_apple && d.connected)
            .map(|d| d.mac.clone())
            .collect();

        let mut newly_connected_models = Vec::new();
        let mut newly_disconnected_models = Vec::new();

        for dev in paired_devices.iter().filter(|d| d.is_apple && d.model_id != 0) {
            let was_connected = self.known_connected_apple.contains(&dev.mac);
            if dev.connected && !was_connected {
                newly_connected_models.push(dev.model_id);
            } else if !dev.connected && was_connected {
                newly_disconnected_models.push(dev.model_id);
            }
        }

        self.known_connected_apple = next_connected;

        for model_id in newly_disconnected_models {
            let still_connected = paired_devices
                .iter()
                .any(|d| d.is_apple && d.model_id == model_id && d.connected);
            if !still_connected {
                if let Some(session) = self.sessions_by_model.get_mut(&model_id) {
                    session.lid_state = LidState::Unknown;
                    session.pending_open = None;
                    session.locked = None;
                    session.clear_bud_memory();
                }
            }
        }

        AppleConnectionDelta {
            newly_connected_models,
            any_apple_connected: !self.known_connected_apple.is_empty(),
        }
    }

    /// Opens a brief fast-sync window (e.g. right after pairing, connecting, panel open, or
    /// manual refresh) so the very next valid BLE frame locks and displays immediately.
    /// When `force_unlock` is true (explicit manual refresh), unconditionally clears stale
    /// BLE address locks so rotated RPAs or peer-bud broadcasts are accepted on frame 1.
    pub fn trigger_fast_sync(&mut self, now_ms: u64) {
        self.trigger_fast_sync_with_unlock(now_ms, false);
    }

    pub fn trigger_manual_refresh(&mut self, now_ms: u64) {
        self.trigger_fast_sync_with_unlock(now_ms, true);
    }

    fn trigger_fast_sync_with_unlock(&mut self, now_ms: u64, force_unlock: bool) {
        self.fast_sync_until_ms = now_ms.saturating_add(FAST_SYNC_WINDOW_MS);
        let is_empty_or_stale = self
            .current
            .as_ref()
            .is_none_or(|snap| now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS);
        if force_unlock || is_empty_or_stale {
            for session in self.sessions_by_model.values_mut() {
                session.locked = None;
                session.last_verified_battery = None;
                if force_unlock {
                    session.clear_bud_memory();
                }
                session
                    .candidates
                    .retain(|_, c| now_ms.saturating_sub(c.last_seen_ms) <= CANDIDATE_TTL_MS);
            }
        }
    }

    /// When a brand-new Apple headset appears in `paired_devices` (e.g. right after initial pairing
    /// or once Windows finishes resolving VID/PID), immediately replays any open-case BLE packet
    /// captured during the pairing flow so L/R/Case battery renders instantaneously with zero wait.
    pub fn hydrate_newly_paired(
        &mut self,
        paired_devices: &[PairedAppleDevice],
        now_ms: u64,
        settings: &AppSettings,
    ) -> Option<TrackerDecision> {
        self.recent_unpaired_open_case
            .retain(|_, p| now_ms.saturating_sub(p.seen_ms) <= RECENT_UNPAIRED_TTL_MS);

        let newly_paired_apple: Vec<&PairedAppleDevice> = paired_devices
            .iter()
            .filter(|d| d.is_apple && !self.known_paired_macs.contains(&d.mac))
            .collect();

        self.known_paired_macs = paired_devices
            .iter()
            .filter(|d| d.is_apple)
            .map(|d| d.mac.clone())
            .collect();

        for dev in newly_paired_apple {
            // Clear any leftover session lock from a prior pairing of the same model.
            self.sessions_by_model.remove(&dev.model_id);
            if let Some(recent) = self.recent_unpaired_open_case.remove(&dev.model_id) {
                if now_ms.saturating_sub(recent.seen_ms) <= RECENT_UNPAIRED_TTL_MS {
                    let prev_fast_sync = self.fast_sync_until_ms;
                    self.fast_sync_until_ms = now_ms.saturating_add(FAST_SYNC_WINDOW_MS);
                    // Ensure newly paired open-case beacon is accepted even before Windows finishes
                    // transitioning the device to connected=true or at desk distance (-65 dBm).
                    let replay_rssi = recent.rssi.max(CLOSE_CASE_LOCK_MIN_RSSI);
                    let mut decision = self.ingest(
                        recent.ble_addr,
                        recent.packet,
                        replay_rssi,
                        now_ms,
                        settings,
                        paired_devices,
                    );
                    if decision.is_none() {
                        self.fast_sync_until_ms = prev_fast_sync;
                        continue;
                    }
                    let d = decision.as_mut().unwrap();
                    d.snapshot.rssi = recent.rssi;
                    // Initial hydration right after pairing updates the panel cleanly without a duplicate popup.
                    d.should_popup = false;
                    if let Some(session) = self.sessions_by_model.get_mut(&dev.model_id) {
                        session.lid_state = LidState::Open {
                            lid_counter: d.snapshot.lid_counter,
                        };
                        session.last_lid_open_ms = now_ms;
                        session.pending_open = None;
                    }
                    return decision;
                }
            }
        }

        None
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
                case_cache_dirty: false,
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
                            case_cache_dirty: false,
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
                        case_cache_dirty: false,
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
                    case_cache_dirty: false,
                });
            }
        }

        GenericSyncOutcome::NoChange
    }

    /// Processes an incoming BLE advertisement packet and returns an updated snapshot plus
    /// whether the popup window should be triggered.
    ///
    /// Anti-stranger, anti-crosstalk & anti-false-popup rules:
    /// 1. Only accept packets whose `model_id` exists in paired Apple devices.
    /// 2. If the paired device is currently DISCONNECTED from Windows, ignore earbud-only /
    ///    weak packets; only accept a close-range open-case packet with valid case battery.
    /// 3. Track transmitters by BLE `ble_addr` (`BluetoothAddress`), locking onto the owned
    ///    transmitter via close-range open-case confirmation or strongest-RSSI election so a
    ///    colleague wearing the same AirPods model nearby never causes jumping/flickering.
    /// 4. Enforce a battery continuity guard (rejecting sudden >= 30% jumps from a different
    ///    BLE address without a close-range open-case confirmation).
    /// 5. Require an explicit lid-open transition confirmed by 2 consecutive frames + cooldown.
    pub fn ingest(
        &mut self,
        ble_addr: u64,
        mut packet: ParsedApplePacket,
        rssi: i16,
        now_ms: u64,
        settings: &AppSettings,
        paired_devices: &[PairedAppleDevice],
    ) -> Option<TrackerDecision> {
        let has_valid_case_open =
            !packet.is_single_unit && packet.lid_open && packet.case.level.is_some();

        let matching_paired: Vec<&PairedAppleDevice> = paired_devices
            .iter()
            .filter(|d| d.is_apple && d.model_id == packet.model_id)
            .collect();
        if matching_paired.is_empty() {
            // Silently remember open-case pairing beacons for 60s (never shown while
            // unpaired) so the moment pairing finishes we can display L/R/Case battery immediately.
            if has_valid_case_open && rssi >= UNPAIRED_CACHE_MIN_RSSI {
                self.recent_unpaired_open_case
                    .retain(|_, p| now_ms.saturating_sub(p.seen_ms) <= RECENT_UNPAIRED_TTL_MS);
                let replace = match self.recent_unpaired_open_case.get(&packet.model_id) {
                    None => true,
                    Some(prev) => {
                        rssi >= prev.rssi
                            || prev.ble_addr == ble_addr
                            || now_ms.saturating_sub(prev.seen_ms) > 5_000
                    }
                };
                if replace {
                    self.recent_unpaired_open_case.insert(
                        packet.model_id,
                        RecentUnpairedPacket {
                            ble_addr,
                            packet,
                            rssi,
                            seen_ms: now_ms,
                        },
                    );
                }
            }
            return None;
        }

        if let Some(locked_id) = settings.locked_model_id {
            if packet.model_id != locked_id {
                trace_reject(ble_addr, packet.model_id, rssi, now_ms, "locked_model_mismatch");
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

        if rssi < settings.rssi_threshold {
            trace_reject(ble_addr, packet.model_id, rssi, now_ms, "below_rssi_threshold");
            return None;
        }
        if !is_connected && !has_valid_case_open {
            // Device is NOT connected to this PC: ignore earbud-only packets (strangers wearing
            // the same AirPods model have `case.level == None`), while honoring the user's
            // configured `rssi_threshold` for genuine open-case packets.
            trace_reject(ble_addr, packet.model_id, rssi, now_ms, "disconnected_no_open_case");
            return None;
        }

        let model_id = packet.model_id;
        let in_fast_sync = now_ms <= self.fast_sync_until_ms;
        let waiting_for_battery = self
            .current
            .as_ref()
            .is_none_or(|snap| now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS);
        let current_missing_bud = self.current.as_ref().is_some_and(|snap| {
            snap.model_id == model_id
                && !snap.is_single_unit
                && (snap.left.level.is_none() || snap.right.level.is_none())
        });
        let session = self.sessions_by_model.entry(model_id).or_default();
        let candidate = session.record_candidate(ble_addr, rssi, now_ms);
        let strongest_recent = session.is_strongest_recent(ble_addr, now_ms);
        // Any open-case broadcast from the strongest nearby transmitter within `settings.rssi_threshold`
        // qualifies to establish or refresh a case-verified lock (blocking weaker distant strangers).
        let is_close_case_open = has_valid_case_open
            && strongest_recent
            && (rssi >= CLOSE_CASE_LOCK_MIN_RSSI
                || !is_connected
                || waiting_for_battery
                || in_fast_sync
                || candidate.frame_count >= 2);

        let accepted_transmitter = match session.locked {
            Some(mut locked) if locked.ble_addr == ble_addr => {
                locked.last_seen_ms = now_ms;
                locked.ema_rssi = 0.35 * f32::from(rssi) + 0.65 * locked.ema_rssi;
                locked.case_verified |= is_close_case_open;
                session.locked = Some(locked);
                true
            }
            Some(locked) => {
                let locked_still_active = now_ms.saturating_sub(locked.last_seen_ms) <= ADDR_HOLD_MS;
                let locked_recently_active =
                    now_ms.saturating_sub(locked.last_seen_ms) <= DUAL_BUD_PARTIAL_LOCK_HOLD_MS;
                // AirPods Pro 2 charging case and opposite bud frequently broadcast from a distinct
                // BLE RPA. Allow a strongest-nearby open-case broadcast to take over cleanly while
                // keeping weaker neighbors locked out.
                let can_override_case = is_close_case_open
                    && (rssi >= CLOSE_CASE_LOCK_MIN_RSSI
                        || waiting_for_battery
                        || in_fast_sync
                        || !locked.case_verified
                        || session.pending_open.is_some()
                        || candidate.frame_count >= 2);
                // During an unverified RPA handoff, a previously close headset does not suddenly
                // jump >= 12 dB weaker to office-neighbor distance.
                let passes_rssi_handoff = locked.ema_rssi < CLOSE_OWNED_MIN_RSSI
                    || candidate.ema_rssi >= locked.ema_rssi - MAX_HANDOFF_RSSI_DROP_DB;
                let incoming_has_both_buds =
                    !packet.is_single_unit && packet.left.level.is_some() && packet.right.level.is_some();
                let incoming_missing_one =
                    !packet.is_single_unit && (packet.left.level.is_none() || packet.right.level.is_none());
                let prev_had_both_recent = session.last_verified_battery.is_some_and(|b| {
                    b.left.is_some()
                        && b.right.is_some()
                        && now_ms.saturating_sub(b.seen_ms) <= STALE_TIMEOUT_MS
                });
                // Prevent a partial single-bud frame from another RPA from hijacking an actively
                // tracked dual-bud session and causing a spurious `--` on the missing side.
                let block_partial_takeover = locked_recently_active
                    && prev_had_both_recent
                    && incoming_missing_one
                    && !has_valid_case_open;
                // Conversely, if the current session is missing one bud (or debouncing a missing
                // bud), allow a complete dual-bud report from the peer RPA to recover immediately
                // even if its RSSI trails the partial-bud RPA by a few dB.
                let session_missing_bud = current_missing_bud
                    || session.left_mem.is_currently_missing()
                    || session.right_mem.is_currently_missing();
                let complete_bud_recovery = incoming_has_both_buds
                    && session_missing_bud
                    && passes_rssi_handoff
                    && session.passes_battery_continuity(&packet, candidate.ema_rssi, now_ms)
                    && session.is_within_strongest_margin(
                        ble_addr,
                        now_ms,
                        COMPLETE_RECOVERY_RSSI_MARGIN_DB,
                    );
                // When the user puts earbuds back into the charging case (or closes the lid),
                // the case BLE RPA broadcasts live case + charging telemetry that can trail the
                // just-worn earbud RPA by 2-5 dB. Allow seamless handoff within 6 dB when battery
                // continuity holds so charging status updates immediately instead of self-blocking.
                let has_live_case = !packet.is_single_unit && packet.case.level.is_some();
                let case_insert_handoff = has_live_case
                    && passes_rssi_handoff
                    && session.passes_battery_continuity(&packet, candidate.ema_rssi, now_ms)
                    && session.is_within_strongest_margin(
                        ble_addr,
                        now_ms,
                        COMPLETE_RECOVERY_RSSI_MARGIN_DB,
                    );
                // AirPods switch between Left/Right BLE modules and rotate RPAs every ~15 min.
                // If battery readings are continuous and proximity is plausible, seamlessly hand
                // off on frame 1 (matching AirPodsDesktop) instead of freezing 45s.
                let seamless_rpa_handoff = complete_bud_recovery
                    || case_insert_handoff
                    || (!block_partial_takeover
                        && passes_rssi_handoff
                        && session.passes_battery_continuity(&packet, candidate.ema_rssi, now_ms)
                        && strongest_recent);
                // A clearly stronger complete report (+8 dB with both buds or valid case) can
                // immediately preempt an unverified weaker startup choice (matching AirPodsDesktop).
                let is_complete_report = has_valid_case_open
                    || packet.is_single_unit
                    || incoming_has_both_buds;
                let can_preempt_weak_lock = !locked.case_verified
                    && is_complete_report
                    && candidate.ema_rssi >= locked.ema_rssi + STRONGER_PREEMPT_DELTA_DB
                    && strongest_recent;

                if locked_still_active {
                    if can_override_case {
                        session.locked = Some(LockedAddr {
                            ble_addr,
                            last_seen_ms: now_ms,
                            ema_rssi: candidate.ema_rssi,
                            case_verified: true,
                        });
                        session.last_verified_battery = None;
                        session.clear_bud_memory();
                        true
                    } else if can_preempt_weak_lock {
                        session.locked = Some(LockedAddr {
                            ble_addr,
                            last_seen_ms: now_ms,
                            ema_rssi: candidate.ema_rssi,
                            case_verified: false,
                        });
                        session.last_verified_battery = None;
                        session.clear_bud_memory();
                        true
                    } else if seamless_rpa_handoff {
                        session.locked = Some(LockedAddr {
                            ble_addr,
                            last_seen_ms: now_ms,
                            ema_rssi: candidate.ema_rssi,
                            case_verified: locked.case_verified,
                        });
                        true
                    } else {
                        false
                    }
                } else if is_close_case_open {
                    session.locked = Some(LockedAddr {
                        ble_addr,
                        last_seen_ms: now_ms,
                        ema_rssi: candidate.ema_rssi,
                        case_verified: true,
                    });
                    session.last_verified_battery = None;
                    session.clear_bud_memory();
                    true
                } else if can_preempt_weak_lock {
                    session.locked = Some(LockedAddr {
                        ble_addr,
                        last_seen_ms: now_ms,
                        ema_rssi: candidate.ema_rssi,
                        case_verified: false,
                    });
                    session.last_verified_battery = None;
                    session.clear_bud_memory();
                    true
                } else if seamless_rpa_handoff {
                    // Seamless handoff after BLE RPA rotation (consistent battery + proximity + strongest signal).
                    session.locked = Some(LockedAddr {
                        ble_addr,
                        last_seen_ms: now_ms,
                        ema_rssi: candidate.ema_rssi,
                        case_verified: false,
                    });
                    true
                } else {
                    false
                }
            }
            None => {
                if is_close_case_open {
                    session.locked = Some(LockedAddr {
                        ble_addr,
                        last_seen_ms: now_ms,
                        ema_rssi: candidate.ema_rssi,
                        case_verified: true,
                    });
                    session.last_verified_battery = None;
                    session.clear_bud_memory();
                    true
                } else if !session.passes_battery_continuity(&packet, candidate.ema_rssi, now_ms) {
                    false
                } else {
                    // AirPodsDesktop-style immediate frame-1 display:
                    // - Complete reports (both earbuds or single-unit) and explicit fast-sync /
                    //   manual refresh frames lock IMMEDIATELY on frame 1 so the user never stares
                    //   at a blank "syncing..." spinner; if a closer +8 dB headset arrives later,
                    //   `can_preempt_weak_lock` replaces it seamlessly on frame 1.
                    // - Only a weak distant single-bud-only packet (< -58 dBm, one bud missing)
                    //   outside fast-sync waits briefly (2 frames / 2.5s) to avoid locking onto a
                    //   distant colleague wearing a single earbud.
                    let is_weak_single_bud = !packet.is_single_unit
                        && (packet.left.level.is_none() || packet.right.level.is_none())
                        && candidate.ema_rssi < WEAK_SINGLE_BUD_RSSI;
                    let election_ready = if in_fast_sync || !is_weak_single_bud {
                        true
                    } else {
                        candidate.frame_count >= 2
                            && now_ms.saturating_sub(candidate.first_seen_ms)
                                >= WEAK_SINGLE_BUD_WAIT_MS
                    };
                    if election_ready && strongest_recent {
                        session.locked = Some(LockedAddr {
                            ble_addr,
                            last_seen_ms: now_ms,
                            ema_rssi: candidate.ema_rssi,
                            case_verified: false,
                        });
                        true
                    } else {
                        false
                    }
                }
            }
        };

        if !accepted_transmitter {
            trace_reject(ble_addr, model_id, rssi, now_ms, "transmitter_election_or_continuity_rejected");
            return None;
        }

        session.update_verified_battery(&packet, now_ms);

        if !preferred_name.is_empty() {
            packet.model_name = preferred_name.to_string();
        }

        // Model-level LidTracker (immune to rotating BLE RPAs & L/R alternating broadcasts):
        // If no open-case frame arrived for LID_SILENCE_RESET_MS, treat the lid as Unknown so
        // reopening the case after a quiet period always triggers a popup.
        if matches!(session.lid_state, LidState::Open { .. })
            && now_ms.saturating_sub(session.last_lid_open_ms) > LID_SILENCE_RESET_MS
        {
            session.lid_state = LidState::Unknown;
            session.pending_open = None;
        }

        let confirmed_open_edge = if !has_valid_case_open {
            if !packet.is_single_unit {
                session.lid_state = if packet.lid_open {
                    LidState::Unobservable
                } else {
                    LidState::Closed
                };
            }
            session.pending_open = None;
            false
        } else {
            session.last_lid_open_ms = now_ms;
            let is_transition = match session.lid_state {
                LidState::Unknown | LidState::Closed | LidState::Unobservable => true,
                LidState::Open { lid_counter } => lid_counter != packet.lid_counter,
            };

            if is_transition {
                match session.pending_open {
                    Some(pending)
                        if pending.lid_counter == packet.lid_counter
                            && now_ms.saturating_sub(pending.first_seen_ms)
                                <= CONFIRM_WINDOW_MS =>
                    {
                        session.lid_state = LidState::Open {
                            lid_counter: packet.lid_counter,
                        };
                        session.pending_open = None;
                        true
                    }
                    _ => {
                        session.pending_open = Some(PendingOpen {
                            lid_counter: packet.lid_counter,
                            first_seen_ms: now_ms,
                        });
                        false
                    }
                }
            } else {
                session.pending_open = None;
                false
            }
        };

        // Stabilize transient single-bud `0x0F` (`None`) dropouts AFTER all anti-stranger and
        // lid-open checks have run on the raw BLE packet, so a single brief missing-bud frame
        // never flashes `--` while genuine single-earbud usage still converges cleanly.
        let (stabilized_left, stabilized_right) = if !packet.is_single_unit {
            (
                session.left_mem.stabilize(packet.left, now_ms),
                session.right_mem.stabilize(packet.right, now_ms),
            )
        } else {
            (packet.left, packet.right)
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

        let mut snapshot = PodsSnapshot::from_packet(packet, preferred_mac.clone(), rssi, now_ms);
        snapshot.left = stabilized_left;
        snapshot.right = stabilized_right;
        let mut case_cache_dirty = false;

        // Apply last-known case battery cache ONLY after all anti-stranger & lid-open logic
        // has completed on the raw BLE packet, so cached values never trigger false popups.
        if !snapshot.is_single_unit {
            if let Some(mac) = preferred_mac {
                if let Some(live_case_level) = snapshot.case.level.filter(|&lvl| lvl <= 100) {
                    let entry = CachedCaseBattery {
                        level: live_case_level,
                        recorded_at_ms: now_ms,
                    };
                    self.case_cache_by_mac.insert(mac.clone(), entry);
                    let should_persist = match self.last_persisted_case.get(&mac) {
                        None => true,
                        Some(&(prev_lvl, prev_ms)) => {
                            prev_lvl != live_case_level
                                || now_ms.saturating_sub(prev_ms) >= CASE_PERSIST_REFRESH_MS
                        }
                    };
                    if should_persist {
                        self.last_persisted_case
                            .insert(mac, (live_case_level, now_ms));
                        case_cache_dirty = true;
                    }
                } else if let Some(&cached) = self.case_cache_by_mac.get(&mac) {
                    if cached.is_valid_at(now_ms) {
                        snapshot.case = BatteryReading {
                            level: Some(cached.level),
                            charging: false,
                        };
                        snapshot.case_cached = true;
                    } else {
                        self.case_cache_by_mac.remove(&mac);
                        self.last_persisted_case.remove(&mac);
                        case_cache_dirty = true;
                    }
                }
            }
        }

        self.current = Some(snapshot.clone());

        if crate::ble::trace::is_enabled() {
            #[derive(serde::Serialize)]
            #[serde(rename_all = "camelCase")]
            struct AcceptTrace {
                ts: u64,
                kind: &'static str,
                ble_addr: String,
                rssi: i16,
                is_connected: bool,
                in_fast_sync: bool,
                left: Option<u8>,
                left_chg: bool,
                right: Option<u8>,
                right_chg: bool,
                case: Option<u8>,
                case_cached: bool,
                lid_open: bool,
                should_popup: bool,
            }
            crate::ble::trace::record(&AcceptTrace {
                ts: now_ms,
                kind: "tracker_accept",
                ble_addr: format!("{ble_addr:012X}"),
                rssi,
                is_connected,
                in_fast_sync,
                left: snapshot.left.level,
                left_chg: snapshot.left.charging,
                right: snapshot.right.level,
                right_chg: snapshot.right.charging,
                case: snapshot.case.level,
                case_cached: snapshot.case_cached,
                lid_open: snapshot.lid_open,
                should_popup,
            });
        }

        Some(TrackerDecision {
            snapshot,
            should_popup,
            case_cache_dirty,
        })
    }

    /// Records an explicit user-triggered disconnect so a nearby open-case BLE packet
    /// does not immediately trigger a surprise popup right after disconnecting.
    pub fn record_manual_disconnect(&mut self, now_ms: u64) {
        self.last_popup_ms = Some(now_ms);
    }

    /// Clears the active snapshot once `STALE_TIMEOUT_MS` elapses without packets for
    /// DISCONNECTED devices. Connected headsets retain their last known battery snapshot
    /// (never wiping back to "waiting for battery" during quiet audio playback intervals).
    /// Returns `true` only on the transition from active -> empty so callers emit once.
    pub fn expire_stale(&mut self, now_ms: u64) -> bool {
        let Some(snap) = self.current.as_ref() else {
            return false;
        };
        let is_connected_apple = snap.model_id != 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_apple.contains(mac));
        let is_connected_generic = snap.model_id == 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_generic.contains(mac));
        if is_connected_apple || is_connected_generic {
            return false;
        }
        if now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS {
            self.current = None;
            for session in self.sessions_by_model.values_mut() {
                session.lid_state = LidState::Unknown;
                session.pending_open = None;
                session.clear_bud_memory();
            }
            return true;
        }
        false
    }

    /// Transitions a connected headset's cached snapshot from `is_live = true` to `false` once
    /// `STALE_TIMEOUT_MS` passes without fresh BLE beacons, returning the updated snapshot once
    /// so the UI live-dot accurately reflects telemetry freshness.
    pub fn mark_connected_stale_if_needed(&mut self, now_ms: u64) -> Option<PodsSnapshot> {
        let snap = self.current.as_mut()?;
        if !snap.is_live {
            return None;
        }
        let is_connected_apple = snap.model_id != 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_apple.contains(mac));
        let is_connected_generic = snap.model_id == 0
            && snap
                .mac
                .as_ref()
                .is_some_and(|mac| self.known_connected_generic.contains(mac));
        if (is_connected_apple || is_connected_generic)
            && now_ms.saturating_sub(snap.last_seen_ms) > STALE_TIMEOUT_MS
        {
            snap.is_live = false;
            return Some(snap.clone());
        }
        None
    }

    /// Clears current snapshot, stale model locks, and cached case batteries for devices no longer
    /// in `paired_devices`. Returns `(snapshot_pruned, case_cache_dirty)`.
    pub fn prune_unpaired(&mut self, paired_devices: &[PairedAppleDevice]) -> (bool, bool) {
        let paired_macs: HashSet<&str> = paired_devices.iter().map(|d| d.mac.as_str()).collect();
        let paired_apple_models: HashSet<u16> = paired_devices
            .iter()
            .filter(|d| d.is_apple && d.model_id != 0)
            .map(|d| d.model_id)
            .collect();
        self.sessions_by_model
            .retain(|model_id, _| paired_apple_models.contains(model_id));
        self.known_paired_macs
            .retain(|mac| paired_macs.contains(mac.as_str()));

        let prev_len = self.case_cache_by_mac.len();
        self.case_cache_by_mac
            .retain(|mac, _| paired_macs.contains(mac.as_str()));
        self.last_persisted_case
            .retain(|mac, _| paired_macs.contains(mac.as_str()));
        let cache_dirty = self.case_cache_by_mac.len() != prev_len;

        let Some(snap) = self.current.as_ref() else {
            return (false, cache_dirty);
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
            return (true, cache_dirty);
        }
        (false, cache_dirty)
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
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", false)]);

        // Reproduces neighbor wearing same AirPods Pro 2 model (left=40%, no case, -63 dBm)
        let mut stranger_earbud = sample_packet(0x2420, true, 1);
        stranger_earbud.left.level = Some(40);
        stranger_earbud.right = BatteryReading::UNAVAILABLE;
        stranger_earbud.case = BatteryReading::UNAVAILABLE;

        assert!(tracker
            .ingest(0xBBBB, stranger_earbud, -63, 1_000, &settings, &paired)
            .is_none());
        assert!(tracker.snapshot(1_000).is_none());

        // Even with case battery, a packet weaker than user's rssi_threshold (-70 < -65 dBm) is ignored
        assert!(tracker
            .ingest(0xBBBB, sample_packet(0x2420, true, 1), -70, 1_500, &settings, &paired)
            .is_none());
    }

    #[test]
    fn allows_close_open_case_popup_even_before_windows_connects() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", false)]);

        // User opens their own charging case right beside PC (-48 dBm, valid case battery)
        let d1 = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 2), -48, 1_000, &settings, &paired)
            .expect("close open case accepted");
        assert!(!d1.should_popup);
        assert_eq!(d1.snapshot.model_name, "我的AirPods Pro");
        assert_eq!(d1.snapshot.mac.as_deref(), Some("40B3FA120900"));

        let d2 = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 2), -48, 1_150, &settings, &paired)
            .expect("confirmed on 2nd frame");
        assert!(d2.should_popup);
    }

    #[test]
    fn accepts_connected_headset_and_ignores_unpaired_models() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        assert!(tracker
            .ingest(0xAAAA, sample_packet(0x1420, true, 1), -50, 1_000, &settings, &paired)
            .is_none());

        // AirPodsDesktop-style immediate frame-1 display for connected paired complete reports!
        let d = tracker
            .ingest(0xAAAA, sample_packet(0x2420, false, 1), -48, 1_200, &settings, &paired)
            .expect("connected paired device displays immediately on frame 1");
        assert_eq!(d.snapshot.model_name, "我的AirPods Pro");
        assert!(!d.should_popup);
    }

    #[test]
    fn blocks_neighbor_same_model_crosstalk_while_connected() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        // User's own AirPods Pro (0xAAAA) locks via close open-case (90% / 80% / 70%)
        let own = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 1), -46, 1_000, &settings, &paired)
            .expect("own headset locked");
        assert_eq!(own.snapshot.left.level, Some(90));

        // Neighbor wearing same model (0xBBBB) at -52 dBm with 20%/20%/-- must be rejected!
        let mut neighbor = sample_packet(0x2420, true, 3);
        neighbor.left.level = Some(20);
        neighbor.right.level = Some(20);
        neighbor.case = BatteryReading::UNAVAILABLE;

        assert!(tracker
            .ingest(0xBBBB, neighbor.clone(), -52, 2_000, &settings, &paired)
            .is_none());
        assert!(tracker
            .ingest(0xBBBB, neighbor.clone(), -52, 3_500, &settings, &paired)
            .is_none());
        assert_eq!(tracker.snapshot(3_500).unwrap().left.level, Some(90));

        // Even after user's headset is quiet for 50s (past ADDR_HOLD_MS), battery continuity
        // rejects neighbor's impossible 90% -> 20% jump!
        assert!(tracker
            .ingest(0xBBBB, neighbor.clone(), -52, 51_000, &settings, &paired)
            .is_none());
        assert!(tracker
            .ingest(0xBBBB, neighbor, -52, 53_000, &settings, &paired)
            .is_none());

        // When user's own headset rotates its BLE RPA (0xAAAA -> 0xCCCC) with continuous battery (80%/80%)
        // and similar proximity (-47 dBm), tracker seamlessly hands off on frame 1!
        let mut rotated = sample_packet(0x2420, false, 1);
        rotated.left.level = Some(80);
        rotated.right.level = Some(80);
        rotated.case = BatteryReading::UNAVAILABLE;
        let handed_off = tracker
            .ingest(0xCCCC, rotated, -47, 54_000, &settings, &paired)
            .expect("RPA rotation with continuous battery accepted immediately on frame 1");
        assert_eq!(handed_off.snapshot.left.level, Some(80));
    }

    #[test]
    fn closer_owned_headset_preempts_weak_neighbor_and_blocks_distant_single_bud_hijack() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        let mut neighbor = sample_packet(0x2420, false, 1);
        neighbor.left = BatteryReading::UNAVAILABLE;
        neighbor.right.level = Some(50);
        neighbor.case = BatteryReading::UNAVAILABLE;

        // Distant single-bud neighbor (-62 dBm) waits briefly (2 frames / 2.5s) before weak lock
        assert!(tracker
            .ingest(0xBBBB, neighbor.clone(), -62, 1_000, &settings, &paired)
            .is_none());
        let weak_lock = tracker
            .ingest(0xBBBB, neighbor.clone(), -62, 3_600, &settings, &paired)
            .expect("weak sole candidate eventually locks after brief wait");
        assert_eq!(weak_lock.snapshot.right.level, Some(50));

        // User's own AirPods Pro right at desk (-42 dBm, L:70% R:70%) preempts weak -62 dBm lock on frame 1!
        let mut own = sample_packet(0x2420, false, 1);
        own.left.level = Some(70);
        own.right.level = Some(70);
        own.case = BatteryReading::UNAVAILABLE;
        let preempted = tracker
            .ingest(0xAAAA, own, -42, 4_000, &settings, &paired)
            .expect("closer -42 dBm complete headset preempts unverified -62 dBm lock on frame 1");
        assert_eq!(preempted.snapshot.left.level, Some(70));
        assert_eq!(preempted.snapshot.right.level, Some(70));

        // Even 55s later (past ADDR_HOLD_MS), the distant -62 dBm neighbor (L:-- R:50%) MUST NOT hijack back!
        assert!(tracker
            .ingest(0xBBBB, neighbor.clone(), -62, 65_000, &settings, &paired)
            .is_none());
        assert!(tracker
            .ingest(0xBBBB, neighbor, -62, 66_000, &settings, &paired)
            .is_none());
    }

    #[test]
    fn cold_start_election_picks_closer_transmitter_over_earlier_neighbor() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        let mut neighbor = sample_packet(0x2420, false, 1);
        neighbor.left.level = Some(20);
        neighbor.right.level = Some(20);
        neighbor.case = BatteryReading::UNAVAILABLE;

        let mut own = sample_packet(0x2420, false, 1);
        own.left.level = Some(90);
        own.right.level = Some(90);
        own.case = BatteryReading::UNAVAILABLE;

        // Neighbor broadcasts first at -54 dBm (displays immediately instead of blocking cold start)
        let first = tracker
            .ingest(0xBBBB, neighbor.clone(), -54, 1_000, &settings, &paired)
            .expect("complete report renders immediately on cold start");
        assert_eq!(first.snapshot.left.level, Some(20));

        // User's own headset broadcasts 200ms later at -44 dBm (+10 dB closer) -> preempts immediately on frame 1!
        let elected = tracker
            .ingest(0xAAAA, own, -44, 1_200, &settings, &paired)
            .expect("closer +10 dB complete transmitter preempts immediately");
        assert_eq!(elected.snapshot.left.level, Some(90));

        // Neighbor broadcasts again later — rejected because 0xAAAA is locked and stronger!
        assert!(tracker
            .ingest(0xBBBB, neighbor, -54, 2_300, &settings, &paired)
            .is_none());
    }

    #[test]
    fn requires_two_consecutive_frames_for_closed_to_open_and_respects_cooldown() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            cooldown_secs: 15,
            ..Default::default()
        };
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        // Establish lock on 0xAAAA
        tracker.ingest(0xAAAA, sample_packet(0x2420, false, 1), -52, 1_000, &settings, &paired);
        tracker.ingest(0xAAAA, sample_packet(0x2420, false, 1), -52, 2_300, &settings, &paired);

        let stray = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 2), -52, 3_000, &settings, &paired)
            .unwrap();
        assert!(!stray.should_popup);
        tracker.ingest(0xAAAA, sample_packet(0x2420, false, 1), -52, 3_200, &settings, &paired);

        let open1 = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 2), -52, 5_000, &settings, &paired)
            .unwrap();
        assert!(!open1.should_popup);
        let open2 = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 2), -52, 5_150, &settings, &paired)
            .unwrap();
        assert!(open2.should_popup);

        tracker.ingest(0xAAAA, sample_packet(0x2420, false, 2), -52, 8_000, &settings, &paired);
        tracker.ingest(0xAAAA, sample_packet(0x2420, true, 3), -52, 10_000, &settings, &paired);
        let suppressed = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 3), -52, 10_150, &settings, &paired)
            .unwrap();
        assert!(!suppressed.should_popup);

        tracker.ingest(0xAAAA, sample_packet(0x2420, false, 3), -52, 20_500, &settings, &paired);
        tracker.ingest(0xAAAA, sample_packet(0x2420, true, 4), -52, 21_000, &settings, &paired);
        let reopened = tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 4), -52, 21_150, &settings, &paired)
            .unwrap();
        assert!(reopened.should_popup);
    }

    #[test]
    fn clears_snapshot_to_empty_state_after_stale_timeout() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        tracker.ingest(0xAAAA, sample_packet(0x2420, true, 1), -50, 1_000, &settings, &paired);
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

    #[test]
    fn remembers_case_battery_when_earbuds_removed_and_clears_charging_flag() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        // Open lid while case is charging at 60%
        let mut open_charging = sample_packet(0x2420, true, 1);
        open_charging.case = BatteryReading {
            level: Some(60),
            charging: true,
        };
        let live = tracker
            .ingest(0xAAAA, open_charging, -45, 1_000, &settings, &paired)
            .expect("live open-lid accepted");
        assert_eq!(live.snapshot.case.level, Some(60));
        assert!(live.snapshot.case.charging);
        assert!(!live.snapshot.case_cached);
        assert!(live.case_cache_dirty);

        // User removes both buds and closes case: BLE reports case = UNAVAILABLE
        let mut worn = sample_packet(0x2420, false, 1);
        worn.case = BatteryReading::UNAVAILABLE;
        let remembered = tracker
            .ingest(0xAAAA, worn.clone(), -45, 5_000, &settings, &paired)
            .expect("worn frame accepted");
        assert_eq!(remembered.snapshot.case.level, Some(60));
        assert!(!remembered.snapshot.case.charging);
        assert!(remembered.snapshot.case_cached);
        assert!(!remembered.should_popup);
        assert!(!remembered.case_cache_dirty);
        assert!(remembered.snapshot.tray_summary().contains("C ~60%"));

        // Cached case battery must NEVER trigger false lid-open popups even if lid_open=true & lid_counter changes
        let mut worn_fake_open = worn.clone();
        worn_fake_open.lid_open = true;
        worn_fake_open.lid_counter = 2;
        let f1 = tracker
            .ingest(0xAAAA, worn_fake_open.clone(), -45, 20_000, &settings, &paired)
            .unwrap();
        let f2 = tracker
            .ingest(0xAAAA, worn_fake_open, -45, 20_200, &settings, &paired)
            .unwrap();
        assert!(!f1.should_popup);
        assert!(!f2.should_popup);

        // User re-opens case later at 50% (not charging) -> live value immediately replaces cache
        let mut reopened = sample_packet(0x2420, true, 3);
        reopened.case = BatteryReading {
            level: Some(50),
            charging: false,
        };
        let refreshed = tracker
            .ingest(0xAAAA, reopened, -45, 40_000, &settings, &paired)
            .unwrap();
        assert_eq!(refreshed.snapshot.case.level, Some(50));
        assert!(!refreshed.snapshot.case_cached);
        assert!(refreshed.case_cache_dirty);
        assert!(refreshed.snapshot.tray_summary().contains("C 50%"));
    }

    #[test]
    fn expires_case_cache_after_ttl_and_purges_on_unpair_and_blocks_stranger_pollution() {
        use crate::settings::CASE_CACHE_TTL_MS;

        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        // Lock onto user's AirPods Pro with 80% case
        let mut own = sample_packet(0x2420, true, 1);
        own.case.level = Some(80);
        tracker
            .ingest(0xAAAA, own, -45, 1_000, &settings, &paired)
            .unwrap();

        // Stranger's packet with 10% case is rejected and MUST NOT overwrite user's cached 80%
        let mut stranger = sample_packet(0x2420, true, 2);
        stranger.left.level = Some(20);
        stranger.right.level = Some(20);
        stranger.case.level = Some(10);
        assert!(tracker
            .ingest(0xBBBB, stranger, -52, 2_000, &settings, &paired)
            .is_none());

        // Worn frame still sees 80% (not stranger's 10%)
        let mut worn = sample_packet(0x2420, false, 1);
        worn.case = BatteryReading::UNAVAILABLE;
        let still_own = tracker
            .ingest(0xAAAA, worn.clone(), -45, 5_000, &settings, &paired)
            .unwrap();
        assert_eq!(still_own.snapshot.case.level, Some(80));
        assert!(still_own.snapshot.case_cached);

        // Past 24h TTL -> expires back to None (`--`) and marks cache dirty for cleanup
        let after_ttl = 1_000 + CASE_CACHE_TTL_MS + 10_000;
        let expired = tracker
            .ingest(0xAAAA, worn, -45, after_ttl, &settings, &paired)
            .unwrap();
        assert_eq!(expired.snapshot.case.level, None);
        assert!(!expired.snapshot.case_cached);
        assert!(expired.case_cache_dirty);

        // Re-record 70%, then unpair -> prune_unpaired must purge cache entry
        let mut own2 = sample_packet(0x2420, true, 2);
        own2.case.level = Some(70);
        tracker
            .ingest(0xAAAA, own2, -45, after_ttl + 1_000, &settings, &paired)
            .unwrap();
        assert_eq!(tracker.export_case_cache().len(), 1);
        let (pruned_snap, cache_dirty) = tracker.prune_unpaired(&[]);
        assert!(pruned_snap);
        assert!(cache_dirty);
        assert!(tracker.export_case_cache().is_empty());
    }

    #[test]
    fn never_applies_case_cache_to_disconnected_open_case_gate_or_single_unit() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_disc = paired_list(&[(0x2420, "我的AirPods Pro", false)]);

        // Seed cache for this MAC from a previous session
        let mut seed = HashMap::new();
        seed.insert(
            "40B3FA120900".to_string(),
            CachedCaseBattery {
                level: 75,
                recorded_at_ms: 500,
            },
        );
        tracker.seed_case_cache(seed);

        // While disconnected, an earbud-only packet (case = None) must STILL be rejected!
        let mut earbud_only = sample_packet(0x2420, true, 1);
        earbud_only.case = BatteryReading::UNAVAILABLE;
        assert!(tracker
            .ingest(0xAAAA, earbud_only, -45, 1_000, &settings, &paired_disc)
            .is_none());

        // Single-unit AirPods Max must never inherit any case battery cache
        let paired_max = paired_list(&[(0x1F20, "AirPods Max", true)]);
        let mut max_pkt = sample_packet(0x1F20, true, 0);
        max_pkt.is_single_unit = true;
        max_pkt.category = HeadphoneCategory::AirPodsMax;
        max_pkt.case = BatteryReading::UNAVAILABLE;
        tracker.ingest(0xDDDD, max_pkt.clone(), -45, 2_000, &settings, &paired_max);
        let max_res = tracker
            .ingest(0xDDDD, max_pkt, -45, 3_500, &settings, &paired_max)
            .unwrap();
        assert_eq!(max_res.snapshot.case.level, None);
        assert!(!max_res.snapshot.case_cached);
    }

    #[test]
    fn hydrates_battery_instantly_after_initial_pairing_from_recent_pairing_beacon() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        tracker.seed_connected_generic(&[], 1_000);

        // During pairing mode (before Windows adds device to paired list), user holds case open nearby
        let mut pairing_pkt = sample_packet(0x2420, true, 1);
        pairing_pkt.left.level = Some(90);
        pairing_pkt.right.level = Some(80);
        pairing_pkt.case.level = Some(60);

        // Must NOT display while still unpaired
        assert!(tracker
            .ingest(0xAAAA, pairing_pkt, -42, 2_000, &settings, &[])
            .is_none());
        assert!(tracker.snapshot(2_000).is_none());

        // 4 seconds later, pairing completes and device enters paired list (even if not yet connected)
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", false)]);
        let hydrated = tracker
            .hydrate_newly_paired(&paired, 6_000, &settings)
            .expect("immediately hydrates battery from pairing-mode beacon");
        assert_eq!(hydrated.snapshot.model_name, "我的AirPods Pro");
        assert_eq!(hydrated.snapshot.left.level, Some(90));
        assert_eq!(hydrated.snapshot.right.level, Some(80));
        assert_eq!(hydrated.snapshot.case.level, Some(60));
        assert!(!hydrated.snapshot.case_cached);
        assert!(!hydrated.should_popup);
        assert!(hydrated.case_cache_dirty);

        // Subsequent poll must not re-hydrate
        assert!(tracker
            .hydrate_newly_paired(&paired, 7_000, &settings)
            .is_none());
    }

    #[test]
    fn fast_sync_locks_ultra_close_connected_headset_immediately_while_blocking_distant_neighbor() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        tracker.trigger_fast_sync(1_000);

        // Weaker neighbor at -54 dBm may show first, then user's +14 dB closer headset (-40 dBm)
        // preempts immediately on frame 1 and blocks the weaker neighbor thereafter.
        let mut neighbor = sample_packet(0x2420, false, 1);
        neighbor.left.level = Some(20);
        neighbor.right.level = Some(20);
        neighbor.case = BatteryReading::UNAVAILABLE;
        let _ = tracker.ingest(0xBBBB, neighbor.clone(), -54, 1_200, &settings, &paired);

        let mut own = sample_packet(0x2420, false, 1);
        own.left.level = Some(90);
        own.right.level = Some(90);
        own.case = BatteryReading::UNAVAILABLE;
        let fast = tracker
            .ingest(0xAAAA, own, -40, 1_400, &settings, &paired)
            .expect("closer headset preempts immediately during fast-sync");
        assert_eq!(fast.snapshot.left.level, Some(90));

        assert!(tracker
            .ingest(0xBBBB, neighbor, -54, 1_800, &settings, &paired)
            .is_none());
    }

    #[test]
    fn unpair_and_repair_clears_stale_lock_and_hydrates_even_after_delayed_vid_pid() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let initial_paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        tracker.seed_connected_generic(&initial_paired, 1_000);

        // Lock onto old BLE address before unpairing
        tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 1), -42, 2_000, &settings, &initial_paired)
            .unwrap();

        // User unpairs -> stale session lock must be purged
        let (pruned, _) = tracker.prune_unpaired(&[]);
        assert!(pruned);

        // User enters pairing mode (rotated BLE addr 0xBBBB at desk distance -60 dBm)
        let mut pairing_pkt = sample_packet(0x2420, true, 2);
        pairing_pkt.left.level = Some(80);
        pairing_pkt.right.level = Some(80);
        pairing_pkt.case.level = Some(50);
        assert!(tracker
            .ingest(0xBBBB, pairing_pkt, -60, 5_000, &settings, &[])
            .is_none());

        // Poll 1: Windows added MAC to registry before VID/PID resolved (is_apple = false)
        let provisional = vec![PairedAppleDevice {
            mac: "40B3FA120900".into(),
            model_id: 0,
            name: "我的AirPods Pro".into(),
            connected: false,
            is_apple: false,
            category: HeadphoneCategory::GenericBuds,
            battery_level: None,
        }];
        assert!(tracker
            .hydrate_newly_paired(&provisional, 6_000, &settings)
            .is_none());

        // Poll 2: VID/PID resolves -> hydrate_newly_paired must STILL fire and display battery!
        let resolved = paired_list(&[(0x2420, "我的AirPods Pro", false)]);
        let hydrated = tracker
            .hydrate_newly_paired(&resolved, 7_000, &settings)
            .expect("hydrates immediately once VID/PID resolves");
        assert_eq!(hydrated.snapshot.left.level, Some(80));
        assert_eq!(hydrated.snapshot.case.level, Some(50));
        assert_eq!(hydrated.snapshot.rssi, -60);
    }

    #[test]
    fn open_lid_and_manual_refresh_recover_immediately_when_waiting_for_battery() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired = paired_list(&[(0x2420, "我的AirPods Pro", true)]);

        // Initially locked onto earbud RPA 0xAAAA
        tracker
            .ingest(0xAAAA, sample_packet(0x2420, true, 1), -42, 1_000, &settings, &paired)
            .unwrap();

        // 35s pass without beacons -> UI clears snapshot and shows "waiting for battery"
        assert!(tracker.expire_stale(36_000));
        assert!(tracker.snapshot(36_000).is_none());

        // User opens charging case (broadcasts from distinct case RPA 0xCCCC at -58 dBm)
        // Even though ADDR_HOLD_MS (45s) hasn't elapsed, waiting_for_battery accepts frame 1!
        let mut open_case = sample_packet(0x2420, true, 2);
        open_case.left.level = Some(70);
        open_case.right.level = Some(70);
        open_case.case.level = Some(40);
        let recovered = tracker
            .ingest(0xCCCC, open_case, -58, 37_000, &settings, &paired)
            .expect("open-lid packet immediately refreshes when waiting for battery");
        assert_eq!(recovered.snapshot.left.level, Some(70));
        assert_eq!(recovered.snapshot.case.level, Some(40));

        // Expire again, then click Refresh -> trigger_fast_sync unlocks stale RPA so fresh bud frame at -50 dBm locks on frame 1!
        assert!(tracker.expire_stale(75_000));
        tracker.trigger_fast_sync(76_000);
        let mut fresh_bud = sample_packet(0x2420, false, 2);
        fresh_bud.left.level = Some(60);
        fresh_bud.right.level = Some(60);
        fresh_bud.case = BatteryReading::UNAVAILABLE;
        let refreshed = tracker
            .ingest(0xDDDD, fresh_bud, -50, 76_500, &settings, &paired)
            .expect("manual refresh unlocks stale RPA and accepts frame 1 at -50 dBm");
        assert_eq!(refreshed.snapshot.left.level, Some(60));
    }

    #[test]
    fn pops_up_on_open_lid_at_user_rssi_threshold_and_across_rotated_rpas() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            rssi_threshold: -75,
            cooldown_secs: 15,
            ..Default::default()
        };
        let paired_disc = paired_list(&[(0x2420, "我的AirPods Pro", false)]);

        // User opens lid on desk at -64 dBm (weaker than old hardcoded -58 dBm, within user's -75 dBm):
        // Even if Left bud (0xAAA1) sends frame 1 and Right bud/Case (0xAAA2) sends frame 2,
        // model-level LidTracker confirms & triggers popup cleanly!
        let f1 = tracker
            .ingest(0xAAA1, sample_packet(0x2420, true, 4), -64, 1_000, &settings, &paired_disc)
            .expect("desk-range open-lid frame 1 accepted under -75 dBm threshold");
        assert!(!f1.should_popup);

        let f2 = tracker
            .ingest(0xAAA2, sample_packet(0x2420, true, 4), -64, 1_180, &settings, &paired_disc)
            .expect("open-lid frame 2 from peer RPA accepted");
        assert!(f2.should_popup);
    }

    #[test]
    fn resets_lid_state_on_disconnect_and_silence_so_reopening_always_pops_up() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            cooldown_secs: 10,
            ..Default::default()
        };
        let paired_conn = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        let paired_disc = paired_list(&[(0x2420, "我的AirPods Pro", false)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        // 1. Open lid while already connected (new case RPA 0xAAA1) -> MUST pop up on 2nd frame!
        let d1 = tracker
            .ingest(0xAAA1, sample_packet(0x2420, true, 2), -50, 2_000, &settings, &paired_conn)
            .unwrap();
        assert!(!d1.should_popup);
        let d2 = tracker
            .ingest(0xAAA1, sample_packet(0x2420, true, 2), -50, 2_150, &settings, &paired_conn)
            .unwrap();
        assert!(d2.should_popup);

        // 2. User closes lid -> AirPods drop Bluetooth BEFORE any `closed` BLE packet arrives!
        let delta = tracker.sync_apple_connections(&paired_disc);
        assert!(!delta.any_apple_connected);

        // 3. 15s later user opens lid again (same lid_counter=2, new RPA 0xBBB2) -> MUST pop up!
        let r1 = tracker
            .ingest(0xBBB2, sample_packet(0x2420, true, 2), -52, 17_000, &settings, &paired_disc)
            .unwrap();
        assert!(!r1.should_popup);
        let r2 = tracker
            .ingest(0xBBB2, sample_packet(0x2420, true, 2), -52, 17_120, &settings, &paired_disc)
            .unwrap();
        assert!(r2.should_popup);

        // 4. Even without disconnecting, 15s of silence (> LID_SILENCE_RESET_MS) resets lid state -> re-open pops up!
        let s1 = tracker
            .ingest(0xCCC3, sample_packet(0x2420, true, 2), -50, 35_000, &settings, &paired_conn)
            .unwrap();
        assert!(!s1.should_popup);
        let s2 = tracker
            .ingest(0xCCC3, sample_packet(0x2420, true, 2), -50, 35_150, &settings, &paired_conn)
            .unwrap();
        assert!(s2.should_popup);
    }

    #[test]
    fn retains_connected_apple_battery_past_stale_timeout_and_manual_refresh_unlocks_immediately() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings {
            rssi_threshold: -75,
            ..Default::default()
        };
        let paired_conn = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        // Initial worn broadcast at desk distance (-64 dBm) displays on frame 1!
        let mut worn = sample_packet(0x2420, false, 1);
        worn.left.level = Some(80);
        worn.right.level = Some(80);
        worn.case = BatteryReading::UNAVAILABLE;
        let first = tracker
            .ingest(0xAAA1, worn, -64, 2_000, &settings, &paired_conn)
            .expect("connected worn AirPods display on frame 1 even at -64 dBm");
        assert_eq!(first.snapshot.left.level, Some(80));
        assert!(first.snapshot.is_live);

        // 45 seconds pass while listening to music with quiet BLE -> MUST NOT wipe to blank!
        assert!(!tracker.expire_stale(47_000));
        let retained = tracker
            .snapshot(47_000)
            .expect("connected headset retains last known battery past 30s");
        assert_eq!(retained.left.level, Some(80));
        assert!(!retained.is_live);

        // User clicks manual Refresh -> unlocks stale RPA and accepts fresh reading (50%/50%) on frame 1!
        tracker.trigger_manual_refresh(48_000);
        let mut fresh = sample_packet(0x2420, false, 1);
        fresh.left.level = Some(50);
        fresh.right.level = Some(50);
        fresh.case = BatteryReading::UNAVAILABLE;
        let updated = tracker
            .ingest(0xBBB2, fresh, -64, 48_500, &settings, &paired_conn)
            .expect("manual refresh unlocks old RPA and updates immediately on frame 1");
        assert_eq!(updated.snapshot.left.level, Some(50));
        assert!(updated.snapshot.is_live);
    }

    #[test]
    fn debounces_transient_single_bud_dropout_and_converges_when_genuinely_in_case() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_conn = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        // Initial complete dual-bud frame (L=100% charging, R=100%)
        let mut full = sample_packet(0x2420, false, 1);
        full.left = BatteryReading {
            level: Some(100),
            charging: true,
        };
        full.right = BatteryReading {
            level: Some(100),
            charging: false,
        };
        full.case = BatteryReading::UNAVAILABLE;
        let d0 = tracker
            .ingest(0xAAA1, full, -48, 1_000, &settings, &paired_conn)
            .expect("initial full frame accepted");
        assert_eq!(d0.snapshot.left.level, Some(100));
        assert!(d0.snapshot.left.charging);

        // Transient single-bud dropout frame (L=None, R=90%) -> MUST hold L=100% and preserve charging!
        let mut dropout = sample_packet(0x2420, false, 1);
        dropout.left = BatteryReading::UNAVAILABLE;
        dropout.right = BatteryReading {
            level: Some(90),
            charging: false,
        };
        dropout.case = BatteryReading::UNAVAILABLE;

        let d1 = tracker
            .ingest(0xAAA1, dropout.clone(), -48, 3_000, &settings, &paired_conn)
            .expect("frame 1 accepted");
        assert_eq!(d1.snapshot.left.level, Some(100));
        assert!(d1.snapshot.left.charging);
        assert_eq!(d1.snapshot.right.level, Some(90));

        // 2nd missing frame after >= 6s sustained absence (3_000 -> 10_000 = 7s) -> converges to None (`--`)!
        let d2 = tracker
            .ingest(0xAAA1, dropout.clone(), -48, 10_000, &settings, &paired_conn)
            .expect("frame 2 converges to unavailable");
        assert_eq!(d2.snapshot.left.level, None);
        assert_eq!(d2.snapshot.right.level, Some(90));

        // Left bud returns -> immediately shows real reading again
        let mut recovered = sample_packet(0x2420, false, 1);
        recovered.left = BatteryReading {
            level: Some(90),
            charging: false,
        };
        recovered.right = BatteryReading {
            level: Some(90),
            charging: false,
        };
        recovered.case = BatteryReading::UNAVAILABLE;
        let d4 = tracker
            .ingest(0xAAA1, recovered, -48, 14_000, &settings, &paired_conn)
            .expect("left bud recovery accepted");
        assert_eq!(d4.snapshot.left.level, Some(90));

        // Manual refresh immediately clears debounce memory so the very next frame shows real `--`
        tracker.trigger_manual_refresh(15_000);
        let d5 = tracker
            .ingest(0xAAA1, dropout, -48, 15_500, &settings, &paired_conn)
            .expect("manual refresh shows raw missing state immediately");
        assert_eq!(d5.snapshot.left.level, None);
    }

    #[test]
    fn blocks_partial_peer_rpa_hijack_and_allows_complete_dual_bud_recovery() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_conn = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        // Both buds active on RPA 0xAAA1 (-49 dBm, L=100%, R=100%)
        let mut full = sample_packet(0x2420, false, 1);
        full.left.level = Some(100);
        full.right.level = Some(100);
        full.case = BatteryReading::UNAVAILABLE;
        tracker
            .ingest(0xAAA1, full, -49, 1_000, &settings, &paired_conn)
            .expect("dual bud lock established");

        // Peer RPA 0xAAA2 sends a slightly stronger (-48 dBm) partial frame (L=None, R=90%) 4s later
        // -> MUST NOT hijack the actively tracked dual-bud session!
        let mut partial_peer = sample_packet(0x2420, false, 1);
        partial_peer.left = BatteryReading::UNAVAILABLE;
        partial_peer.right.level = Some(90);
        partial_peer.case = BatteryReading::UNAVAILABLE;
        assert!(tracker
            .ingest(0xAAA2, partial_peer.clone(), -48, 5_000, &settings, &paired_conn)
            .is_none());
        assert_eq!(tracker.snapshot(5_000).unwrap().left.level, Some(100));

        // Now test reverse recovery: cold start locks onto partial RPA 0xBBB1 (-48 dBm, L=None, R=90%),
        // then peer RPA 0xBBB2 sends complete dual-bud frame (-51 dBm, 3 dB weaker, L=90%, R=90%)
        // -> complete dual-bud report MUST recover immediately!
        let mut tracker2 = DeviceTracker::new();
        tracker2.seed_connected_generic(&paired_conn, 1_000);
        let partial_start = tracker2
            .ingest(0xBBB1, partial_peer, -48, 1_000, &settings, &paired_conn)
            .expect("close partial frame displays on cold start");
        assert_eq!(partial_start.snapshot.left.level, None);
        assert_eq!(partial_start.snapshot.right.level, Some(90));

        let mut complete_peer = sample_packet(0x2420, false, 1);
        complete_peer.left.level = Some(90);
        complete_peer.right.level = Some(90);
        complete_peer.case = BatteryReading::UNAVAILABLE;
        let recovered = tracker2
            .ingest(0xBBB2, complete_peer, -51, 2_000, &settings, &paired_conn)
            .expect("complete dual-bud peer RPA recovers missing bud even at -3 dB");
        assert_eq!(recovered.snapshot.left.level, Some(90));
        assert_eq!(recovered.snapshot.right.level, Some(90));
    }

    #[test]
    fn allows_gradual_fast_charge_battery_rise_across_rpa_while_blocking_sudden_neighbor_drop() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_conn = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        let mut initial = sample_packet(0x2420, false, 1);
        initial.left.level = Some(60);
        initial.right.level = Some(60);
        initial.case = BatteryReading::UNAVAILABLE;
        tracker
            .ingest(0xAAA1, initial, -46, 1_000, &settings, &paired_conn)
            .unwrap();

        // 5 minutes (300s) later after brief case top-up, rotated RPA reports 80%/80% (+20% rise) -> allowed!
        let mut charged = sample_packet(0x2420, false, 1);
        charged.left.level = Some(80);
        charged.right.level = Some(80);
        charged.case = BatteryReading::UNAVAILABLE;
        let res = tracker
            .ingest(0xAAA2, charged, -46, 301_000, &settings, &paired_conn)
            .expect("gradual fast-charge rise over 5 minutes accepted");
        assert_eq!(res.snapshot.left.level, Some(80));

        // 30s later, neighbor's headset at 20%/20% (-60% drop) MUST still be blocked!
        let mut neighbor = sample_packet(0x2420, false, 1);
        neighbor.left.level = Some(20);
        neighbor.right.level = Some(20);
        neighbor.case = BatteryReading::UNAVAILABLE;
        assert!(tracker
            .ingest(0xBBBB, neighbor, -46, 331_000, &settings, &paired_conn)
            .is_none());
    }

    #[test]
    fn emits_connected_stale_transition_once_past_timeout() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_conn = paired_list(&[(0x2420, "我的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        tracker
            .ingest(0xAAA1, sample_packet(0x2420, false, 1), -48, 2_000, &settings, &paired_conn)
            .unwrap();

        assert!(tracker.mark_connected_stale_if_needed(20_000).is_none());
        let stale = tracker
            .mark_connected_stale_if_needed(35_000)
            .expect("transitions is_live true -> false once past STALE_TIMEOUT_MS");
        assert!(!stale.is_live);
        assert!(tracker.mark_connected_stale_if_needed(40_000).is_none());
    }

    #[test]
    fn accepts_case_insert_charging_handoff_even_when_case_rssi_trails_worn_bud_by_2db() {
        let mut tracker = DeviceTracker::new();
        let settings = AppSettings::default();
        let paired_conn = paired_list(&[(0x2420, "洋的AirPods Pro", true)]);
        tracker.seed_connected_generic(&paired_conn, 1_000);

        // Step 1: Worn earbuds broadcast from 0x74A99D8A0D10 at -45 dBm (L=90, R=80, case=None)
        let mut worn = sample_packet(0x2420, true, 4);
        worn.left = BatteryReading {
            level: Some(90),
            charging: false,
        };
        worn.right = BatteryReading {
            level: Some(80),
            charging: false,
        };
        worn.case = BatteryReading::UNAVAILABLE;
        tracker
            .ingest(0x74A9_9D8A_0D10, worn, -45, 10_000, &settings, &paired_conn)
            .expect("worn earbud frame accepted");

        // Step 2: 4.5s later, user puts buds in case; case RPA 0x7F935FBED1CF broadcasts at -47 dBm (-2 dB)
        // -> MUST hand off immediately on frame 1 so charging=true shows without a 20s stall!
        let mut in_case = sample_packet(0x2420, true, 4);
        in_case.left = BatteryReading {
            level: Some(90),
            charging: true,
        };
        in_case.right = BatteryReading {
            level: Some(80),
            charging: false,
        };
        in_case.case = BatteryReading {
            level: Some(50),
            charging: true,
        };
        let res = tracker
            .ingest(0x7F93_5FBE_D1CF, in_case, -47, 14_500, &settings, &paired_conn)
            .expect("case insert packet within 6 dB MUST hand off immediately");
        assert!(res.snapshot.left.charging);
        assert_eq!(res.snapshot.case.level, Some(50));
        assert!(res.snapshot.case.charging);
        assert!(!res.snapshot.case_cached);
    }
}
