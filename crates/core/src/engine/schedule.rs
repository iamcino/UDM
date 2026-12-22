//! B2 schedule evaluation: a pure function of (policy, zone, clock, ledger).
//!
//! Nothing here touches the engine, the store or the OS. The caller supplies
//! the current instant and a [`Zone`], and gets back a [`Decision`]; acting on
//! it is the coordinator's job. That split is what makes the DST, sleep and
//! clock-jump cases testable with an injected clock instead of a real wait.
//!
//! Two rules drive the whole design:
//!
//! * An occurrence is named by its LOCAL wall time, not by an instant. A
//!   repeated hour therefore produces two instants with one key, and the
//!   ledger fires it at most once.
//! * Reconciliation looks at the CURRENT window only. A start missed while the
//!   machine slept is skipped, never replayed.

use std::collections::BTreeSet;
use std::fmt;

/// Seconds since the Unix epoch, UTC. Wall clock: it may jump backwards.
pub type Utc = i64;

const SECS_PER_DAY: i64 = 86_400;

/// A calendar date in the schedule's own zone, with no offset attached.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl fmt::Debug for LocalDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A wall-clock time of day, with no offset attached.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalTime {
    pub hour: u32,
    pub minute: u32,
}

impl fmt::Debug for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl LocalTime {
    pub fn new(hour: u32, minute: u32) -> Result<Self, ScheduleError> {
        if hour > 23 || minute > 59 {
            return Err(ScheduleError::InvalidTime { hour, minute });
        }
        Ok(Self { hour, minute })
    }

    fn secs(self) -> i64 {
        self.hour as i64 * 3600 + self.minute as i64 * 60
    }
}

/// A date and time as written on a wall calendar in the schedule's zone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Naive(pub LocalDate, pub LocalTime);

impl fmt::Debug for Naive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}T{:?}", self.0, self.1)
    }
}

impl Naive {
    /// The wall time shown at `utc` by a clock `offset` seconds east of UTC.
    pub fn at_offset(utc: Utc, offset: i32) -> Self {
        Self::from_secs(utc + i64::from(offset))
    }

    /// The next moment, today or tomorrow, when the clock reads `time`.
    pub fn next_at(self, time: LocalTime) -> Self {
        let today = Naive(self.0, time);
        if today > self {
            today
        } else {
            Naive(self.0.plus_days(1), time)
        }
    }

    fn secs(self) -> i64 {
        self.0.days() * SECS_PER_DAY + self.1.secs()
    }

    fn from_secs(secs: i64) -> Self {
        let day = secs.div_euclid(SECS_PER_DAY);
        let rest = secs.rem_euclid(SECS_PER_DAY);
        Naive(
            LocalDate::from_days(day),
            LocalTime {
                hour: (rest / 3600) as u32,
                minute: (rest % 3600 / 60) as u32,
            },
        )
    }
}

