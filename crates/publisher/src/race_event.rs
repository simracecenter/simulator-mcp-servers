// SPDX-License-Identifier: GPL-3.0-or-later

use serde::Serialize;
use strum::{Display, EnumIter, IntoEnumIterator};

use crate::battle_state::SlopeInfo;

/// A hard incident signal (one emitted `INCIDENT_ALERT`) that corroborated
/// an [`RaceEvent::IncidentCluster`]. Carried on the cluster so a consumer
/// can seek a replay to the event's `session_time` and focus `car_idx`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncidentHardEvent {
    pub car_idx: u8,
    pub session_time: f32,
    pub lap_dist_pct: f32,
    pub reason: String,
    /// `speed_drop_mps` of the alert this hard event was.
    pub speed_drop_mps: f32,
    /// `severity_normalized` of the alert this hard event was, 0.0–1.0.
    pub severity_normalized: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncidentParticipant {
    pub car_idx: u8,
    pub lap: i32,
    pub lap_dist_pct: f32,
    pub speed_mps: f32,
    pub on_pit_road: bool,
    pub track_surface: i32,
    pub in_world: bool,
}

/// High-level scope of an emitted event.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventScope {
    CarScoped,
    RigScoped,
    SessionScoped,
}

/// Where a session-lifecycle event came from.
///
/// A publisher that connects to a session already under way sees its first
/// `SessionState` sample as a transition and would otherwise report it as a
/// flag that just fell. `ConnectSnapshot` marks that case so a consumer can
/// tell a real green from the state the session was already in.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LifecycleOrigin {
    /// The session state changed while the publisher was watching.
    SessionStateTransition,
    /// First state the publisher ever sampled for this session.
    ConnectSnapshot,
}

impl LifecycleOrigin {
    /// `true` when the event describes state the publisher inherited rather
    /// than a flag it observed falling.
    pub fn is_synthetic(self) -> bool {
        matches!(self, Self::ConnectSnapshot)
    }
}

/// Broad category of an iRacing session, derived from the `SessionType`
/// string in `SessionInfo` (`Practice`, `Lone Qualify`, `Open Qualify`,
/// `Race`, `Warmup`, ...).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionKind {
    Practice,
    Qualifying,
    Race,
    /// `SessionType` unavailable or not recognised.
    Unknown,
}

impl SessionKind {
    /// Classify an iRacing `SessionType` string. Matching is case-insensitive
    /// and by keyword, so `Lone Qualify`, `Open Qualify` and `Qualifying` all
    /// map to [`SessionKind::Qualifying`].
    pub fn from_session_type(session_type: Option<&str>) -> Self {
        let Some(raw) = session_type else {
            return Self::Unknown;
        };
        let lower = raw.to_ascii_lowercase();
        if lower.contains("qual") {
            Self::Qualifying
        } else if lower.contains("race") {
            Self::Race
        } else if lower.contains("practice")
            || lower.contains("warmup")
            || lower.contains("testing")
        {
            Self::Practice
        } else {
            Self::Unknown
        }
    }
}

/// Named form of the iRacing `SessionState` telemetry enum.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStateName {
    Invalid,
    GetInCar,
    Warmup,
    ParadeLaps,
    Racing,
    Checkered,
    CoolDown,
    /// A value outside the documented 0..=6 range.
    Unknown,
}

impl SessionStateName {
    pub fn from_raw(state: i32) -> Self {
        match state {
            0 => Self::Invalid,
            1 => Self::GetInCar,
            2 => Self::Warmup,
            3 => Self::ParadeLaps,
            4 => Self::Racing,
            5 => Self::Checkered,
            6 => Self::CoolDown,
            _ => Self::Unknown,
        }
    }
}

/// Broadcast-facing phase of the session: what the director should be
/// covering right now, derived from [`SessionKind`] × [`SessionStateName`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionPhase {
    /// Session exists but cars are not yet on track (`GetInCar`/`Warmup`
    /// outside a race, or an `Invalid` state).
    Pending,
    /// Practice is open and cars may lap.
    PracticeOpen,
    /// Qualifying is open: cover hotlaps.
    QualifyingHotlaps,
    /// Qualifying has gone checkered; last laps in progress, no new runs.
    QualifyingClosed,
    /// Race session, cars gridding (`GetInCar`/`Warmup`).
    RaceGridding,
    /// Race session on the formation / pace lap (`ParadeLaps`) — green is
    /// imminent.
    RaceFormation,
    /// Race under way.
    RaceGreen,
    /// Race checkered flag shown.
    RaceCheckered,
    /// Session over, cool-down; the next session (if any) follows.
    CoolDown,
}

impl SessionPhase {
    pub fn derive(kind: SessionKind, state: SessionStateName) -> Self {
        use SessionStateName as S;
        match (kind, state) {
            (_, S::Invalid | S::Unknown) => Self::Pending,
            (_, S::CoolDown) => Self::CoolDown,
            (SessionKind::Race, S::GetInCar | S::Warmup) => Self::RaceGridding,
            (SessionKind::Race, S::ParadeLaps) => Self::RaceFormation,
            (SessionKind::Race, S::Racing) => Self::RaceGreen,
            (SessionKind::Race, S::Checkered) => Self::RaceCheckered,
            (SessionKind::Qualifying, S::Racing | S::ParadeLaps) => Self::QualifyingHotlaps,
            (SessionKind::Qualifying, S::Checkered) => Self::QualifyingClosed,
            (SessionKind::Practice, S::Racing | S::ParadeLaps) => Self::PracticeOpen,
            (SessionKind::Practice, S::Checkered) => Self::CoolDown,
            // Unknown session type: fall back to the race vocabulary, which is
            // the one a consumer most needs to act on.
            (SessionKind::Unknown, S::ParadeLaps) => Self::RaceFormation,
            (SessionKind::Unknown, S::Racing) => Self::RaceGreen,
            (SessionKind::Unknown, S::Checkered) => Self::RaceCheckered,
            (_, S::GetInCar | S::Warmup) => Self::Pending,
        }
    }
}

