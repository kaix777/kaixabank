//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!("card memory: budget {} MB (--card-budget); the lower of it and the system's holds", b >> 20);
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget.saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load).
const HELD: Duration = Duration::from_millis(50);

/// The last look at the system: the frame and the time of it, what it
/// gave, and the bytes of the streamed textures' heaps then.
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look { frame: 0, at: None, figures: None, heaps: 0 });

/// The figures of this frame and the streamed textures' heaps' bytes at the
/// look that gave them; the system is asked at the first call of a frame
/// (and after [`HELD`] where none begins). `None`: the system reports none.
fn look() -> (Option<Figures>, u64) {
    let frame = crate::frame::current();
    let mut l = LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at.is_some_and(|at| l.frame == frame && at.elapsed() < HELD) {
        return (l.figures, l.heaps);
    }
    let asked = ASKED.load(Relaxed);
    l.figures = crate::host::host().and_then(|h| h.video_memory()).map(|[system, used, ..]| Figures {
        budget: if asked == 0 { system } else { system.min(asked) },
        system,
        used,
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    PLACED_SINCE.store(0, Relaxed);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    if l.figures.is_some_and(|f| f.used > f.target()) {
        add(LOOKS_OVER, 1);
    }
    check_wddm_spill_guard(l.figures);
    (l.figures, l.heaps)
}

/// The WDDM spill guard applies from 7 through 17 GiB of dedicated VRAM.
const SPILL_GUARD_MIN_DEDICATED: u64 = crate::heaps::TINY_CARD;
const SPILL_GUARD_MAX_DEDICATED: u64 = 17 << 30;
const SPILL_SUSTAINED_LOOKS: u32 = 12;
const SPILL_TRIM_COOLDOWN_LOOKS: u32 = 30;

#[inline]
const fn spill_guard_eligible(dedicated: u64) -> bool {
    dedicated >= SPILL_GUARD_MIN_DEDICATED && dedicated <= SPILL_GUARD_MAX_DEDICATED
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct WddmSpillAction {
    warn: bool,
    trim: bool,
    sustained: u32,
}

#[derive(Default)]
struct WddmSpillGuard {
    over_streak: u32,
    cooldown: u32,
    warned: bool,
}

impl WddmSpillGuard {
    const fn new() -> Self {
        Self { over_streak: 0, cooldown: 0, warned: false }
    }

    fn observe(&mut self, dedicated: u64, figures: Figures) -> WddmSpillAction {
        if !spill_guard_eligible(dedicated) {
            self.over_streak = 0;
            return WddmSpillAction::default();
        }
        if figures.system > 0 && figures.used > figures.system {
            self.over_streak = self.over_streak.saturating_add(1);
            if self.over_streak >= SPILL_SUSTAINED_LOOKS {
                let warn = !self.warned;
                self.warned = true;
                let trim = self.cooldown == 0;
                if trim {
                    self.cooldown = SPILL_TRIM_COOLDOWN_LOOKS;
                } else {
                    self.cooldown -= 1;
                }
                return WddmSpillAction { warn, trim, sustained: self.over_streak };
            }
        } else {
            self.over_streak = 0;
            self.cooldown = self.cooldown.saturating_sub(1);
        }
        WddmSpillAction { warn: false, trim: false, sustained: self.over_streak }
    }
}

static WDDM_SPILL_GUARD: Mutex<WddmSpillGuard> = Mutex::new(WddmSpillGuard::new());
static SPILL_TRIM_ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
fn simulated_dedicated_vram(real: u64) -> u64 {
    std::env::var("LARP_SIM_VRAM_MB")
        .ok()
        .and_then(|mb| mb.parse::<u64>().ok())
        .and_then(|mb| mb.checked_mul(1 << 20))
        .unwrap_or(real)
}

#[cfg(test)]
pub(crate) fn isolated_gpu_test(name: &str, simulated_mb: Option<&str>, test: impl FnOnce()) {
    const CHILD: &str = "LARP_TEST_GPU_POLICY_CHILD";
    let name = name.split_once("::").expect("fully qualified test name").1;
    if std::env::var(CHILD).as_deref() == Ok(name) {
        test();
        return;
    }
    let _ = simulated_dedicated_vram(0);
    let mut child = std::process::Command::new(std::env::current_exe().expect("test executable"));
    child.args(["--exact", name, "--include-ignored", "--nocapture"]).env(CHILD, name);
    child.env_remove("LARP_SIM_VRAM_MB");
    if let Some(mb) = simulated_mb {
        child.env("LARP_SIM_VRAM_MB", mb);
    }
    let out = child.output().expect("spawn isolated gpu test");
    assert!(out.status.success(), "isolated gpu test {name} failed");
}

fn check_wddm_spill_guard(figures: Option<Figures>) {
    let Some(figures) = figures else { return };
    let dedicated = crate::heaps::dedicated();
    if !spill_guard_eligible(dedicated) {
        return;
    }
    let action = WDDM_SPILL_GUARD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .observe(dedicated, figures);
    if action.warn {
        tracing::warn!(
            used_mb = figures.used >> 20,
            budget_mb = figures.system >> 20,
            dedicated_mb = dedicated >> 20,
            sustained_looks = action.sustained,
            "WDDM VRAM budget exceeded; trimming non-required caches"
        );
    }
    if action.trim {
        SPILL_TRIM_ASKED.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Trims non-required VRAM caches when sustained WDDM spill has been observed.
pub(crate) fn trim_spill() {
    if !SPILL_TRIM_ASKED.load(Relaxed) || !SPILL_TRIM_ASKED.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    crate::mips::submission();
    crate::heaps::trim_idle_card_spare();
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// The levels below the title's choice; read at every band the title
/// chooses.
pub fn texture_drop() -> u32 {
    TEXTURE_DROP.load(Relaxed) as u32
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        "not in effect: the title's band choice is not the layer's on this build".to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else { return true };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    let Some(f) = figures() else { return true };
    let may = f.used + PLACED_SINCE.load(Relaxed) + bytes <= place_limit(f.budget);
    if may {
        PLACED_SINCE.fetch_add(bytes, Relaxed);
    }
    may
}

/// Ceiling of [`may_place`]: 80% of the budget on smaller cards (leaving a
/// fifth for streaming textures and targets) and 90% from 12 GiB up (still
/// under [`Figures::target`], preventing premature PCIe shared spillover).
fn place_limit(budget: u64) -> u64 {
    if budget >= 12 << 30 {
        budget / 10 * 9
    } else {
        budget / 10 * 8
    }
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `LARP_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_ALIAS_SHARE").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| should_share_pool(f.budget))),
    })
}

fn should_share_pool(budget: u64) -> bool {
    budget < SHARE_UNDER
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): covers 8 GB cards where memory is tightest, while
/// 12-16+ GB cards keep distinct allocations to prevent RDNA 3 DCC/HTILE
/// metadata corruption across un-discarded aliased targets.
const SHARE_UNDER: u64 = 10 << 30;

/// Whether small host copies are packed into shared 256 KiB heaps (`crate::copyheaps`):
/// on every AMD card and on any card whose budget is under 10 GiB (`LARP_PACK_COPIES=1/0` overrides).
pub(crate) fn pack_copies() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_PACK_COPIES").as_deref().map(str::trim) {
            Ok("1" | "on") => Some(true),
            Ok("0" | "off") => Some(false),
            _ => None,
        });
    static BY_CARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_CARD.get() {
        Some(&pack) => pack,
        None => figures().is_some_and(|f| {
            *BY_CARD.get_or_init(|| crate::host::host().is_some_and(|h| h.is_amd()) || f.budget < SHARE_UNDER)
        }),
    })
}

/// The bytes [`may_place`] allowed since the last look at the system.
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded".to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES.iter().map(|&(class, name)| format!("{name} {}", mb(by[class as usize]))).collect::<Vec<_>>().join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::block()),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system { " (--card-budget)" } else { "" },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod tests {
    use super::{place_limit, should_share_pool};

    #[test]
    fn alias_pool_shares_only_under_10gb() {
        assert!(should_share_pool(9 << 30));
        assert!(!should_share_pool(14 << 30));
        assert!(!should_share_pool(22 << 30));
    }

    #[test]
    fn place_limit_gives_large_cards_more_headroom_before_pcie_spill() {
        assert_eq!(place_limit(10 << 30), (10 << 30) / 10 * 8);
        assert_eq!(place_limit(13 << 30), (13 << 30) / 10 * 9);
    }

    #[test]
    fn wddm_spill_guard_covers_seven_through_seventeen_gib() {
        use super::spill_guard_eligible;
        const GIB: u64 = 1 << 30;
        const MIB: u64 = 1 << 20;

        let min = 7 * GIB;
        let max = 17 * GIB;
        for dedicated in [0, 4 * GIB, 6 * GIB, min - 1, max + 1, 18 * GIB, 24 * GIB, 32 * GIB] {
            assert!(!spill_guard_eligible(dedicated), "{dedicated} bytes");
        }
        for dedicated in [
            min, 8017 * MIB, 8 * GIB, 9 * GIB + 512 * MIB, 10 * GIB,
            12 * GIB, 16 * GIB, 16_048 * MIB, max,
        ] {
            assert!(spill_guard_eligible(dedicated), "{dedicated} bytes");
        }
    }

    #[test]
    fn wddm_spill_guard_waits_for_sustained_spill_and_honors_cooldown() {
        use super::{
            Figures, SPILL_SUSTAINED_LOOKS, SPILL_TRIM_COOLDOWN_LOOKS, WddmSpillAction, WddmSpillGuard,
        };
        const MIB: u64 = 1 << 20;
        for (card, budget) in [(8017 * MIB, 6860 * MIB), (16_048 * MIB, 15 << 30)] {
            let over = Figures { budget, system: budget, used: budget + 256 * MIB };
            let under = Figures { used: budget, ..over };
            let mut guard = WddmSpillGuard::new();
            let mut excluded = WddmSpillGuard::new();

            for _ in 0..(SPILL_SUSTAINED_LOOKS - 1) {
                let action = guard.observe(card, over);
                assert!(!action.warn && !action.trim);
            }
            assert_eq!(guard.observe(card, under), WddmSpillAction::default());

            for sustained in 1..SPILL_SUSTAINED_LOOKS {
                let action = guard.observe(card, over);
                assert_eq!(action, WddmSpillAction { sustained, ..WddmSpillAction::default() });
            }
            assert_eq!(
                guard.observe(card, over),
                WddmSpillAction { warn: true, trim: true, sustained: SPILL_SUSTAINED_LOOKS }
            );
            for _ in 0..SPILL_TRIM_COOLDOWN_LOOKS {
                let action = guard.observe(card, over);
                assert!(!action.warn && !action.trim);
                assert_eq!(excluded.observe(6 << 30, over), WddmSpillAction::default());
                assert_eq!(excluded.observe(32 << 30, over), WddmSpillAction::default());
            }
            let next_trim = guard.observe(card, over);
            assert!(!next_trim.warn && next_trim.trim);
        }
    }
}