impl LocalDate {
    pub fn new(year: i32, month: u32, day: u32) -> Result<Self, ScheduleError> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return Err(ScheduleError::InvalidDate { year, month, day });
        }
        Ok(Self { year, month, day })
    }

    /// Days since 1970-01-01 (proleptic Gregorian, Hinnant's civil algorithm).
    fn days(self) -> i64 {
        let (y, m, d) = (self.year as i64, self.month as i64, self.day as i64);
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn from_days(z: i64) -> Self {
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Self {
            year: (if month <= 2 { y + 1 } else { y }) as i32,
            month,
            day,
        }
    }

    fn plus_days(self, n: i64) -> Self {
        Self::from_days(self.days() + n)
    }

    /// 0 = Sunday .. 6 = Saturday.
    pub fn weekday(self) -> u32 {
        (self.days() + 4).rem_euclid(7) as u32
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Sunday is bit 0, matching [`LocalDate::weekday`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeekdaySet(u8);

impl WeekdaySet {
    pub const EMPTY: Self = Self(0);

    pub fn from_days(days: impl IntoIterator<Item = u32>) -> Result<Self, ScheduleError> {
        let mut bits = 0u8;
        for d in days {
            if d > 6 {
                return Err(ScheduleError::InvalidWeekday(d));
            }
            bits |= 1 << d;
        }
        Ok(Self(bits))
    }

    pub fn contains(self, day: u32) -> bool {
        day <= 6 && self.0 & (1 << day) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn days(self) -> impl Iterator<Item = u32> {
        (0..7).filter(move |day| self.contains(*day))
    }
}

/// How a wall-clock time maps onto the UTC timeline in a particular zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Unique(Utc),
    /// Spring forward: this wall time never happens. `resumes_at` is the first
    /// instant after the jump.
    Gap {
        resumes_at: Utc,
    },
    /// Fall back: this wall time happens twice.
    Ambiguous {
        earlier: Utc,
        later: Utc,
    },
}

/// The zone's rules, injected so tests can drive real DST shapes without an
/// OS timezone database. Core deliberately owns no tz database and no `unsafe`.
/// [`WindowsZoneRule`] is plain data captured by `udm-host`; this crate never
/// calls the OS.
pub trait Zone: fmt::Debug + Send + Sync {
    /// Offset east of UTC in seconds at an instant.
    fn offset_at(&self, utc: Utc) -> i32;
    fn resolve(&self, local: Naive) -> Resolution;
}

/// A zone with no transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedZone {
    pub offset: i32,
}

impl Zone for FixedZone {
    fn offset_at(&self, _utc: Utc) -> i32 {
        self.offset
    }

    fn resolve(&self, local: Naive) -> Resolution {
        Resolution::Unique(local.secs() - self.offset as i64)
    }
}

impl fmt::Display for LocalDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl fmt::Display for Naive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// `text` split at `mark` into plain decimal numbers.
fn numbers<const N: usize>(text: &str, mark: char) -> Option<[u32; N]> {
    let mut parts = text.split(mark);
    let mut out = [0u32; N];
    for slot in &mut out {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 4 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// `HH:MM`, 24 hours. `7:5` is accepted as `07:05`.
impl std::str::FromStr for LocalTime {
    type Err = ScheduleError;

    fn from_str(text: &str) -> Result<Self, ScheduleError> {
        let [hour, minute] = numbers(text.trim(), ':').ok_or(ScheduleError::NotATime)?;
        Self::new(hour, minute)
    }
}

/// `YYYY-MM-DD`.
impl std::str::FromStr for LocalDate {
    type Err = ScheduleError;

    fn from_str(text: &str) -> Result<Self, ScheduleError> {
        let [year, month, day] = numbers(text, '-').ok_or(ScheduleError::NotATime)?;
        Self::new(year as i32, month, day)
    }
}

/// `YYYY-MM-DDTHH:MM`.
impl std::str::FromStr for Naive {
    type Err = ScheduleError;

    fn from_str(text: &str) -> Result<Self, ScheduleError> {
        let (date, time) = text.split_once('T').ok_or(ScheduleError::NotATime)?;
        Ok(Self(date.parse()?, time.parse()?))
    }
}

/// The computer's own zone, asked live. A schedule follows the clock the
/// person sees, so it must not freeze the zone it was saved in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemZone;

impl Zone for SystemZone {
    fn offset_at(&self, utc: Utc) -> i32 {
        crate::util::local_offset_secs(utc) as i32
    }

    fn resolve(&self, local: Naive) -> Resolution {
        resolve_by_offsets(local, |utc| self.offset_at(utc))
    }
}

/// Map a wall time using only "what is the offset at this instant". The
/// offsets in force a day either side are the only ones that can apply.
fn resolve_by_offsets(local: Naive, offset_at: impl Fn(Utc) -> i32) -> Resolution {
    let wall = local.secs();
    let before = offset_at(wall - SECS_PER_DAY);
    let after = offset_at(wall + SECS_PER_DAY);
    let mut hits: Vec<Utc> = [before, after]
        .into_iter()
        .map(|offset| (wall - i64::from(offset), offset))
        .filter(|(utc, offset)| offset_at(*utc) == *offset)
        .map(|(utc, _)| utc)
        .collect();
    hits.sort_unstable();
    hits.dedup();
    match hits.as_slice() {
        [utc] => Resolution::Unique(*utc),
        [earlier, .., later] => Resolution::Ambiguous {
            earlier: *earlier,
            later: *later,
        },
        [] => {
            // The clock jumped over this time. Find the jump between the two
            // candidate instants, which is less than a day wide.
            let mut low = wall - i64::from(before.max(after));
            let mut high = wall - i64::from(before.min(after));
            while high - low > 1 {
                let middle = low + (high - low) / 2;
                if offset_at(middle) == before {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            Resolution::Gap { resumes_at: high }
        }
    }
}

/// One Win32 transition date. `month == 0` means the transition is absent.
/// `day_of_week` is 0 = Sunday .. 6 = Saturday. `occurrence` is 1..4, or 5
/// for the last weekday of the month. The wall time is the local time in the
/// offset that is active before the jump, which is how Win32 records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneTransition {
    pub month: u16,
    pub day_of_week: u16,
    pub occurrence: u16,
    pub hour: u16,
    pub minute: u16,
}

/// The Windows zone rule a later schedule save stores beside the policy.
/// `key_name` is `TimeZoneKeyName` (`SE Asia Standard Time`, not an IANA id)
/// and is what the caller copies into [`Policy::zone_id`]. Biases are the
/// Win32 minute values, unchanged. East-of-UTC seconds are
/// `-(bias + active_bias) * 60`.
///
/// `month == 0` or [`Self::daylight_disabled`] is a fixed standard offset.
/// Otherwise the transition whose offset increases is the gap, and the one
/// whose offset decreases is the repeated hour. Which month that is depends
/// on the biases, not on a hemisphere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsZoneRule {
    pub key_name: String,
    pub bias_minutes: i32,
    pub standard_bias_minutes: i32,
    pub daylight_bias_minutes: i32,
    pub standard: ZoneTransition,
    pub daylight: ZoneTransition,
    pub daylight_disabled: bool,
}

#[derive(Clone, Copy)]
struct Jump {
    at: Utc,
    offset_before: i32,
    offset_after: i32,
}

impl WindowsZoneRule {
    fn standard_offset(&self) -> i32 {
        -(self.bias_minutes + self.standard_bias_minutes) * 60
    }

    fn daylight_offset(&self) -> i32 {
        -(self.bias_minutes + self.daylight_bias_minutes) * 60
    }

    fn is_fixed(&self) -> bool {
        self.daylight_disabled || self.standard.month == 0 || self.daylight.month == 0
    }

    fn jumps(&self, year: i32) -> [Option<Jump>; 2] {
        [
            // DaylightDate: standard time -> daylight time, wall clock in standard.
            self.jump(
                year,
                self.daylight,
                self.standard_offset(),
                self.daylight_offset(),
            ),
            // StandardDate: daylight time -> standard time, wall clock in daylight.
            self.jump(
                year,
                self.standard,
                self.daylight_offset(),
                self.standard_offset(),
            ),
        ]
    }

    fn jump(&self, year: i32, spec: ZoneTransition, before: i32, after: i32) -> Option<Jump> {
        if spec.hour > 23 || spec.minute > 59 {
            return None;
        }
        let date = nth_weekday(year, spec.month, spec.day_of_week, spec.occurrence)?;
        let local = Naive(
            date,
            LocalTime {
                hour: u32::from(spec.hour),
                minute: u32::from(spec.minute),
            },
        );
        Some(Jump {
            at: local.secs() - i64::from(before),
            offset_before: before,
            offset_after: after,
        })
    }

    fn jump_covering(&self, utc: Utc) -> Option<Jump> {
        let year = LocalDate::from_days(utc.div_euclid(SECS_PER_DAY)).year;
        let mut chosen: Option<Jump> = None;
        for y in (year - 1)..=(year + 1) {
            for jump in self.jumps(y).into_iter().flatten() {
                if jump.at <= utc && chosen.map(|prev| jump.at >= prev.at).unwrap_or(true) {
                    chosen = Some(jump);
                }
            }
        }
        chosen
    }
}

impl Zone for WindowsZoneRule {
    fn offset_at(&self, utc: Utc) -> i32 {
        if self.is_fixed() {
            return self.standard_offset();
        }
        self.jump_covering(utc)
            .map(|jump| jump.offset_after)
            .unwrap_or_else(|| self.standard_offset())
    }

    fn resolve(&self, local: Naive) -> Resolution {
        let standard = self.standard_offset();
        if self.is_fixed() {
            return Resolution::Unique(local.secs() - i64::from(standard));
        }
        let daylight = self.daylight_offset();
        let mut hits = Vec::new();
        for off in [standard, daylight] {
            let t = local.secs() - i64::from(off);
            if self.offset_at(t) == off {
                hits.push(t);
            }
        }
        hits.sort_unstable();
        hits.dedup();
        match hits.as_slice() {
            [t] => Resolution::Unique(*t),
            [earlier, later] => Resolution::Ambiguous {
                earlier: *earlier,
                later: *later,
            },
            [] => {
                let want = local.secs();
                for y in (local.0.year - 1)..=(local.0.year + 1) {
                    for jump in self.jumps(y).into_iter().flatten() {
                        if jump.offset_after <= jump.offset_before {
                            continue;
                        }
                        let start = jump.at + i64::from(jump.offset_before);
                        let end = jump.at + i64::from(jump.offset_after);
                        if want >= start && want < end {
                            return Resolution::Gap {
                                resumes_at: jump.at,
                            };
                        }
                    }
                }
                Resolution::Unique(local.secs() - i64::from(standard))
            }
            _ => Resolution::Ambiguous {
                earlier: hits[0],
                later: hits[hits.len() - 1],
            },
        }
    }
}

/// The civil minute in force at `utc`, together with the offset that produces it.
/// Both passes of a repeated hour share `minute` and differ in `offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalMinute {
    /// Civil minutes since 1970-01-01 00:00 in this zone.
    pub minute: i64,
    pub offset: i32,
}

pub fn local_minute(zone: &dyn Zone, utc: Utc) -> LocalMinute {
    let offset = zone.offset_at(utc);
    LocalMinute {
        minute: (utc + i64::from(offset)).div_euclid(60),
        offset,
    }
}

/// The first instant strictly after `now` whose [`local_minute`] differs.
/// That is the next local minute boundary, including a spring-forward jump
/// that skips a minute. It is at most 60 seconds ahead: a fall-back changes
/// the offset, so the repeated labels are still distinct instants.
pub fn next_local_minute_boundary(zone: &dyn Zone, now: Utc) -> Utc {
    let here = local_minute(zone, now);
    let limit = now.saturating_add(3 * 3600);
    let mut instant = now.saturating_add(1);
    while instant < limit {
        if local_minute(zone, instant) != here {
            return instant;
        }
        instant += 1;
    }
    now.saturating_add(60)
}

/// `occurrence` 5 is the last matching weekday, including a month that has
/// only four of them. Any other out-of-range field is not a transition.
fn nth_weekday(year: i32, month: u16, weekday: u16, occurrence: u16) -> Option<LocalDate> {
    if !(1..=12).contains(&month) || weekday > 6 || !(1..=5).contains(&occurrence) {
        return None;
    }
    let month = u32::from(month);
    let weekday = u32::from(weekday);
    let first = LocalDate::new(year, month, 1).ok()?;
    let delta = (weekday + 7 - first.weekday()) % 7;
    let dim = days_in_month(year, month);
    let mut day = 1 + delta;
    if occurrence == 5 {
        while day + 7 <= dim {
            day += 7;
        }
    } else {
        day += u32::from(occurrence - 1) * 7;
        if day > dim {
            return None;
        }
    }
    LocalDate::new(year, month, day).ok()
}

/// Bumped on every policy edit. A timer armed at an older revision is void.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision(pub u64);

impl Revision {
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rule {
    /// The shipped default. Nothing fires, ever.
    Disabled,
    Once {
        at: Naive,
    },
    Weekly {
        days: WeekdaySet,
        at: LocalTime,
    },
}

/// A queue's schedule. Every field is explicit; there is no implicit default
/// window and no numeric zero standing in for "off".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub rule: Rule,
    /// Optional end of the run window. A stop at or before the start time
    /// means the window crosses midnight, which is the overnight case.
    pub stop: Option<LocalTime>,
    pub start_on_launch: bool,
    /// Persisted zone identifier. Resolution is the caller's [`Zone`].
    pub zone_id: String,
    pub revision: Revision,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            rule: Rule::Disabled,
            stop: None,
            start_on_launch: false,
            zone_id: String::new(),
            revision: Revision(0),
        }
    }
}

impl Policy {
    pub fn validate(&self) -> Result<(), ScheduleError> {
        match &self.rule {
            Rule::Disabled => {}
            Rule::Once { at } => {
                LocalDate::new(at.0.year, at.0.month, at.0.day)?;
                LocalTime::new(at.1.hour, at.1.minute)?;
            }
            Rule::Weekly { days, at } => {
                if days.is_empty() {
                    return Err(ScheduleError::EmptyWeekdaySet);
                }
                LocalTime::new(at.hour, at.minute)?;
            }
        }
        if let Some(stop) = self.stop {
            LocalTime::new(stop.hour, stop.minute)?;
            let start = match &self.rule {
                Rule::Once { at } => at.1,
                Rule::Weekly { at, .. } => *at,
                Rule::Disabled => return Err(ScheduleError::StopWithoutStart),
            };
            if stop == start {
                return Err(ScheduleError::ZeroLengthWindow);
            }
        }
        Ok(())
    }

    fn start_time(&self) -> Option<LocalTime> {
        match &self.rule {
            Rule::Once { at } => Some(at.1),
            Rule::Weekly { at, .. } => Some(*at),
            Rule::Disabled => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    InvalidDate {
        year: i32,
        month: u32,
        day: u32,
    },
    InvalidTime {
        hour: u32,
        minute: u32,
    },
    InvalidWeekday(u32),
    EmptyWeekdaySet,
    StopWithoutStart,
    ZeroLengthWindow,
    /// Text that does not read as a time or a date.
    NotATime,
}

impl fmt::Display for ScheduleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDate { year, month, day } => {
                write!(f, "invalid schedule date {year:04}-{month:02}-{day:02}")
            }
            Self::InvalidTime { hour, minute } => {
                write!(f, "invalid schedule time {hour:02}:{minute:02}")
            }
            Self::InvalidWeekday(d) => write!(f, "invalid weekday {d} (expected 0..6)"),
            Self::EmptyWeekdaySet => write!(f, "a weekly schedule needs at least one weekday"),
            Self::StopWithoutStart => write!(f, "a stop time needs a start rule"),
            Self::NotATime => write!(f, "not a time; write it like 23:00"),
            Self::ZeroLengthWindow => write!(f, "start and stop times are identical"),
        }
    }
}