/// Why a `SESSION_STATE` event was emitted.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStateReason {
    /// First sample the publisher took — describes inherited state.
    ConnectSnapshot,
    /// iRacing `SessionNum` advanced (practice → qualify → race).
    SessionNumChanged,
    /// iRacing `SessionState` changed inside one session.
    SessionStateChanged,
    /// `SessionType` became known (or changed) after the state was already
    /// reported — the phase may have been re-derived.
    SessionTypeResolved,
    /// `SessionTimeRemain` crossed the imminent-change threshold; the
    /// session is about to end and the next one to begin.
    SessionEnding,
}

/// Direction a gap to a neighbouring car is moving over one cadence window.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GapTrend {
    Closing,
    Stable,
    Opening,
    /// No comparable previous reading — first cadence tick, or a different car.
    Unknown,
}

/// Whether the driver is extracting time or settling into a rhythm.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DriverEffort {
    Pushing,
    Holding,
}

/// Where a battle sits in its lifecycle. Every battle event names its phase so
/// a consumer correlating on `battle_id` can order the story without
/// consulting the event type.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BattlePhase {
    Engaged,
    Closing,
    Broken,
}

/// Why a tracked battle ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BattleBreakReason {
    /// The gap opened past the break threshold and stayed there.
    GapOpened,
    /// One of the cars entered pit road.
    CarPitted,
    /// One of the cars lost its race position or left the world.
    CarLeftWorld,
}

/// Durable identity of one fight between two cars, attached to every battle
/// event the pair tracker emits and to the legacy player-threat battle events
/// when the pair is also being tracked.
///
/// `battle_id` is stable from `ENGAGED` through `BROKEN`; a pair that breaks
/// and re-forms gets a new id. Roles are explicit: `ahead_car_idx` leads in
/// race order, `behind_car_idx` attacks. Roles may swap during a battle (an
/// overtake) without changing the id. All fields are additive to the wire
/// contract; a consumer that does not know them keeps parsing the event.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BattleIdentity {
    pub battle_id: String,
    pub battle_phase: BattlePhase,
    pub ahead_car_idx: u8,
    pub behind_car_idx: u8,
    /// Session time at which the pair first qualified as engaged.
    pub engaged_at: f32,
    /// Seconds since `engaged_at`, at the time of this event.
    pub battle_age_s: f32,
    /// Gap between the two cars in seconds; `None` when the gap is unknown
    /// (one car no longer visible).
    pub current_gap_s: Option<f32>,
    /// Rate the behind car is closing, in seconds per lap. Positive means
    /// closing; negative means the gap is opening. `None` until enough
    /// history has accumulated.
    pub closing_rate_s_per_lap: Option<f32>,
    /// 0–1 confidence in the classification: grows with the number of
    /// samples seen and is discounted while no lap time is known to scale
    /// track-distance gaps into seconds.
    pub battle_confidence: f32,
    /// `true` when one side of the battle is the publishing rig's own car.
    pub battle_involves_publisher: bool,
    /// Set on `BROKEN` only.
    pub battle_break_reason: Option<BattleBreakReason>,
}

/// Classification of a yellow flag's scope relative to the player.
#[derive(Debug, Serialize)]
pub enum FlagScope {
    /// The player's own actions caused the yellow condition.
    SelfCaused,
    /// Another car caused the yellow, but in close proximity to the player.
    Nearby,
    /// A caution or yellow condition that affects all cars session-wide.
    SessionWide,
    /// Unable to determine the scope from available data.
    Unknown,
}

