//! Background synchronization worker.
//!
//! * Local changes are uploaded about two seconds after they are saved
//!   (`Api::call` requests a synchronization when the outbox grows).
//! * While online, a realtime listener on the shop's channel triggers a
//!   download as soon as another computer uploads something.
//! * Every minute a regular synchronization runs anyway, so nothing depends
//!   on the realtime connection.
//!
//! When the computer is offline all of this quietly fails and is retried;
//! the shop keeps working on its local database.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::realtime::Listener;
use crate::Api;

/// Regular synchronization interval.
pub const INTERVAL: Duration = Duration::from_secs(60);
/// Wait this long after a request so a burst of changes goes up together.
pub const DEBOUNCE: Duration = Duration::from_millis(1500);
/// After a failed attempt, requests do not retry sooner than this.
pub const RETRY_GAP: Duration = Duration::from_secs(20);

/// Run forever. `get_api` returns the current core (it can change, e.g. after
/// a database recovery); `after_cycle` runs after every synchronization
/// attempt (status events, automatic backups) with the synchronization
/// report when one ran (`{"report": {"pulled_rows": .., ..}}`).
pub fn run(get_api: impl Fn() -> Option<Arc<Api>>, mut after_cycle: impl FnMut(&Arc<Api>, Option<&Value>)) {
    let mut listener: Option<Listener> = None;
    let mut first = true;
    let mut last_failed: Option<Instant> = None;
    loop {
        let Some(api) = get_api() else {
            listener = None;
            std::thread::sleep(Duration::from_secs(5));
            continue;
        };
        if !first && api.wait_for_sync_request(INTERVAL) {
            std::thread::sleep(DEBOUNCE);
            if let Some(t) = last_failed {
                if let Some(rest) = RETRY_GAP.checked_sub(t.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
            // Requests that came in meanwhile are covered by this cycle.
            api.wait_for_sync_request(Duration::ZERO);
        }
        first = false;
        let report = match api.background_sync() {
            Ok(r) => {
                last_failed = None;
                r
            }
            Err(e) => {
                last_failed = Some(Instant::now());
                log::info!("background sync: {e}");
                None
            }
        };
        update_listener(&api, &mut listener);
        after_cycle(&api, report.as_ref());
    }
}

/// Start, restart or stop the realtime listener to match the shop the
/// computer is connected to.
fn update_listener(api: &Arc<Api>, listener: &mut Option<Listener>) {
    let target = api.realtime_target().ok().flatten();
    if listener.as_ref().map(Listener::target) == target.as_ref() {
        return;
    }
    *listener = target.map(|t| {
        let weak = Arc::downgrade(api);
        Listener::start(t, move || {
            if let Some(api) = weak.upgrade() {
                api.request_sync();
            }
        })
    });
    api.set_realtime_flag(listener.as_ref().map(Listener::connected_flag));
}