impl std::error::Error for ScheduleError {}

/// Names one scheduled start by its LOCAL wall time. Both instants of a
/// repeated hour share a key, so the ledger fires the occurrence once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OccurrenceKey(pub Naive);

/// One resolved run window on the UTC timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub key: OccurrenceKey,
    pub start: Utc,
    /// `None` means the window runs until the user stops it.
    pub end: Option<Utc>,
}

impl Window {
    fn contains(self, now: Utc) -> bool {
        now >= self.start && self.end.map(|e| now < e).unwrap_or(true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Leave everything as it is.
    Idle,
    Start {
        key: OccurrenceKey,
        end: Option<Utc>,
    },
    /// The window that was running has closed. Close admission first.
    Stop { key: OccurrenceKey },
}

/// What the coordinator remembers between reconciliations. Only the most
/// recent occurrence is retained: reconciliation never walks history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    pub running: Option<OccurrenceKey>,
    /// The last occurrence started, including one the user has since stopped.
    /// It is never auto-started again.
    pub last_fired: Option<OccurrenceKey>,
}

/// How far either side of `now` the evaluator looks. A weekly rule repeats
/// every 7 days, so 8 days is enough to find the current and next occurrence
/// while keeping the search bounded even if the clock jumps years.
const LOOKAROUND_DAYS: i64 = 8;

/// The pure evaluator.
#[derive(Clone, Debug)]
pub struct Scheduler {
    policy: Policy,
}

impl Scheduler {
    pub fn new(policy: Policy) -> Result<Self, ScheduleError> {
        policy.validate()?;
        Ok(Self { policy })
    }