/// All narrative events emitted by the engine.
#[derive(Debug, Serialize)]
#[serde(tag = "event_type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RaceEvent {
    BattleEngaged {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        opponent_car_idx: u8,
        gap_s: f32,
        car_race_position: u8,
        /// Class position of the car `car_race_position` describes. Omitted
        /// when the SDK does not provide one.
        #[serde(skip_serializing_if = "Option::is_none")]
        car_class_position: Option<u8>,
        prior_skirmishes: u32,
        prior_attack_time_s: f32,
        engagement_started_at_session_time_s: f32,
        #[serde(flatten)]
        battle: Option<BattleIdentity>,
    },
    BattleBroken {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        opponent_car_idx: u8,
        final_gap_sec: Option<f32>,
        car_race_position: u8,
        /// Class position of the car `car_race_position` describes. Omitted
        /// when the SDK does not provide one.
        #[serde(skip_serializing_if = "Option::is_none")]
        car_class_position: Option<u8>,
        engagement_started_at_session_time_s: f32,
        #[serde(flatten)]
        battle: Option<BattleIdentity>,
    },
    BattleClosing {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        opponent_car_idx: u8,
        car_race_position: u8,
        /// Class position of the car `car_race_position` describes. Omitted
        /// when the SDK does not provide one.
        #[serde(skip_serializing_if = "Option::is_none")]
        car_class_position: Option<u8>,
        closing_rate_sec_per_lap: f32,
        slope_info: SlopeInfo,
        prior_skirmishes: u32,
        prior_attack_time_s: f32,
        #[serde(flatten)]
        battle: Option<BattleIdentity>,
    },
    HorizonClosing {
        lap: u32,
        session_time: f32,
        attacker_car_idx: u8,
        defender_car_idx: u8,
        attacker_position: u8,
        defender_position: u8,
        current_gap_s: f32,
        closing_rate_sec_per_lap: f32,
        estimated_laps_to_contact: u16,
    },
    HorizonClosingResolved {
        lap: u32,
        session_time: f32,
        attacker_car_idx: u8,
        defender_car_idx: u8,
    },
    RaceGreen {
        lap: u32,
        session_time: f32,
        /// `true` when this is the state the publisher found on connect rather
        /// than a green flag it saw fall.
        synthetic: bool,
        origin: LifecycleOrigin,
    },
    FlagYellowFullCourse {
        lap: u32,
        session_time: f32,
    },
    FlagYellowLocal {
        lap: u32,
        session_time: f32,
        /// Car index of the vehicle that caused the yellow, if determinable.
        trigger_car_idx: Option<u8>,
        /// Player's track position as a fraction (0.0–1.0) at the time of the yellow.
        lap_dist_pct: Option<f32>,
        /// Track sector number, if available.
        sector: Option<u8>,
        /// Classification of the yellow relative to the player.
        scope: FlagScope,
        /// Cross-reference to an `IncidentCluster` bucket, if a recent incident
        /// was the likely cause of this yellow.
        linked_incident_id: Option<u32>,
    },
    RaceCheckered {
        lap: u32,
        session_time: f32,
        /// `true` when the session was already flagged as the publisher connected.
        synthetic: bool,
        origin: LifecycleOrigin,
    },
    IracingConnected {
        lap: u32,
        session_time: f32,
    },
    IracingDisconnected {
        lap: u32,
        session_time: f32,
    },
    DriverEnteredCar {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
    },
    DriverExitedCar {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
    },
    Overtake {
        lap: u32,
        session_time: f32,
        car_idx: u8,
        overtaken_car_idx: Option<u8>,
        position_from: u8,
        position_to: u8,
        positions_gained: u8,
        /// Class position at the end of the previous lap. Omitted when the
        /// SDK does not provide one.
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_from: Option<u8>,
        /// Class position at the end of this lap. An overall pass of a car
        /// from another class leaves it equal to `class_position_from`.
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_to: Option<u8>,
    },
    OvertakeForLead {
        lap: u32,
        session_time: f32,
        car_idx: u8,
        overtaken_car_idx: Option<u8>,
        position_from: u8,
        positions_gained: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_from: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_to: Option<u8>,
    },
    LapCompleted {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        lap_time_s: Option<f32>,
        best_lap_time_s: Option<f32>,
        position: u8,
        /// Position within the car's class, 1-based. Omitted when the SDK does
        /// not provide one (single-class data source, or car unclassified).
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position: Option<u8>,
        pit_frames: u32,
    },
    /// A car entering the pits — any car in the field, not only the rig's
    /// (ADR 0008, "Field-wide pit events"). Fires at the earlier of the
    /// pit-approach edge or `on_pit_road` rising.
    PitEntry {
        lap: u32,
        session_time: f32,
        /// The pitting car.
        car_idx: u8,
        /// Set only when the pitting car is the rig's own, so rig payloads
        /// keep their pre-0.8.19 shape.
        #[serde(skip_serializing_if = "Option::is_none")]
        player_car_idx: Option<u8>,
        position: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position: Option<u8>,
        /// `approach` (surface OnTrack -> AproachingPits) or `pit_road`.
        #[serde(skip_serializing_if = "Option::is_none")]
        detected_by: Option<String>,
    },
    /// A car leaving pit road (debounced) — any car in the field.
    PitExit {
        lap: u32,
        session_time: f32,
        /// The pitting car.
        car_idx: u8,
        /// Set only when the pitting car is the rig's own.
        #[serde(skip_serializing_if = "Option::is_none")]
        player_car_idx: Option<u8>,
        position: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position: Option<u8>,
        /// Time stopped in the pit stall, seconds.
        #[serde(skip_serializing_if = "Option::is_none")]
        stop_s: Option<f32>,
        /// Time on pit road, seconds. Omitted when the car was first seen
        /// already on pit road.
        #[serde(skip_serializing_if = "Option::is_none")]
        pit_lane_s: Option<f32>,
        /// Entry seen and no stall stop.
        #[serde(skip_serializing_if = "Option::is_none")]
        drive_through: Option<bool>,
        /// No entry seen: the stint opened from the garage or the stop was
        /// under way at connect.
        #[serde(skip_serializing_if = "Option::is_none")]
        from_garage: Option<bool>,
    },
    TireDegradation {
        lap: u32,
        session_time: f32,
        lf_temp_c: f32,
        rf_temp_c: f32,
        lr_temp_c: f32,
        rr_temp_c: f32,
        lf_slope_c_per_min: f32,
        rf_slope_c_per_min: f32,
        lr_slope_c_per_min: f32,
        rr_slope_c_per_min: f32,
        hottest_corner: String,
    },
    FuelProjection {
        lap: u32,
        session_time: f32,
        fuel_remaining_l: f32,
        fuel_per_lap_l: f32,
        laps_remaining: f32,
        is_provisional: bool,
    },
    FuelSavingTechnique {
        lap: u32,
        session_time: f32,
        coast_duration_s: f32,
        coast_start_lap_dist_pct: f32,
        coast_start_speed_mps: f32,
    },
    IncidentAlert {
        lap: u32,
        session_time: f32,
        car_idx: u8,
        driver_incident_count: Option<i32>,
        previous_track_surface: i32,
        current_track_surface: i32,
        previous_speed_mps: f32,
        current_speed_mps: f32,
        speed_drop_mps: f32,
        /// Raw, unnormalised magnitude: the speed loss as a fraction of the
        /// prior speed for surface/speed signatures, or the iRacing incident
        /// count delta (1, 2, 4, …) for `incident_count_increase`.
        severity: f32,
        /// Same magnitude mapped onto 0.0–1.0 regardless of `reason`, so a
        /// quality floor can be applied without knowing the signature.
        severity_normalized: f32,
        /// iRacing incident points gained, for `incident_count_increase` only.
        incident_count_delta: Option<i32>,
        reason: String,
        /// The car's black flag (`CarIdxSessionFlags`) was set on the frame
        /// the alert fired: a car slowing to serve a penalty. Omitted when the
        /// SDK does not expose per-car flags. Set by the engine, which has the
        /// frame; the detector leaves it `None`.
        #[serde(skip_serializing_if = "Option::is_none")]
        black_flag: Option<bool>,
    },
    MicroSectorGain {
        lap: u32,
        session_time: f32,
        bucket_from: u8,
        bucket_to: u8,
        lap_dist_pct_from: f32,
        lap_dist_pct_to: f32,
        cumulative_delta_s: f32,
        technique_hint: String,
    },
    MicroSectorLoss {
        lap: u32,
        session_time: f32,
        bucket_from: u8,
        bucket_to: u8,
        lap_dist_pct_from: f32,
        lap_dist_pct_to: f32,
        cumulative_delta_s: f32,
    },
    BrakingProfile {
        lap: u32,
        session_time: f32,
        anchor_bucket: u8,
        brake_point_pct: f32,
        brake_release_pct: f32,
        peak_brake_pct: f32,
        braking_energy: f32,
        entry_speed_mps: f32,
        min_speed_mps: f32,
        throttle_release_pct: f32,
    },
    TrafficIntercept {
        lap: u32,
        session_time: f32,
        leader_car_idx: u8,
        traffic_car_idx: u8,
        cross_class: bool,
        distance_m: f32,
        relative_speed_mps: f32,
        time_to_intercept_s: f32,
        intercept_bucket: u8,
        intercept_lap_dist_pct: f32,
        /// Absolute iRacing SessionTime (seconds) at which the intercept is
        /// predicted to occur: `session_time + time_to_intercept_s`.
        /// Use this instead of `time_to_intercept_s` to compute remaining
        /// lead time at read time — it is invariant to pipeline latency.
        predicted_intercept_session_time: f32,
    },
    VulnerabilityAlert {
        lap: u32,
        session_time: f32,
        vulnerability: f32,
        defender_idx: u8,
        attacker_idx: u8,
        tire_contribution: f32,
        closing_contribution: f32,
        proximity_contribution: f32,
        fuel_contribution: f32,
    },
    VulnerabilityResolved {
        lap: u32,
        session_time: f32,
        defender_idx: u8,
        attacker_idx: u8,
    },
    IncidentCluster {
        lap: u32,
        session_time: f32,
        session_tick: i64,
        incident_id: u32,
        bucket: u8,
        lap_dist_pct_from: f32,
        lap_dist_pct_to: f32,
        car_idxs: Vec<u8>,
        participants: Vec<IncidentParticipant>,
        /// How many cars are involved, raw. On the wire since contract
        /// revision 2; kept unchanged for consumers already deployed.
        severity: f32,
        /// The car count mapped onto 0.0–1.0 — a measure of how much of the
        /// field is caught up, not of how hard anyone hit. Deployed consumers
        /// escalate on it, so its meaning must not change: the violence of
        /// the incident is `impact_normalized`.
        severity_normalized: f32,
        /// Largest `severity_normalized` among `hard_events`, 0.0–1.0: how
        /// hard the hardest hit was.
        impact_normalized: f32,
        /// Most-culpable / dominant car in the incident — the car of the
        /// earliest corroborating hard event.
        primary_car_idx: Option<u8>,
        /// Coarse classification of the incident (e.g. `"Incident"`).
        incident_type: Option<String>,
        /// Session time at which the detector emitted the cluster.
        /// `session_time` is the incident onset (earliest hard event); a
        /// replay seek should use `session_time`, not this.
        detected_session_time: f32,
        /// Car whose hard event triggered the cluster — same as
        /// `primary_car_idx`, named for the replay/focus consumer.
        trigger_car_idx: Option<u8>,
        /// Every hard event that corroborated this cluster.
        hard_events: Vec<IncidentHardEvent>,
        /// How the cluster was corroborated:
        /// `"slowed_and_hard_event"` or `"multiple_hard_events"`.
        corroboration: Option<String>,
    },
    IncidentClusterResolved {
        lap: u32,
        session_time: f32,
        session_tick: i64,
        incident_id: u32,
        bucket: u8,
        started_session_time: f32,
        started_session_tick: i64,
        car_idxs: Vec<u8>,
    },
    TrafficCompressionZone {
        lap: u32,
        session_time: f32,
        battle_attacker_idx: u8,
        battle_defender_idx: u8,
        window_start_pct: f32,
        window_end_pct: f32,
        traffic_car_idxs: Vec<u8>,
        compression_score: u8,
        first_intercept_car_idx: u8,
        first_intercept_time_s: f32,
        first_intercept_bucket: u8,
    },
    PublisherHello {
        lap: u32,
        session_time: f32,
        version: String,
        scope: String,
    },
    PublisherGoodbye {
        lap: u32,
        session_time: f32,
        /// Machine-readable cause: `shutdown` or `session_transition`.
        reason: String,
        /// Sub-session the publisher is leaving, when the goodbye announces
        /// a transition. The envelope's `subSessionId` is always the live one.
        previous_sub_session_id: Option<i64>,
    },
    PublisherHeartbeat {
        lap: u32,
        session_time: f32,
        version: String,
        events_enqueued_total: u64,
    },
    /// Driver pressed their bound "focus on me" wheel button. Car-scoped so
    /// the sandbox can resolve the requesting car from the roster.
    FocusMeRequested {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        /// Idempotency key — stable across transport retries.
        request_id: String,
        /// Monotonic per-publisher counter, orders presses inside one tick.
        press_seq: u64,
        /// Stable driver identity: `user:<iRacing userId>` or `name:<normalized>`.
        driver_id: String,
        rig_id: String,
        /// `wheel_button` or `simulated`.
        source: String,
        button: u16,
        /// Wall-clock milliseconds since the Unix epoch.
        requested_at_ms: i64,
        /// Airtime the requesting driver asked for, in milliseconds.
        dwell_ms: u32,
    },
    /// Driver pressed their bound "replay last incident" wheel button.
    /// Car-scoped because the Director looks for an incident involving the
    /// requesting driver's car first.
    ReplayRequested {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        /// What to replay. Always `last_incident` today.
        target: String,
        /// Idempotency key — stable across transport retries.
        request_id: String,
        /// Monotonic per-publisher counter, orders presses inside one tick.
        press_seq: u64,
        /// Stable driver identity: `user:<iRacing userId>` or `name:<normalized>`.
        driver_id: String,
        rig_id: String,
        /// `wheel_button` or `simulated`.
        source: String,
        button: u16,
        /// Wall-clock milliseconds since the Unix epoch.
        requested_at_ms: i64,
    },
    /// Driver answered the broadcast agent's pending yes/no question.
    DriverApprovalAnswered {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        /// Idempotency key — stable across transport retries.
        request_id: String,
        /// Monotonic per-publisher counter, orders presses inside one tick.
        press_seq: u64,
        /// Stable driver identity: `user:<iRacing userId>` or `name:<normalized>`.
        driver_id: String,
        rig_id: String,
        /// `wheel_button` or `simulated`.
        source: String,
        button: u16,
        /// Wall-clock milliseconds since the Unix epoch.
        requested_at_ms: i64,
        answer: String,
    },
    /// Periodic state of the driver at the wheel of this rig, emitted on a
    /// wall-clock cadence regardless of whether anything notable happened.
    ///
    /// The consumer needs a steady supply of material for the drivers it is
    /// meant to cover: a rig that produces no narrative events for minutes at a
    /// time otherwise looks stale next to a busy midfield battle.
    DriverMaterial {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        position: u8,
        /// Position within the car's class, 1-based. Omitted when the SDK does
        /// not provide one (single-class data source, or car unclassified).
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position: Option<u8>,
        laps_completed: i32,
        lap_dist_pct: f32,
        last_lap_time_s: Option<f32>,
        best_lap_time_s: Option<f32>,
        /// Gap to the car ahead in race order, seconds. `None` when nobody is
        /// within a credible battle gap.
        gap_ahead_s: Option<f32>,
        car_ahead_idx: Option<u8>,
        gap_behind_s: Option<f32>,
        car_behind_idx: Option<u8>,
        /// `last_lap_time_s - best_lap_time_s`; negative on the driver's best lap.
        delta_to_best_s: Option<f32>,
        /// Anchor bucket whose time `sector_delta_to_best_s` describes.
        sector_bucket: Option<u8>,
        /// Time in the most recently completed anchor sector against the
        /// driver's own best for that sector. Negative means quicker.
        sector_delta_to_best_s: Option<f32>,
        /// Movement of `gap_ahead_s` since the previous `DRIVER_MATERIAL`.
        gap_ahead_trend: GapTrend,
        gap_behind_trend: GapTrend,
        /// Whether the driver is taking time out of their own reference.
        effort: DriverEffort,
        on_pit_road: bool,
        track_surface: i32,
        speed_mps: f32,
        fuel_level_l: f32,
        incident_count: i32,
        session_state: i32,
        /// Wall-clock seconds since the previous `DRIVER_MATERIAL` from this rig.
        interval_s: f32,
    },
    /// The rig's own car took the checkered flag: the result of this car's
    /// session, read at the moment it crossed the line with the flag out.
    ///
    /// `RACE_CHECKERED` marks the flag falling for the overall leader; the
    /// rest of the field is still racing until each car reaches the line, so a
    /// standings snapshot taken at `RACE_CHECKERED` is not this car's result.
    /// Emitted at most once per iRacing session (`SessionNum`), in whatever
    /// kind of session went checkered — the envelope's `context.sessionType`
    /// says which. Not emitted when the publisher connected with the flag
    /// already out (it cannot tell whether the car had finished) or when the
    /// car never reaches the line.
    CarFinished {
        lap: u32,
        session_time: f32,
        player_car_idx: u8,
        /// Overall position at the line. 0 = unclassified.
        position: u8,
        /// Position within the car's class, 1-based. Omitted when the SDK does
        /// not provide one (single-class data source, or car unclassified).
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position: Option<u8>,
        /// Laps this car completed, the finishing lap included.
        laps_completed: i32,
        best_lap_time_s: Option<f32>,
        last_lap_time_s: Option<f32>,
        /// The rig driver's own incident count (`PlayerCarMyIncidentCount`),
        /// as on `DRIVER_MATERIAL`.
        incident_count: i32,
        /// Incident count of the driver in the car at the flag
        /// (`PlayerCarDriverIncidentCount`). Omitted when the SDK does not
        /// expose it.
        #[serde(skip_serializing_if = "Option::is_none")]
        driver_incident_count: Option<i32>,
        /// Incident count of the whole team (`PlayerCarTeamIncidentCount`).
        /// Omitted when the SDK does not expose it.
        #[serde(skip_serializing_if = "Option::is_none")]
        team_incident_count: Option<i32>,
    },
    /// What became of a car in the seconds after a hard incident signal: one
    /// per car per incident, emitted when the watch on the car closes —
    /// `window_seconds` after the onset, or at once when the car leaves the
    /// world. `session_time` is when it was emitted; `onset_session_time` is
    /// the hard event, equal to the `session_time` of that car's
    /// `INCIDENT_ALERT`.
    IncidentOutcome {
        lap: u32,
        session_time: f32,
        car_idx: u8,
        onset_session_time: f32,
        /// The cluster this car's incident belongs to. Omitted for a
        /// single-car incident; the join key is then the car and
        /// `onset_session_time`.
        #[serde(skip_serializing_if = "Option::is_none")]
        incident_id: Option<u32>,
        /// How long the car was watched.
        window_seconds: f32,
        /// Time in the world, off pit road and not moving along the track.
        stopped_seconds: f32,
        /// Time on the off-track surface.
        off_track_seconds: f32,
        /// The car left the world inside the window: tow, retirement or
        /// disconnect.
        left_world: bool,
        /// The car was on pit road at some point inside the window.
        pitted: bool,
        /// The car travelled against the direction of the lap.
        went_backwards: bool,
        /// Overall position at the onset and at the end of the window. All
        /// three position keys are omitted when the car had no position.
        #[serde(skip_serializing_if = "Option::is_none")]
        position_from: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        position_to: Option<u8>,
        /// `position_to - position_from`, never below zero.
        #[serde(skip_serializing_if = "Option::is_none")]
        places_lost: Option<u8>,
        /// Omitted when the SDK has no class position.
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_from: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        class_position_to: Option<u8>,
        /// How much of its speed the car really lost: `(peak − lowest) /
        /// peak`, 0 to 1, from the speed before the hard event to the lowest
        /// seen in the first `PEAK_LOSS_WINDOW_S` after it. 1.0 when the car
        /// left the world inside that time. The alert's own
        /// `severity_normalized` is taken at the detection threshold, so it
        /// cannot tell a lift from a crash. Omitted when there was no speed to
        /// measure against.
        #[serde(skip_serializing_if = "Option::is_none")]
        peak_speed_loss_normalized: Option<f32>,
        /// The lowest speed in that time, m/s. Omitted with the key above.
        #[serde(skip_serializing_if = "Option::is_none")]
        lowest_speed_mps: Option<f32>,
        /// The repair flag (meatball) was set at some sample in the window.
        /// This and the three flag keys below are omitted when the SDK does
        /// not expose `CarIdxSessionFlags`.
        #[serde(skip_serializing_if = "Option::is_none")]
        repair_flag: Option<bool>,
        /// The black flag was set at some sample in the window.
        #[serde(skip_serializing_if = "Option::is_none")]
        black_flag: Option<bool>,
        /// The black flag was already set when the hard event fired: a car
        /// slowing to serve a penalty, not a car that crashed.
        #[serde(skip_serializing_if = "Option::is_none")]
        black_flag_at_onset: Option<bool>,
        /// The disqualify flag was set at some sample in the window.
        #[serde(skip_serializing_if = "Option::is_none")]
        disqualified: Option<bool>,
    },
    /// The publisher discarded all session-scoped state because iRacing moved to
    /// a different session. Consumers should drop cached car indices, battles,
    /// and driver bindings for `previous_sub_session_id` when they see this.
    SessionReset {
        lap: u32,
        session_time: f32,
        previous_sub_session_id: Option<i64>,
        sub_session_id: i64,
        previous_session_num: Option<i32>,
        session_num: i32,
        /// Session clock the publisher last saw before the reset, when the reset
        /// was a clock restart inside one sub-session.
        previous_session_time: Option<f32>,
        /// Machine-readable cause: `sub_session_changed` or
        /// `session_clock_restarted`.
        reason: String,
    },
    /// Session lifecycle beyond the flags: which session this is, what phase
    /// it is in, and whether a change is imminent. Emitted on connect, on
    /// every `SessionNum`/`SessionState` change, and once when the session
    /// clock runs into its final stretch.
    SessionState {
        lap: u32,
        session_time: f32,
        session_num: i32,
        previous_session_num: Option<i32>,
        /// Raw `SessionType` from `SessionInfo`, e.g. `Lone Qualify`.
        session_type: Option<String>,
        session_kind: SessionKind,
        /// Raw iRacing `SessionState` value.
        session_state: i32,
        session_state_name: SessionStateName,
        previous_session_state: Option<i32>,
        phase: SessionPhase,
        previous_phase: Option<SessionPhase>,
        reason: SessionStateReason,
        /// `true` when this describes state the publisher inherited on
        /// connect rather than a transition it observed.
        synthetic: bool,
        /// iRacing `SessionTimeRemain`, seconds. `None` when the variable is
        /// absent or the session is untimed.
        session_time_remain_s: Option<f64>,
        /// iRacing `SessionLapsRemainEx`. `None` when absent or unlimited.
        session_laps_remain: Option<i32>,
        /// The session is ending: checkered/cool-down, or the clock is inside
        /// the imminent-change window.
        session_change_imminent: bool,
    },
    /// Driver pressed their bound pause/resume button. Rig-scoped: it acts on
    /// the broadcast agent, not on a car.
    BroadcastControlRequested {
        lap: u32,
        session_time: f32,
        /// Always `toggle` — the sandbox owns pause/resume state.
        action: String,
        request_id: String,
        press_seq: u64,
        driver_id: String,
        rig_id: String,
        source: String,
        button: u16,
        requested_at_ms: i64,
    },
}

