//! "Tidy old tabs": tabs of normal windows nobody opened for some days are closed and kept in a list
//! (History › Tidied tabs), from where they open again. Off until a number of days is chosen.
//! Pinned and grouped tabs, split halves and the tab each workspace returns to always stay.

use crate::shell::{self, Kind, Tab};
use crate::{settings, store};
use cef::ImplBrowserView;
use serde_json::json;

const DAY: u64 = 86400;

/// While Xenon is closed a tab ages by a day at most: a holiday must not sweep everything away.
pub fn used_after_break(used: u64, saved: u64, now: u64) -> u64 {
    used.saturating_add(now.saturating_sub(saved).saturating_sub(DAY)).min(now)
}

fn is_old(t: &Tab, keep: &[u32], now: u64, days: u64) -> bool {
    // The list does not know accounts: a tab of another one would come back signed in as the main one.
    !t.pinned && t.group == 0 && t.acct == 0 && !keep.contains(&t.id) && now.saturating_sub(t.used) > days * DAY
}

/// Runs with the memory saver's one-minute check.
pub fn run() {
    let days = settings::get().tidy_days;
    if days == 0 {
        return;
    }
    let now = store::now();
    for win_id in shell::window_ids() {
        let (mut ask, mut gone) = (vec![], vec![]);
        shell::win(win_id, |w| {
            if w.kind != Kind::Normal {
                return;
            }
            let split = w.split.map_or([0, 0], |(a, b)| [a, b]);
            let keep: Vec<u32> = w.spaces.list.iter().map(|s| s.active).chain(split).chain([w.active]).collect();
            for t in w.tabs.iter().filter(|t| is_old(t, &keep, now, days)) {
                match t.view.as_ref() {
                    // Still loaded: unload it first, which a page with unsaved typing or sound refuses. Next minute it goes.
                    Some(v) if t.peek.is_none() && !t.loading => ask.extend(v.browser()),
                    Some(_) => {}
                    None => gone.push(t.id),
                }
            }
        });
        ask.iter().for_each(crate::inject::ask_idle);
        let tabs = shell::drop_unloaded(win_id, &gone);
        // Oldest first, so the list reads newest first.
        let mut kept: Vec<store::Visit> = tabs.into_iter().filter(|t| !t.url.starts_with("xenon://start") && t.url != "about:blank").map(|t| store::Visit { url: t.url, title: t.title, ts: now }).collect();
        kept.reverse();
        if !kept.is_empty() {
            let n = kept.len();
            store::tidied_add(kept);
            shell::set_toast(win_id, json!({"text": if n == 1 { "Tidied 1 old tab".into() } else { format!("Tidied {n} old tabs") }, "ok": true, "url": "xenon://history/#tidied"}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forgotten_tabs() {
        let now = 100 * DAY;
        let tab = |f: fn(&mut Tab)| {
            let mut t = Tab::new(1, "https://a.test/", "");
            t.used = now - 8 * DAY;
            f(&mut t);
            t
        };
        assert!(is_old(&tab(|_| ()), &[2], now, 7));
        assert!(!is_old(&tab(|_| ()), &[1], now, 7), "the tab a workspace returns to");
        assert!(!is_old(&tab(|t| t.pinned = true), &[], now, 7));
        assert!(!is_old(&tab(|t| t.group = 3), &[], now, 7));
        assert!(!is_old(&tab(|t| t.used += 2 * DAY), &[], now, 7));
        assert!(!is_old(&tab(|t| t.used = u64::MAX), &[], now, 7), "a clock that was set back");
    }

    #[test]
    fn breaks_count_a_day_at_most() {
        assert_eq!(used_after_break(1000, 2000, 2000 + 8 * 3600), 1000);
        assert_eq!(used_after_break(1000, 2000, 2000 + 21 * DAY), 1000 + 20 * DAY);
        assert_eq!(used_after_break(5000, 5000, 100), 100, "clock set back");
    }
}