    pub fn policy(&self) -> &Policy {
        &self.policy
    }

    pub fn revision(&self) -> Revision {
        self.policy.revision
    }

    /// Replace the policy and bump the revision, voiding every armed timer.
    pub fn edit(&mut self, mut policy: Policy) -> Result<(), ScheduleError> {
        policy.validate()?;
        policy.revision = self.policy.revision.next();
        self.policy = policy;
        Ok(())
    }

    /// A timer armed at `armed` is void once the policy has moved on.
    pub fn timer_is_current(&self, armed: Revision) -> bool {
        armed == self.policy.revision
    }

    /// The window containing `now`, if any. Looks at the current window only.
    pub fn active_window(&self, zone: &dyn Zone, now: Utc) -> Option<Window> {
        self.windows_around(zone, now)
            .into_iter()
            .filter(|w| w.contains(now))
            .max_by_key(|w| w.start)
    }

    /// The next window that starts strictly after `now`, for display and for
    /// the persisted next-fire field.
    pub fn next_window(&self, zone: &dyn Zone, now: Utc) -> Option<Window> {
        self.windows_around(zone, now)
            .into_iter()
            .filter(|w| w.start > now)
            .min_by_key(|w| w.start)
    }

    /// Reconcile once against the current window. A start missed while the
    /// machine slept is skipped: only a window still open at `now` can start.
    pub fn reconcile(&self, zone: &dyn Zone, now: Utc, ledger: Ledger) -> Decision {
        match self.active_window(zone, now) {
            Some(w) => {
                if ledger.running == Some(w.key) || ledger.last_fired == Some(w.key) {
                    Decision::Idle
                } else {
                    Decision::Start {
                        key: w.key,
                        end: w.end,
                    }
                }
            }
            None => match ledger.running {
                Some(key) => Decision::Stop { key },
                None => Decision::Idle,
            },
        }
    }

    /// Start-on-program-start is a separate opt-in, not a schedule occurrence:
    /// it has no window and no occurrence key.
    pub fn wants_launch_start(&self) -> bool {
        self.policy.start_on_launch && self.policy.rule != Rule::Disabled
    }

    fn candidates(&self, zone: &dyn Zone, now: Utc) -> BTreeSet<Naive> {
        let mut out = BTreeSet::new();
        let local_today = Naive::from_secs(now + zone.offset_at(now) as i64).0;
        match &self.policy.rule {
            Rule::Disabled => {}
            Rule::Once { at } => {
                out.insert(*at);
            }
            Rule::Weekly { days, at } => {
                for d in -LOOKAROUND_DAYS..=LOOKAROUND_DAYS {
                    let date = local_today.plus_days(d);
                    if days.contains(date.weekday()) {
                        out.insert(Naive(date, *at));
                    }
                }
            }
        }
        out
    }