/// Discriminant of [`RaceEvent`]: one variant per emitted event type, with the
/// payload fields stripped.
///
/// This exists so the wire contract can be enumerated without constructing an
/// event of every variant. [`RaceEvent::kind`] and [`RaceEventKind::scope`] are
/// exhaustive matches, so a new `RaceEvent` variant does not compile until it is
/// registered here and given a scope, and the catalog contract test then fails
/// until `contracts/publisher-event-catalog.json` is regenerated — which is the
/// signal that Race Control's ingest catalog needs the new type too.
///
/// `serialize_all` mirrors the `rename_all` on `RaceEvent`, so
/// [`RaceEventKind::event_type`] is the same string serde writes to the
/// envelope's `type` field.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Display, EnumIter)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum RaceEventKind {
    BattleEngaged,
    BattleBroken,
    BattleClosing,
    HorizonClosing,
    HorizonClosingResolved,
    RaceGreen,
    FlagYellowFullCourse,
    FlagYellowLocal,
    RaceCheckered,
    IracingConnected,
    IracingDisconnected,
    DriverEnteredCar,
    DriverExitedCar,
    Overtake,
    OvertakeForLead,
    LapCompleted,
    PitEntry,
    PitExit,
    TireDegradation,
    FuelProjection,
    FuelSavingTechnique,
    IncidentAlert,
    MicroSectorGain,
    MicroSectorLoss,
    BrakingProfile,
    TrafficIntercept,
    VulnerabilityAlert,
    VulnerabilityResolved,
    IncidentCluster,
    IncidentClusterResolved,
    TrafficCompressionZone,
    PublisherHello,
    PublisherGoodbye,
    PublisherHeartbeat,
    FocusMeRequested,
    ReplayRequested,
    DriverApprovalAnswered,
    DriverMaterial,
    SessionReset,
    BroadcastControlRequested,
    SessionState,
    CarFinished,
    IncidentOutcome,
}

