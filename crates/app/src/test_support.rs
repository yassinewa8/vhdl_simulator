//! Helpers shared by the tests of several modules.

use std::path::Path;
use std::time::Duration;

use crate::recent::RecentProjects;
use crate::state::AppState;
use crate::wave_list::RowRef;

/// The app with a small waveform open, its first `count` signals shown and
/// the first of them selected.
pub fn state_with_waves(count: usize) -> AppState {
    let mut state = AppState::new(RecentProjects::default());
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/waves/types_tb.fst");
    state.waves.open(&file, || {});
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while state.waves.wave.is_none() && std::time::Instant::now() < deadline {
        state.waves.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    let ids = state.waves.wave.as_ref().expect("the fixture opens").all_signals();
    state.waves.add(&ids[..count], || {});
    while state.waves.loading_progress().is_some() && std::time::Instant::now() < deadline {
        state.waves.poll();
        std::thread::sleep(Duration::from_millis(5));
    }
    state.waves.track_edits(false);
    state.waves.select_only(Some(RowRef::top(0)));
    state
}
