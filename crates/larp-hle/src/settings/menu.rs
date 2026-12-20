//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn by `larp_gpu::overlay`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::overlay::{self, Band, MiddleHit, Panel, Row, Span, Tone};

use super::{Pick, QUEUED, State, file, save, state};

#[derive(Debug, Clone, Copy)]
enum PointerEvent {
    Click(MiddleHit),
    RightClick,
    Wheel(i32),
}

static POINTER_EVENTS: Mutex<Vec<PointerEvent>> = Mutex::new(Vec::new());

/// Queues a hit-tested left click over the F10 settings menu panel.
pub fn push_click(hit: MiddleHit) {
    POINTER_EVENTS.lock().unwrap_or_else(|e| e.into_inner()).push(PointerEvent::Click(hit));
}

/// Queues a right click over the F10 settings menu (cancel edit / close).
pub fn push_right_click() {
    POINTER_EVENTS.lock().unwrap_or_else(|e| e.into_inner()).push(PointerEvent::RightClick);
}

/// Queues a mouse wheel delta over the F10 settings menu.
pub fn push_wheel(delta: i32) {
    if delta != 0 {
        POINTER_EVENTS.lock().unwrap_or_else(|e| e.into_inner()).push(PointerEvent::Wheel(delta));
    }
}

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 2;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; 2],
    top: [usize; 2],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default).
    edit: Option<usize>,
    /// What was held at the last poll.
    held: u32,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (a refused change).
    note: Option<String>,
}

const PAGES: [Page; 2] = [Page::Picture, Page::Untested];

/// The options of page `page`, by index into the state's: not one given
/// at the launch alone.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| s.opts[i].def.page == PAGES[page] && !s.opts[i].def.at_launch())
        .collect()
}

/// Where `pick` stands in an option's picks: the default first.
fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// The menu's share of a poll of the input: `held`, the actions held now,
/// and whether anything at all is pressed. True if the title is to get no
/// input from this poll.
pub fn input(held: u32, anything: bool) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close(s);
        } else {
            s.menu.open = true;
            s.menu.swallow = false;
            show(s);
        }
        return true;
    }
    if !s.menu.open {
        POINTER_EVENTS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let pointer_events = std::mem::take(&mut *POINTER_EVENTS.lock().unwrap_or_else(|e| e.into_inner()));
    let pointer_acted = !pointer_events.is_empty();
    for ev in pointer_events {
        apply_pointer(s, ev);
        if !s.menu.open {
            return true;
        }
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
    }
    if (act != 0 || pointer_acted) && s.menu.open {
        show(s);
    }
    true
}

fn apply_pointer(s: &mut State, ev: PointerEvent) {
    match ev {
        PointerEvent::Wheel(delta) => {
            act_on(s, if delta > 0 { UP } else { DOWN });
        }
        PointerEvent::RightClick => {
            act_on(s, BACK);
        }
        PointerEvent::Click(MiddleHit::Page(p)) => {
            if p < PAGES.len() && s.menu.page != p {
                s.menu.page = p;
                s.menu.edit = None;
                s.menu.note = None;
            }
        }
        PointerEvent::Click(MiddleHit::Row { slot, col }) => {
            let page = s.menu.page;
            let list = on_page(s, page);
            let target = s.menu.top[page] + slot;
            if target >= list.len() {
                return;
            }
            let was_selected = s.menu.cursor[page] == target;
            s.menu.cursor[page] = target;
            if !was_selected {
                s.menu.edit = None;
                s.menu.note = None;
                if col >= VALUE_AT && col < WHEN_AT {
                    act_on(s, if col < VALUE_AT + 12 { LEFT } else { RIGHT });
                }
            } else if s.menu.edit.is_some() {
                if col >= VALUE_AT && col < WHEN_AT {
                    act_on(s, if col < VALUE_AT + 12 { LEFT } else { RIGHT });
                } else {
                    act_on(s, CONFIRM);
                }
            } else if col >= VALUE_AT && col < WHEN_AT {
                act_on(s, if col < VALUE_AT + 12 { LEFT } else { RIGHT });
            } else {
                act_on(s, CONFIRM);
            }
        }
    }
}

fn close(s: &mut State) {
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = true;
    overlay::hide();
}