impl RaceEventKind {
    /// Every event type the publisher can emit, in declaration order.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::iter()
    }

    /// Wire value of the envelope's `type` field, e.g. `"BATTLE_ENGAGED"`.
    pub fn event_type(self) -> String {
        self.to_string()
    }

    pub fn scope(self) -> EventScope {
        match self {
            Self::RaceGreen
            | Self::RaceCheckered
            | Self::FlagYellowFullCourse
            | Self::SessionReset
            | Self::SessionState => EventScope::SessionScoped,
            Self::PublisherHello
            | Self::PublisherGoodbye
            | Self::PublisherHeartbeat
            | Self::IracingConnected
            | Self::IracingDisconnected
            | Self::BroadcastControlRequested => EventScope::RigScoped,
            Self::BattleEngaged
            | Self::BattleBroken
            | Self::BattleClosing
            | Self::HorizonClosing
            | Self::HorizonClosingResolved
            | Self::FlagYellowLocal
            | Self::DriverEnteredCar
            | Self::DriverExitedCar
            | Self::Overtake
            | Self::OvertakeForLead
            | Self::LapCompleted
            | Self::PitEntry
            | Self::PitExit
            | Self::TireDegradation
            | Self::FuelProjection
            | Self::FuelSavingTechnique
            | Self::IncidentAlert
            | Self::MicroSectorGain
            | Self::MicroSectorLoss
            | Self::BrakingProfile
            | Self::TrafficIntercept
            | Self::VulnerabilityAlert
            | Self::VulnerabilityResolved
            | Self::IncidentCluster
            | Self::IncidentClusterResolved
            | Self::TrafficCompressionZone
            | Self::DriverMaterial
            | Self::CarFinished
            | Self::IncidentOutcome
            | Self::FocusMeRequested
            | Self::ReplayRequested
            | Self::DriverApprovalAnswered => EventScope::CarScoped,
        }
    }
}

