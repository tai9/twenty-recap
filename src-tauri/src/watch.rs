//! Claude Desktop edits recap.md behind the app's back, so the meeting last opened is watched.
use crate::applog::report;
use crate::logic::is_processing;
use crate::state::{self, App, lock};
use std::thread;
use std::time::Duration;
use tauri::AppHandle;

/// What recap.md holds; None when there is none.
pub type Content = Option<Vec<u8>>;

/// Records `now` and tells whether recap.md changed since the last look. `now` is None while a run of the app's own
/// is writing: what it leaves behind is the new starting point, not a change.
pub fn observe(seen: &mut Option<Content>, now: Option<Content>) -> bool {
    let changed = matches!((&*seen, &now), (Some(before), Some(after)) if before != after);
    *seen = now;
    changed
}

fn content(state: &App, id: &str) -> Option<Content> {
    let running = state.busy(id) || state.store.get(id).is_ok_and(|m| is_processing(m.status));
    (!running).then(|| state.store.dir(id).ok().and_then(|dir| std::fs::read(dir.join("recap.md")).ok()))
}

/// Watches `id` from now on. Opening the same meeting again keeps what was seen, so no change slips through.
pub fn watch(state: &App, id: &str) {
    let mut watched = lock(&state.watched);
    if watched.as_ref().is_none_or(|(current, _)| current != id) {
        *watched = Some((id.to_string(), content(state, id)));
    }
}

pub fn spawn(app: AppHandle) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_millis(1500));
            let state = state::get(&app);
            let changed = lock(&state.watched).as_mut().and_then(|(id, seen)| {
                let now = content(&state, id);
                observe(seen, now).then(|| id.clone())
            });
            // A deleted meeting also "changes"; there is nothing to refresh then.
            if let Some(id) = changed
                && state.store.get(&id).is_ok()
                && let Err(e) = state.refresh(&app, &id, true)
            {
                report!("recap changed: {e:#}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_edits_from_outside_and_ignores_the_apps_own_runs() {
        let text = |t: &str| Some(t.as_bytes().to_vec());
        let mut seen = None;
        assert!(!observe(&mut seen, Some(text("a"))), "the first look is the starting point");
        assert!(!observe(&mut seen, Some(text("a"))));
        assert!(observe(&mut seen, Some(text("b"))));
        assert!(!observe(&mut seen, None), "busy");
        assert!(!observe(&mut seen, Some(text("written by the run"))));
        assert!(observe(&mut seen, Some(None)), "removed");
        assert!(observe(&mut seen, Some(text("new"))));
    }
}
