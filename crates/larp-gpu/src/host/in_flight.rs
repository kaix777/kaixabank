use super::*;

fn is_breadcrumb_barrier(op: &D3D12_AUTO_BREADCRUMB_OP) -> bool {
    *op == D3D12_AUTO_BREADCRUMB_OP_RESOURCEBARRIER || *op == D3D12_AUTO_BREADCRUMB_OP_BARRIER
}

fn marker_pixel_hash(marker: &str) -> Option<u64> {
    let at = marker.find("pixel ")?;
    let hex = marker.get(at + 6..at + 22)?;
    u64::from_str_radix(hex, 16).ok()
}

fn in_flight_report(
    history: &[D3D12_AUTO_BREADCRUMB_OP],
    markers: &[(u32, String)],
    done: usize,
) -> (String, Vec<u64>) {
    let done = done.min(history.len());
    let stopped_on_barrier = history.get(done).is_some_and(is_breadcrumb_barrier);
    let before = if stopped_on_barrier {
        let mut prev = done;
        while prev > 0 && is_breadcrumb_barrier(&history[prev - 1]) {
            prev -= 1;
        }
        prev
    } else {
        done
    };
    let from = history[..before].iter().rposition(is_breadcrumb_barrier).map_or(0, |b| b + 1);
    let after = if stopped_on_barrier {
        let mut next = done + 1;
        while history.get(next).is_some_and(is_breadcrumb_barrier) {
            next += 1;
        }
        next
    } else {
        done
    };
    let to = history[after..]
        .iter()
        .position(is_breadcrumb_barrier)
        .map_or(history.len(), |b| (after + b).max(done.saturating_add(1).min(history.len())));
    let mut text = format!(", commands {from}..{to} between its barriers:");
    let mut pixels = Vec::new();
    let mut shown = 0;
    for i in from.max(before.saturating_sub(4))..to {
        let op = history[i];
        if op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER
            || (is_breadcrumb_barrier(&op) && i != done)
            || shown == 12
        {
            continue;
        }
        shown += 1;
        let marker = i
            .checked_sub(1)
            .filter(|&m| history[m] == D3D12_AUTO_BREADCRUMB_OP_SETMARKER)
            .and_then(|m| markers.iter().find(|(at, _)| *at as usize == m))
            .map_or("no marker", |(_, s)| s.as_str());
        text.push_str(&format!("; command {i} (op {}): {marker}", op.0));
        if (i == done || stopped_on_barrier)
            && let Some(h) = marker_pixel_hash(marker)
            && !pixels.contains(&h)
        {
            pixels.push(h);
        }
    }
    (text, pixels)
}

/// The commands that may have been running where a list stopped at
/// command `done`: those between the barriers around it (work between
/// barriers overlaps on the GPU), by kind, and what the markers just
/// before them say (`HostList::note_op`, `HostList::note_program`: with
/// device-removed data on).
pub(super) fn in_flight(history: &[D3D12_AUTO_BREADCRUMB_OP], markers: &[(u32, String)], done: usize) -> String {
    let (text, pixels) = in_flight_report(history, markers, done);
    if !pixels.is_empty() {
        STOPPED_PIXEL_PROGRAMS.lock().unwrap_or_else(|e| e.into_inner()).extend(pixels);
    }
    text
}

pub(super) static STOPPED_PIXEL_PROGRAMS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

#[cfg(test)]
mod in_flight_tests {
    use super::*;