impl RaceEvent {
    pub fn kind(&self) -> RaceEventKind {
        match self {
            Self::BattleEngaged { .. } => RaceEventKind::BattleEngaged,
            Self::BattleBroken { .. } => RaceEventKind::BattleBroken,
            Self::BattleClosing { .. } => RaceEventKind::BattleClosing,
            Self::HorizonClosing { .. } => RaceEventKind::HorizonClosing,
            Self::HorizonClosingResolved { .. } => RaceEventKind::HorizonClosingResolved,
            Self::RaceGreen { .. } => RaceEventKind::RaceGreen,
            Self::FlagYellowFullCourse { .. } => RaceEventKind::FlagYellowFullCourse,
            Self::FlagYellowLocal { .. } => RaceEventKind::FlagYellowLocal,
            Self::RaceCheckered { .. } => RaceEventKind::RaceCheckered,
            Self::IracingConnected { .. } => RaceEventKind::IracingConnected,
            Self::IracingDisconnected { .. } => RaceEventKind::IracingDisconnected,
            Self::DriverEnteredCar { .. } => RaceEventKind::DriverEnteredCar,
            Self::DriverExitedCar { .. } => RaceEventKind::DriverExitedCar,
            Self::Overtake { .. } => RaceEventKind::Overtake,
            Self::OvertakeForLead { .. } => RaceEventKind::OvertakeForLead,
            Self::LapCompleted { .. } => RaceEventKind::LapCompleted,
            Self::PitEntry { .. } => RaceEventKind::PitEntry,
            Self::PitExit { .. } => RaceEventKind::PitExit,
            Self::TireDegradation { .. } => RaceEventKind::TireDegradation,
            Self::FuelProjection { .. } => RaceEventKind::FuelProjection,
            Self::FuelSavingTechnique { .. } => RaceEventKind::FuelSavingTechnique,
            Self::IncidentAlert { .. } => RaceEventKind::IncidentAlert,
            Self::MicroSectorGain { .. } => RaceEventKind::MicroSectorGain,
            Self::MicroSectorLoss { .. } => RaceEventKind::MicroSectorLoss,
            Self::BrakingProfile { .. } => RaceEventKind::BrakingProfile,
            Self::TrafficIntercept { .. } => RaceEventKind::TrafficIntercept,
            Self::VulnerabilityAlert { .. } => RaceEventKind::VulnerabilityAlert,
            Self::VulnerabilityResolved { .. } => RaceEventKind::VulnerabilityResolved,
            Self::IncidentCluster { .. } => RaceEventKind::IncidentCluster,
            Self::IncidentClusterResolved { .. } => RaceEventKind::IncidentClusterResolved,
            Self::TrafficCompressionZone { .. } => RaceEventKind::TrafficCompressionZone,
            Self::PublisherHello { .. } => RaceEventKind::PublisherHello,
            Self::PublisherGoodbye { .. } => RaceEventKind::PublisherGoodbye,
            Self::PublisherHeartbeat { .. } => RaceEventKind::PublisherHeartbeat,
            Self::FocusMeRequested { .. } => RaceEventKind::FocusMeRequested,
            Self::ReplayRequested { .. } => RaceEventKind::ReplayRequested,
            Self::DriverApprovalAnswered { .. } => RaceEventKind::DriverApprovalAnswered,
            Self::DriverMaterial { .. } => RaceEventKind::DriverMaterial,
            Self::SessionReset { .. } => RaceEventKind::SessionReset,
            Self::SessionState { .. } => RaceEventKind::SessionState,
            Self::BroadcastControlRequested { .. } => RaceEventKind::BroadcastControlRequested,
            Self::CarFinished { .. } => RaceEventKind::CarFinished,
            Self::IncidentOutcome { .. } => RaceEventKind::IncidentOutcome,
        }
    }