fn act_on(s: &mut State, act: u32) {
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let n = s.opts[o].def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            change(s, o, pick(e));
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | RIGHT) != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => {
                let e = index(s.opts[o].wanted);
                let n = s.opts[o].def.choices.len() + 1;
                let next = if act & LEFT != 0 {
                    (e + n - 1) % n
                } else {
                    (e + 1) % n
                };
                s.menu.edit = Some(next);
            }
        }
    } else if act & PREV_PAGE != 0 {
        s.menu.page = (page + PAGES.len() - 1) % PAGES.len();
    } else if act & NEXT_PAGE != 0 {
        s.menu.page = (page + 1) % PAGES.len();
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => s.menu.edit = Some(index(s.opts[o].wanted)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    // The cursor's row stays in view.
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if def.target == Target::RayTracing && s.live {
                s.refresh_rt = true;
                QUEUED.store(true, std::sync::atomic::Ordering::Release);
            }
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

/// Words of `text` in lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span {
        column,
        text: text.into(),
        tone,
    }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    let mut title = vec![
        span(1, "KAIXABANK", Tone::Value),
        span(12, "SETTINGS", Tone::Heading),
    ];
    let mut column = 46;
    for (i, name) in ["Picture", "Untested"].iter().enumerate() {
        let tone = if i == page { Tone::Value } else { Tone::Dim };
        let text = if i == page {
            format!("[{name}]")
        } else {
            format!(" {name} ")
        };
        let width = text.len() as u16 + 2;
        title.push(span(column, text, tone));
        column += width;
    }
    rows.push(row(Band::Title, title));
    let about_page = match PAGES[page] {
        Page::Picture => "Read in the title's code.",
        Page::Untested => "Read by the title; their effect on this host is not known.",
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at;
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, Some(e)) => {
                spans.push(span(
                    VALUE_AT,
                    format!("< {} >", opt.text(pick(e))),
                    Tone::Value,
                ));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                spans.push(span(VALUE_AT, opt.text(opt.wanted), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let selected = list.get(at).map(|&o| &s.opts[o]);
    let mut about = selected.map_or_else(Vec::new, |o| wrap(o.def.about, (COLUMNS - 2) as usize));
    about.resize(ABOUT_ROWS, String::new());
    for line in about.into_iter().take(ABOUT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                String::new(),
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def.target)
                };
                (file::when(when), tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.edit.is_some() {
        "Left/Right choose   A/Enter set   B/Esc cancel"
    } else {
        "Up/Dn move   Lt/Rt edit   Tab/PgDn page   Enter set   Esc close"
    };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    rows.push(row(Band::Plain, vec![span(1, "Kaixabank  |  F10 Settings  |  F9 Perf  |  F2 Cursor", Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod menu_tests {
    use super::*;
    use crate::settings::{Opt, RT_MODE, file};
    use larp_game::settings::SETTINGS;

    fn test_state(path: std::path::PathBuf) -> State {
        let opts = SETTINGS
            .iter()
            .map(|def| Opt {
                def,
                wanted: None,
                running: None,
                queued: None,
                title: None,
                env: None,
            })
            .collect();
        State {
            path,
            file: file::File::parse(&file::default_text()),
            opts,
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
            refresh_rt: false,
        }
    }

    #[test]
    fn left_right_changes_selected_option_without_switching_page() {
        let path = std::env::temp_dir().join("kaixabank-menu-test-lr.ini");
        let _ = std::fs::remove_file(&path);
        let mut s = test_state(path.clone());
        let list = on_page(&s, 0);
        let rt_pos = list
            .iter()
            .position(|&idx| s.opts[idx].def.target == Target::RayTracing)
            .expect("ray_tracing on picture page");
        s.menu.cursor[0] = rt_pos;

        // Pressing RIGHT opens edit mode on RayTracing and steps from default (0) -> off (1), staying on page 0.
        act_on(&mut s, RIGHT);
        assert_eq!(s.menu.page, 0);
        assert_eq!(s.menu.edit, Some(1));

        // Pressing RIGHT again steps to reduced (2), then CONFIRM commits.
        act_on(&mut s, RIGHT);
        assert_eq!(s.menu.edit, Some(2));
        act_on(&mut s, CONFIRM);
        assert_eq!(s.menu.edit, None);
        let opt_idx = list[rt_pos];
        assert_eq!(s.opts[opt_idx].wanted, Some(1));
        assert_eq!(RT_MODE.load(std::sync::atomic::Ordering::Relaxed), 1);

        // PREV_PAGE / NEXT_PAGE switch sections cleanly.
        act_on(&mut s, NEXT_PAGE);
        assert_eq!(s.menu.page, 1);
        act_on(&mut s, PREV_PAGE);
        assert_eq!(s.menu.page, 0);

        // Switching RayTracing into `off` defers until restart (`When::Start`) instead of tearing down RT live.
        let prev_rt = RT_MODE.load(std::sync::atomic::Ordering::Relaxed);
        act_on(&mut s, LEFT);
        assert_eq!(s.menu.edit, Some(1)); // "off"
        act_on(&mut s, CONFIRM);
        assert_eq!(s.opts[opt_idx].wanted, Some(0));
        assert_eq!(s.opts[opt_idx].running, Some(1));
        assert_eq!(RT_MODE.load(std::sync::atomic::Ordering::Relaxed), prev_rt);
        assert!(matches!(s.opts[opt_idx].when(true), When::Start(_)));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pointer_click_selects_and_edits_row() {
        let path = std::env::temp_dir().join("kaixabank-menu-test-mouse.ini");
        let _ = std::fs::remove_file(&path);
        let mut s = test_state(path.clone());

        apply_pointer(&mut s, PointerEvent::Click(MiddleHit::Row { slot: 2, col: VALUE_AT + 14 }));
        assert_eq!(s.menu.page, 0);
        assert_eq!(s.menu.cursor[0], 2);
        assert!(s.menu.edit.is_some());

        apply_pointer(&mut s, PointerEvent::Click(MiddleHit::Row { slot: 2, col: LABEL_AT }));
        assert_eq!(s.menu.edit, None);

        apply_pointer(&mut s, PointerEvent::Click(MiddleHit::Page(1)));
        assert_eq!(s.menu.page, 1);

        let _ = std::fs::remove_file(&path);
    }
}