    fn windows_around(&self, zone: &dyn Zone, now: Utc) -> Vec<Window> {
        let Some(start_time) = self.policy.start_time() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for local in self.candidates(zone, now) {
            // A start that lands in a spring-forward gap never happens.
            let start = match zone.resolve(local) {
                Resolution::Unique(t) => t,
                Resolution::Ambiguous { earlier, .. } => earlier,
                Resolution::Gap { .. } => continue,
            };
            let end = self.policy.stop.map(|stop| {
                let overnight = stop.secs() <= start_time.secs();
                let date = if overnight {
                    local.0.plus_days(1)
                } else {
                    local.0
                };
                match zone.resolve(Naive(date, stop)) {
                    Resolution::Unique(t) => t,
                    Resolution::Ambiguous { later, .. } => later,
                    // A stop inside a gap ends the window when the clock jumps.
                    Resolution::Gap { resumes_at } => resumes_at,
                }
            });
            out.push(Window {
                key: OccurrenceKey(local),
                start,
                end,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive(y: i32, m: u32, d: u32, h: u32, min: u32) -> Naive {
        Naive(
            LocalDate::new(y, m, d).unwrap(),
            LocalTime::new(h, min).unwrap(),
        )
    }

    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> Utc {
        naive(y, m, d, h, min).secs()
    }

    #[test]
    fn times_and_dates_read_back_what_they_print() {
        let start = naive(2026, 12, 22, 23, 5);
        assert_eq!(start.to_string(), "2026-12-22T23:05");
        assert_eq!(start.to_string().parse(), Ok(start));
        assert_eq!(" 7:5 ".parse(), LocalTime::new(7, 5));
        for bad in ["", "23", "24:00", "7:60", "+1:00", "7:00:00", "７:00"] {
            assert!(bad.parse::<LocalTime>().is_err(), "{bad}");
        }
        assert_eq!(start.next_at(start.1).0, start.0.plus_days(1));
        assert_eq!(start.next_at(LocalTime::new(23, 6).unwrap()).0, start.0);
    }

    #[test]
    fn a_live_zone_maps_the_repeated_and_the_skipped_hour() {
        // +1 until 2026-03-29 01:00 UTC, +2 until 2026-10-25 01:00 UTC.
        let spring = utc(2026, 3, 29, 1, 0);
        let autumn = utc(2026, 10, 25, 1, 0);
        let offset = |t: Utc| {
            if t >= spring && t < autumn {
                7200
            } else {
                3600
            }
        };
        assert_eq!(
            resolve_by_offsets(naive(2026, 6, 1, 23, 0), offset),
            Resolution::Unique(utc(2026, 6, 1, 21, 0))
        );
        assert_eq!(
            resolve_by_offsets(naive(2026, 3, 29, 2, 30), offset),
            Resolution::Gap { resumes_at: spring }
        );
        assert_eq!(
            resolve_by_offsets(naive(2026, 10, 25, 2, 30), offset),
            Resolution::Ambiguous {
                earlier: utc(2026, 10, 25, 0, 30),
                later: utc(2026, 10, 25, 1, 30)
            }
        );
    }

    /// A zone with explicit transitions, so DST shapes are data, not guesses.
    #[derive(Debug)]
    struct StepZone {
        /// (instant of the jump, offset before, offset after)
        steps: Vec<(Utc, i32, i32)>,
        base: i32,
    }

    impl StepZone {
        fn new(base: i32, steps: Vec<(Utc, i32, i32)>) -> Self {
            Self { steps, base }
        }
    }

    impl Zone for StepZone {
        fn offset_at(&self, utc: Utc) -> i32 {
            let mut off = self.base;
            for (at, _, after) in &self.steps {
                if utc >= *at {
                    off = *after;
                }
            }
            off
        }

        fn resolve(&self, local: Naive) -> Resolution {
            let want = local.secs();
            let mut hits = Vec::new();
            // Every offset the zone ever uses gives one candidate instant.
            let mut offsets = vec![self.base];
            for (_, before, after) in &self.steps {
                offsets.push(*before);
                offsets.push(*after);
            }
            offsets.sort_unstable();
            offsets.dedup();
            for off in offsets {
                let t = want - off as i64;
                if self.offset_at(t) == off {
                    hits.push(t);
                }
            }
            hits.sort_unstable();
            hits.dedup();
            match hits.len() {
                1 => Resolution::Unique(hits[0]),
                0 => {
                    // The wall time is inside a forward jump: the first instant
                    // whose local time is at or past it.
                    let mut best = None;
                    for (at, before, after) in &self.steps {
                        if after > before {
                            let probe = want - *before as i64;
                            if probe >= *at && want - (*after as i64) < *at {
                                best = Some(*at);
                            }
                        }
                    }
                    match best {
                        Some(at) => Resolution::Gap { resumes_at: at },
                        None => panic!("no resolution for {local:?}"),
                    }
                }
                _ => Resolution::Ambiguous {
                    earlier: hits[0],
                    later: *hits.last().unwrap(),
                },
            }
        }
    }

    fn weekly(days: &[u32], h: u32, m: u32) -> Policy {
        Policy {
            rule: Rule::Weekly {
                days: WeekdaySet::from_days(days.iter().copied()).unwrap(),
                at: LocalTime::new(h, m).unwrap(),
            },
            ..Policy::default()
        }
    }

    #[test]
    fn civil_dates_round_trip_and_weekdays_are_correct() {
        // 1970-01-01 was a Thursday.
        assert_eq!(LocalDate::new(1970, 1, 1).unwrap().weekday(), 4);
        assert_eq!(LocalDate::new(2026, 12, 3).unwrap().weekday(), 4);
        assert_eq!(LocalDate::new(2024, 2, 29).unwrap().weekday(), 4);
        for days in [-20_000i64, -1, 0, 1, 19_000, 80_000] {
            let d = LocalDate::from_days(days);
            assert_eq!(d.days(), days, "{d:?}");
        }
        assert!(LocalDate::new(2023, 2, 29).is_err());
        assert!(LocalDate::new(2024, 2, 29).is_ok());
        assert!(LocalDate::new(2026, 13, 1).is_err());
        assert!(LocalDate::new(2026, 4, 31).is_err());
        assert!(LocalTime::new(24, 0).is_err());
        assert!(LocalTime::new(0, 60).is_err());
    }

    #[test]
    fn everything_is_disabled_by_default() {
        let s = Scheduler::new(Policy::default()).unwrap();
        let z = FixedZone { offset: 0 };
        let now = utc(2026, 12, 3, 12, 0);
        assert_eq!(s.active_window(&z, now), None);
        assert_eq!(s.next_window(&z, now), None);
        assert_eq!(s.reconcile(&z, now, Ledger::default()), Decision::Idle);
        assert!(!s.wants_launch_start());
    }

    #[test]
    fn every_weekday_fires_on_its_own_day_and_not_others() {
        let z = FixedZone { offset: 0 };
        for day in 0..7u32 {
            let mut p = weekly(&[day], 9, 30);
            p.stop = Some(LocalTime::new(10, 0).unwrap());
            let s = Scheduler::new(p).unwrap();
            // 2026-11-29 is a Sunday, so the week below covers all seven.
            for offset in 0..7i64 {
                let date = LocalDate::new(2026, 11, 29).unwrap().plus_days(offset);
                let now = Naive(date, LocalTime::new(9, 30).unwrap()).secs();
                let active = s.active_window(&z, now);
                if date.weekday() == day {
                    let w = active.unwrap_or_else(|| panic!("day {day} missing on {date:?}"));
                    assert_eq!(w.key.0 .0, date);
                    assert_eq!(w.start, now);
                } else {
                    assert!(active.is_none(), "day {day} fired on {date:?}");
                }
            }
        }
    }

    #[test]
    fn a_start_with_no_stop_time_stays_open_until_the_user_stops_it() {
        let z = FixedZone { offset: 0 };
        let s = Scheduler::new(weekly(&[0], 9, 0)).unwrap(); // Sunday only
        let key = OccurrenceKey(naive(2026, 11, 29, 9, 0));
        // Monday: no new occurrence, but Sunday's window never closed.
        let monday = utc(2026, 11, 30, 9, 0);
        assert_eq!(s.active_window(&z, monday).unwrap().key, key);
        let fired = Ledger {
            running: Some(key),
            last_fired: Some(key),
        };
        assert_eq!(s.reconcile(&z, monday, fired), Decision::Idle);
        // After a restart inside that same open window the run resumes once.
        assert_eq!(
            s.reconcile(&z, monday, Ledger::default()),
            Decision::Start { key, end: None }
        );
    }

    #[test]
    fn an_overnight_window_crosses_midnight_explicitly() {
        let z = FixedZone { offset: 0 };
        let mut p = weekly(&[4], 23, 0); // Thursday
        p.stop = Some(LocalTime::new(6, 0).unwrap());
        let s = Scheduler::new(p).unwrap();
        let start = utc(2026, 12, 3, 23, 0);
        let w = s.active_window(&z, start).unwrap();
        assert_eq!(w.end, Some(utc(2026, 12, 4, 6, 0)));
        assert!(
            w.contains(utc(2026, 12, 4, 2, 0)),
            "02:00 is inside the window"
        );
        assert!(!w.contains(utc(2026, 12, 4, 6, 0)), "the end is exclusive");
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 4, 2, 0), Ledger::default()),
            Decision::Start {
                key: OccurrenceKey(naive(2026, 12, 3, 23, 0)),
                end: Some(utc(2026, 12, 4, 6, 0)),
            }
        );
    }

    #[test]
    fn a_same_day_window_stops_at_its_stop_time() {
        let z = FixedZone { offset: 0 };
        let mut p = weekly(&[4], 9, 0);
        p.stop = Some(LocalTime::new(17, 0).unwrap());
        let s = Scheduler::new(p).unwrap();
        let running = Ledger {
            running: Some(OccurrenceKey(naive(2026, 12, 3, 9, 0))),
            last_fired: Some(OccurrenceKey(naive(2026, 12, 3, 9, 0))),
        };
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 3, 16, 59), running),
            Decision::Idle
        );
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 3, 17, 0), running),
            Decision::Stop {
                key: OccurrenceKey(naive(2026, 12, 3, 9, 0))
            }
        );
    }

    #[test]
    fn a_dst_gap_skips_that_occurrence_entirely() {
        // 02:00 -> 03:00 on 2026-03-08, offset -5h then -4h.
        let jump = utc(2026, 3, 8, 7, 0);
        let z = StepZone::new(-18_000, vec![(jump, -18_000, -14_400)]);
        let mut p = weekly(&[0], 2, 30); // Sunday 02:30
        p.stop = Some(LocalTime::new(3, 30).unwrap());
        let s = Scheduler::new(p).unwrap();
        assert!(matches!(
            z.resolve(naive(2026, 3, 8, 2, 30)),
            Resolution::Gap { .. }
        ));
        assert_eq!(s.active_window(&z, jump), None);
        assert_eq!(s.reconcile(&z, jump, Ledger::default()), Decision::Idle);
        // The skipped occurrence is not deferred into the next hour either.
        assert_eq!(s.active_window(&z, jump + 1800), None);
        // The following Sunday is unaffected.
        let next = utc(2026, 3, 15, 6, 30);
        assert_eq!(s.active_window(&z, next).unwrap().start, next);
        assert_eq!(s.next_window(&z, jump).unwrap().start, next);
    }

    #[test]
    fn a_repeated_hour_fires_at_most_once_per_occurrence_key() {
        // 02:00 -> 01:00 on 2026-11-01, offset -4h then -5h.
        let jump = utc(2026, 11, 1, 6, 0);
        let z = StepZone::new(-14_400, vec![(jump, -14_400, -18_000)]);
        let local = naive(2026, 11, 1, 1, 30);
        let Resolution::Ambiguous { earlier, later } = z.resolve(local) else {
            panic!("01:30 must be ambiguous on a fall-back day");
        };
        assert_eq!(later - earlier, 3600);
        let s = Scheduler::new(weekly(&[0], 1, 30)).unwrap();
        let first = s.reconcile(&z, earlier, Ledger::default());
        let key = OccurrenceKey(local);
        assert_eq!(first, Decision::Start { key, end: None });
        let fired = Ledger {
            running: Some(key),
            last_fired: Some(key),
        };
        assert_eq!(s.reconcile(&z, later, fired), Decision::Idle);
        // Even after the run stops, the second pass must not restart it.
        let stopped = Ledger {
            running: None,
            last_fired: Some(key),
        };
        assert_eq!(s.reconcile(&z, later, stopped), Decision::Idle);
    }

    #[test]
    fn a_stop_time_inside_a_gap_ends_the_window_at_the_jump() {
        let jump = utc(2026, 3, 8, 7, 0);
        let z = StepZone::new(-18_000, vec![(jump, -18_000, -14_400)]);
        let mut p = weekly(&[0], 1, 0);
        p.stop = Some(LocalTime::new(2, 30).unwrap());
        let s = Scheduler::new(p).unwrap();
        let w = s.active_window(&z, utc(2026, 3, 8, 6, 30)).unwrap();
        assert_eq!(w.end, Some(jump));
        assert!(!w.contains(jump));
    }

    #[test]
    fn sleep_through_a_whole_window_skips_it_instead_of_replaying() {
        let z = FixedZone { offset: 0 };
        let mut p = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        p.stop = Some(LocalTime::new(10, 0).unwrap());
        let s = Scheduler::new(p).unwrap();
        // Asleep from 08:00 to 15:00: the 09:00 window opened and closed.
        let wake = utc(2026, 12, 3, 15, 0);
        assert_eq!(s.active_window(&z, wake), None);
        assert_eq!(s.reconcile(&z, wake, Ledger::default()), Decision::Idle);
        assert_eq!(
            s.next_window(&z, wake).unwrap().start,
            utc(2026, 12, 4, 9, 0)
        );
    }

    #[test]
    fn waking_inside_a_window_starts_it_exactly_once() {
        let z = FixedZone { offset: 0 };
        let mut p = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        p.stop = Some(LocalTime::new(17, 0).unwrap());
        let s = Scheduler::new(p).unwrap();
        let wake = utc(2026, 12, 3, 12, 0);
        let key = OccurrenceKey(naive(2026, 12, 3, 9, 0));
        assert_eq!(
            s.reconcile(&z, wake, Ledger::default()),
            Decision::Start {
                key,
                end: Some(utc(2026, 12, 3, 17, 0))
            }
        );
        let fired = Ledger {
            running: Some(key),
            last_fired: Some(key),
        };
        for minute in 0..30 {
            assert_eq!(s.reconcile(&z, wake + minute * 60, fired), Decision::Idle);
        }
    }

    #[test]
    fn a_user_stop_is_never_undone_by_the_next_reconciliation() {
        let z = FixedZone { offset: 0 };
        let s = Scheduler::new(weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0)).unwrap();
        let key = OccurrenceKey(naive(2026, 12, 3, 9, 0));
        let stopped = Ledger {
            running: None,
            last_fired: Some(key),
        };
        for hour in 9..24 {
            assert_eq!(
                s.reconcile(&z, utc(2026, 12, 3, hour, 0), stopped),
                Decision::Idle,
                "hour {hour} restarted a user-stopped run"
            );
        }
    }

    #[test]
    fn a_backwards_clock_jump_does_not_refire_a_finished_occurrence() {
        let z = FixedZone { offset: 0 };
        let s = Scheduler::new(weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0)).unwrap();
        let key = OccurrenceKey(naive(2026, 12, 3, 9, 0));
        let fired = Ledger {
            running: None,
            last_fired: Some(key),
        };
        // The clock is corrected from 11:00 back to 09:30 on the same day.
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 3, 9, 30), fired),
            Decision::Idle
        );
    }

    #[test]
    fn a_zone_change_moves_the_window_without_moving_the_wall_time() {
        let mut p = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        p.stop = Some(LocalTime::new(17, 0).unwrap());
        let s = Scheduler::new(p.clone()).unwrap();
        let tokyo = FixedZone { offset: 32_400 };
        let utc_zone = FixedZone { offset: 0 };
        let key = OccurrenceKey(naive(2026, 12, 3, 9, 0));
        assert_eq!(
            s.active_window(&tokyo, utc(2026, 12, 3, 0, 30))
                .unwrap()
                .key,
            key
        );
        assert_eq!(s.active_window(&utc_zone, utc(2026, 12, 3, 0, 30)), None);
        assert_eq!(
            s.active_window(&utc_zone, utc(2026, 12, 3, 9, 30))
                .unwrap()
                .key,
            key
        );
        // The identifier is carried, not interpreted, by the evaluator.
        p.zone_id = "Asia/Tokyo".into();
        assert_eq!(p.zone_id, "Asia/Tokyo");
    }

    #[test]
    fn a_once_rule_fires_once_and_then_never_again() {
        let z = FixedZone { offset: 0 };
        let p = Policy {
            rule: Rule::Once {
                at: naive(2026, 12, 5, 8, 15),
            },
            ..Policy::default()
        };
        let s = Scheduler::new(p).unwrap();
        let key = OccurrenceKey(naive(2026, 12, 5, 8, 15));
        assert_eq!(s.active_window(&z, utc(2026, 12, 5, 8, 14)), None);
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 5, 8, 15), Ledger::default()),
            Decision::Start { key, end: None }
        );
        let fired = Ledger {
            running: Some(key),
            last_fired: Some(key),
        };
        assert_eq!(
            s.reconcile(&z, utc(2026, 12, 20, 8, 15), fired),
            Decision::Idle
        );
        assert_eq!(s.next_window(&z, utc(2026, 12, 20, 8, 15)), None);
    }

    #[test]
    fn a_policy_edit_voids_every_timer_armed_at_the_old_revision() {
        let mut s = Scheduler::new(weekly(&[4], 9, 0)).unwrap();
        let armed = s.revision();
        assert!(s.timer_is_current(armed));
        s.edit(weekly(&[4], 10, 0)).unwrap();
        assert!(!s.timer_is_current(armed));
        assert!(s.timer_is_current(s.revision()));
        for _ in 0..50 {
            let old = s.revision();
            s.edit(weekly(&[4], 10, 0)).unwrap();
            assert!(!s.timer_is_current(old));
            assert!(s.revision() > old);
        }
    }

    #[test]
    fn a_rejected_edit_leaves_the_policy_and_revision_untouched() {
        let mut s = Scheduler::new(weekly(&[4], 9, 0)).unwrap();
        let before = s.policy().clone();
        let mut bad = weekly(&[4], 9, 0);
        bad.stop = Some(LocalTime::new(9, 0).unwrap());
        assert_eq!(s.edit(bad), Err(ScheduleError::ZeroLengthWindow));
        assert_eq!(s.policy(), &before);
    }

    #[test]
    fn invalid_policies_are_refused_rather_than_coerced() {
        let mut p = weekly(&[], 9, 0);
        assert_eq!(p.validate(), Err(ScheduleError::EmptyWeekdaySet));
        p = weekly(&[4], 9, 0);
        p.stop = Some(LocalTime::new(9, 0).unwrap());
        assert_eq!(p.validate(), Err(ScheduleError::ZeroLengthWindow));
        p = Policy {
            stop: Some(LocalTime::new(9, 0).unwrap()),
            ..Policy::default()
        };
        assert_eq!(p.validate(), Err(ScheduleError::StopWithoutStart));
        assert_eq!(
            WeekdaySet::from_days([7]),
            Err(ScheduleError::InvalidWeekday(7))
        );
    }

    #[test]
    fn launch_start_is_opt_in_and_never_fires_a_disabled_policy() {
        let p = Policy {
            start_on_launch: true,
            ..Policy::default()
        };
        let s = Scheduler::new(p).unwrap();
        assert!(
            !s.wants_launch_start(),
            "a disabled rule must not start on launch"
        );
        let mut p = weekly(&[4], 9, 0);
        p.start_on_launch = true;
        assert!(Scheduler::new(p).unwrap().wants_launch_start());
    }

    #[test]
    fn a_bounded_search_survives_a_multi_year_clock_jump() {
        let z = FixedZone { offset: 0 };
        let s = Scheduler::new(weekly(&[4], 9, 0)).unwrap();
        let far = utc(2031, 7, 10, 9, 0); // a Thursday
        assert_eq!(s.active_window(&z, far).unwrap().start, far);
        let past = utc(1971, 1, 7, 9, 0); // also a Thursday
        assert_eq!(s.active_window(&z, past).unwrap().start, past);
    }

    #[test]
    fn windows_are_half_open_so_a_stop_and_the_next_start_do_not_overlap() {
        let z = FixedZone { offset: 0 };
        let mut p = weekly(&[0, 1, 2, 3, 4, 5, 6], 9, 0);
        p.stop = Some(LocalTime::new(9, 30).unwrap());
        let s = Scheduler::new(p).unwrap();
        let boundary = utc(2026, 12, 3, 9, 30);
        assert_eq!(s.active_window(&z, boundary), None);
        assert_eq!(
            s.active_window(&z, boundary - 1).unwrap().start,
            utc(2026, 12, 3, 9, 0)
        );
    }

    fn transition(
        month: u16,
        weekday: u16,
        occurrence: u16,
        hour: u16,
        minute: u16,
    ) -> ZoneTransition {
        ZoneTransition {
            month,
            day_of_week: weekday,
            occurrence,
            hour,
            minute,
        }
    }

    /// US Eastern: second Sunday in March, first Sunday in November, both 02:00.
    fn eastern() -> WindowsZoneRule {
        WindowsZoneRule {
            key_name: "Eastern Standard Time".into(),
            bias_minutes: 300,
            standard_bias_minutes: 0,
            daylight_bias_minutes: -60,
            standard: transition(11, 0, 1, 2, 0),
            daylight: transition(3, 0, 2, 2, 0),
            daylight_disabled: false,
        }
    }

    /// Australian Eastern. Daylight begins in October and ends in April, so
    /// the gap is the later month.
    fn australia() -> WindowsZoneRule {
        WindowsZoneRule {
            key_name: "AUS Eastern Standard Time".into(),
            bias_minutes: -600,
            standard_bias_minutes: 0,
            daylight_bias_minutes: -60,
            standard: transition(4, 0, 1, 3, 0),
            daylight: transition(10, 0, 1, 2, 0),
            daylight_disabled: false,
        }
    }

    fn assert_offset_matches_resolve(zone: &WindowsZoneRule, t: Utc) {
        let off = zone.offset_at(t);
        let local = Naive::from_secs(t + i64::from(off));
        match zone.resolve(local) {
            Resolution::Unique(got) => assert_eq!(got, t, "{local:?} offset {off}"),
            Resolution::Ambiguous { earlier, later } => {
                assert!(
                    t == earlier || t == later,
                    "{local:?} at {t} is neither {earlier} nor {later}"
                );
            }
            Resolution::Gap { resumes_at } => {
                panic!("instant {t} ({local:?}) resolved as a gap resuming at {resumes_at}")
            }
        }
    }

    #[test]
    fn no_transition_and_daylight_disabled_have_one_offset() {
        let mut rule = eastern();
        rule.key_name = "SE Asia Standard Time".into();
        rule.bias_minutes = -420;
        rule.standard_bias_minutes = 0;
        rule.daylight_bias_minutes = -60;
        rule.standard.month = 0;
        rule.daylight.month = 0;
        let off = 25_200; // -(-420 + 0) * 60
        for t in [0, utc(2026, 6, 1, 0, 0), utc(2026, 12, 31, 23, 59)] {
            assert_eq!(rule.offset_at(t), off);
            assert_eq!(
                rule.resolve(naive(2026, 3, 8, 2, 30)),
                Resolution::Unique(naive(2026, 3, 8, 2, 30).secs() - i64::from(off))
            );
        }

        let mut disabled = eastern();
        disabled.daylight_disabled = true;
        let standard = -(disabled.bias_minutes + disabled.standard_bias_minutes) * 60;
        assert_eq!(disabled.offset_at(utc(2026, 3, 8, 7, 0)), standard);
        assert_eq!(disabled.offset_at(utc(2026, 7, 1, 12, 0)), standard);
        let local = naive(2026, 3, 8, 2, 30);
        assert_eq!(
            disabled.resolve(local),
            Resolution::Unique(local.secs() - i64::from(standard))
        );
    }

    #[test]
    fn a_northern_spring_is_a_gap_and_autumn_is_a_repeated_hour() {
        let zone = eastern();
        assert_eq!(
            zone.resolve(naive(2026, 3, 8, 2, 30)),
            Resolution::Gap {
                resumes_at: utc(2026, 3, 8, 7, 0)
            }
        );
        assert!(matches!(
            zone.resolve(naive(2026, 3, 8, 1, 59)),
            Resolution::Unique(_)
        ));
        assert_eq!(
            zone.resolve(naive(2026, 3, 8, 3, 0)),
            Resolution::Unique(utc(2026, 3, 8, 7, 0))
        );
        assert_eq!(
            zone.resolve(naive(2026, 11, 1, 1, 30)),
            Resolution::Ambiguous {
                earlier: utc(2026, 11, 1, 5, 30),
                later: utc(2026, 11, 1, 6, 30),
            }
        );
    }

    #[test]
    fn a_southern_pair_gaps_on_the_offset_increase() {
        let zone = australia();
        // October is the later month. The gap is there because the offset
        // increases, not because daylight's month comes first.
        assert_eq!(
            zone.resolve(naive(2026, 10, 4, 2, 30)),
            Resolution::Gap {
                resumes_at: utc(2026, 10, 3, 16, 0)
            }
        );
        match zone.resolve(naive(2026, 4, 5, 2, 30)) {
            Resolution::Ambiguous { earlier, later } => assert_eq!(later - earlier, 3600),
            other => panic!("April is the repeated hour, got {other:?}"),
        }
        assert_eq!(zone.offset_at(utc(2026, 1, 15, 0, 0)), 39_600);
        assert_eq!(zone.offset_at(utc(2026, 7, 1, 0, 0)), 36_000);
    }

    #[test]
    fn offset_at_agrees_with_resolve_across_transitions_and_the_year_boundary() {
        let samples = [
            utc(2026, 3, 8, 6, 59),
            utc(2026, 3, 8, 7, 0),
            utc(2026, 3, 8, 7, 1),
            utc(2026, 11, 1, 5, 59),
            utc(2026, 11, 1, 6, 0),
            utc(2026, 11, 1, 6, 1),
            utc(2026, 12, 31, 23, 30),
            utc(2027, 1, 1, 0, 30),
            utc(2026, 10, 3, 15, 59),
            utc(2026, 10, 3, 16, 0),
            utc(2026, 4, 4, 15, 59),
            utc(2026, 4, 4, 16, 0),
            utc(2026, 7, 1, 12, 0),
            utc(2026, 1, 1, 0, 30),
        ];
        for zone in [eastern(), australia()] {
            for t in samples {
                assert_offset_matches_resolve(&zone, t);
            }
        }
    }

    #[test]
    fn occurrence_five_selects_the_last_weekday_of_the_month() {
        let mut zone = eastern();
        // February 2026 has four Sundays (1, 8, 15, 22). Occurrence 5 is the 22nd.
        zone.daylight = transition(2, 0, 5, 2, 0);
        assert!(matches!(
            zone.resolve(naive(2026, 2, 22, 2, 30)),
            Resolution::Gap { .. }
        ));
        assert!(matches!(
            zone.resolve(naive(2026, 2, 15, 2, 30)),
            Resolution::Unique(_)
        ));
    }

    #[test]
    fn a_windows_zone_key_round_trips_as_an_opaque_string() {
        let mut policy = weekly(&[4], 9, 0);
        policy.zone_id = "SE Asia Standard Time".into();
        let scheduler = Scheduler::new(policy).unwrap();
        assert_eq!(scheduler.policy().zone_id, "SE Asia Standard Time");
        // The evaluator still does not parse the key. The injected zone decides.
        let zone = FixedZone { offset: 0 };
        assert!(scheduler
            .active_window(&zone, utc(2026, 12, 3, 9, 30))
            .is_some());
    }
}