    pub fn event_scope(&self) -> EventScope {
        self.kind().scope()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_kind_classifies_iracing_session_type_strings() {
        assert_eq!(
            SessionKind::from_session_type(Some("Practice")),
            SessionKind::Practice
        );
        assert_eq!(
            SessionKind::from_session_type(Some("Warmup")),
            SessionKind::Practice
        );
        assert_eq!(
            SessionKind::from_session_type(Some("Lone Qualify")),
            SessionKind::Qualifying
        );
        assert_eq!(
            SessionKind::from_session_type(Some("Open Qualify")),
            SessionKind::Qualifying
        );
        assert_eq!(
            SessionKind::from_session_type(Some("Race")),
            SessionKind::Race
        );
        assert_eq!(
            SessionKind::from_session_type(Some("Heat Race")),
            SessionKind::Race
        );
        assert_eq!(SessionKind::from_session_type(None), SessionKind::Unknown);
        assert_eq!(
            SessionKind::from_session_type(Some("")),
            SessionKind::Unknown
        );
    }

    #[test]
    fn session_phase_uses_the_kind_to_read_the_state() {
        use SessionStateName as S;
        assert_eq!(
            SessionPhase::derive(SessionKind::Race, S::GetInCar),
            SessionPhase::RaceGridding
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Race, S::ParadeLaps),
            SessionPhase::RaceFormation
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Qualifying, S::Racing),
            SessionPhase::QualifyingHotlaps
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Qualifying, S::Checkered),
            SessionPhase::QualifyingClosed
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Practice, S::Racing),
            SessionPhase::PracticeOpen
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Practice, S::GetInCar),
            SessionPhase::Pending
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Unknown, S::Racing),
            SessionPhase::RaceGreen
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Race, S::CoolDown),
            SessionPhase::CoolDown
        );
        assert_eq!(
            SessionPhase::derive(SessionKind::Race, S::Unknown),
            SessionPhase::Pending
        );
    }
}