    #[test]
    fn enhanced_barrier_bounds_draw_window_and_records_only_stopped_pixel() {
        let history = [
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED,
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH,
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED,
        ];
        let markers = vec![
            (0, "draw [vertex 1111111111111111, pixel aaaaaaaaaaaaaaaa]".to_owned()),
            (3, "draw [vertex 1111111111111111, pixel bbbbbbbbbbbbbbbb]".to_owned()),
            (5, "mesh [mesh 4cc64e0e379e2541, pixel 35dff73759428365]".to_owned()),
            (7, "mesh [mesh 06a8af4c912176a2, pixel d36148c34da53e8c]".to_owned()),
            (10, "draw [vertex 1111111111111111, pixel cccccccccccccccc]".to_owned()),
        ];

        let (text, pixels) = in_flight_report(&history, &markers, 6);
        assert!(text.starts_with(", commands 3..9 between its barriers:"), "{text}");
        assert!(!text.contains("aaaaaaaaaaaaaaaa"), "leaked before op 45: {text}");
        assert!(text.contains("bbbbbbbbbbbbbbbb"), "missing sibling draw: {text}");
        assert!(text.contains("35dff73759428365"), "missing stopped draw: {text}");
        assert!(text.contains("d36148c34da53e8c"), "missing post-done draw: {text}");
        assert!(!text.contains("cccccccccccccccc"), "leaked past op 45: {text}");
        assert_eq!(pixels, vec![0x35df_f737_5942_8365]);
    }

    #[test]
    fn stop_on_enhanced_barrier_exposes_adjacent_draws_and_deduplicates_learned_pixels() {
        let history = [
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCH,
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINDEXEDINSTANCED,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH,
            D3D12_AUTO_BREADCRUMB_OP_BARRIER,
            D3D12_AUTO_BREADCRUMB_OP_SETMARKER,
            D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED,
        ];
        let markers = vec![
            (0, "draw [vertex 8157a974717876a9, pixel 3ded230430ee2590]".to_owned()),
            (2, "dispatch [compute 5c6224a6bc3a4066]".to_owned()),
            (5, "indexed [vertex ed734c953c0eac78, pixel 5b224bc191a49362]".to_owned()),
            (7, "mesh [mesh 4cc64e0e379e2541, pixel 35dff73759428365]".to_owned()),
            (9, "mesh [mesh 4cc64e0e379e2541, pixel 35dff73759428365]".to_owned()),
            (12, "draw [vertex 1111111111111111, pixel deadbeefdeadbeef]".to_owned()),
        ];

        let (text, pixels) = in_flight_report(&history, &markers, 4);
        assert!(text.starts_with(", commands 0..11 between its barriers:"), "{text}");
        assert!(text.contains("command 1 (op 3): draw [vertex 8157a974717876a9, pixel 3ded230430ee2590]"), "{text}");
        assert!(text.contains("command 4 (op 45): no marker"), "{text}");
        assert!(text.contains("command 6 (op 4): indexed [vertex ed734c953c0eac78, pixel 5b224bc191a49362]"), "{text}");
        assert!(text.contains("command 8 (op 42): mesh [mesh 4cc64e0e379e2541, pixel 35dff73759428365]"), "{text}");
        assert!(!text.contains("deadbeefdeadbeef"), "leaked past second barrier: {text}");
        assert_eq!(pixels, vec![0x3ded_2304_30ee_2590, 0x5b22_4bc1_91a4_9362, 0x35df_f737_5942_8365]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Touch, meet, parse_wave_override};

    #[test]
    fn wave_override_respects_device_bounds() {
        assert_eq!(parse_wave_override("32", 32, 64), Some(32));
        assert_eq!(parse_wave_override("64", 32, 64), Some(64));
        assert_eq!(parse_wave_override("64", 32, 32), None);
        assert_eq!(parse_wave_override("16", 32, 64), None);
    }

    #[test]
    fn meet_orders_cross_queue_rt_writes() {
        let mut w = Touch::default();
        w.rt_writes = true;
        let mut r = Touch::default();
        r.rt_reads = true;
        let r2 = Touch::default();
        assert!(meet(&w, &r).order);
        assert!(meet(&r, &w).order);
        assert!(meet(&w, &w).order);
        assert!(!meet(&r, &r).order);
        assert!(!meet(&r, &r2).order);
    }
}
