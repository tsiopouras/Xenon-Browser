//! What tabs use (xenon://usage) and the memory limit. Figures come from Chromium's own task manager,
//! which only samples while somebody holds it: the usage page while it is visible, or a limit check.

use super::*;

const GB: i64 = 1 << 30;
/// How often a set limit is checked, and how long an unloaded tab gets to give its memory back.
const CHECK_MS: i64 = 20_000;
const SETTLE_MS: i64 = 4_000;
/// Tabs left less than this ago stay, so going back and forth between two tabs does not reload them each time.
const RECENT_SECS: u64 = 60;

/// One process: its memory is counted once, however many tabs live in it.
#[derive(Clone, Debug, PartialEq)]
struct Process {
    tasks: Vec<i64>,
    memory: i64,
    cpu: f64,
}

#[derive(Default)]
struct State {
    manager: Option<(TaskManager, Instant)>,
    checking: bool,
    /// Tabs the limit asked to unload and when. One that stayed (busy) is not asked again for a while.
    asked: std::collections::HashMap<u32, Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// (task, memory, cpu) in the task manager's order, where tasks of one process follow each other.
/// shortcut: CEF does not name the process, so neighbours with identical figures count as one; two processes
/// equal to the byte would be merged until the next reading. Compare process ids if CEF ever exposes them.
fn by_process(tasks: &[(i64, i64, f64)]) -> Vec<Process> {
    let mut out: Vec<Process> = vec![];
    for &(id, memory, cpu) in tasks {
        match out.last_mut() {
            Some(p) if memory > 0 && p.memory == memory && p.cpu == cpu => p.tasks.push(id),
            _ => out.push(Process { tasks: vec![id], memory: memory.max(0), cpu }),
        }
    }
    out
}

/// Every Xenon process, or None until the first reading (a second or two after a pause).
fn processes() -> Option<Vec<Process>> {
    let had = state(|s| s.manager.as_ref().map(|m| m.0.clone()));
    let tm = had.or_else(task_manager_get)?;
    state(|s| s.manager = Some((tm.clone(), Instant::now())));
    // Letting go of the manager stops the sampling.
    on_ui_delayed(6_000, || {
        let old = state(|s| s.manager.take_if(|m| m.1.elapsed().as_secs() >= 5));
        drop(old);
    });
    let mut ids = vec![0i64; tm.tasks_count()];
    tm.task_ids_list(Some(&mut ids));
    let tasks: Vec<(i64, i64, f64)> = ids.into_iter().filter_map(|id| task(&tm, id)).collect();
    // The browser process comes first.
    tasks.first().is_some_and(|t| t.1 > 0).then(|| by_process(&tasks))
}

/// The cef crate's task_info() throws away what CEF writes, so this calls the C function itself.
fn task(tm: &TaskManager, id: i64) -> Option<(i64, i64, f64)> {
    let raw = ImplTaskManager::get_raw(tm);
    // SAFETY: `tm` keeps the object alive; the struct is plain data, zeroed, with its size set as CEF
    // requires, and the title CEF allocates in it is freed.
    unsafe {
        let mut i: sys::cef_task_info_t = std::mem::zeroed();
        i.size = std::mem::size_of::<sys::cef_task_info_t>();
        let ok = (*raw).get_task_info?(raw, id, &mut i) == 1;
        sys::cef_string_utf16_clear(&mut i.title);
        ok.then_some((id, i.memory, if i.cpu_usage.is_finite() { i.cpu_usage } else { 0.0 }))
    }
}

/// Can go without anyone noticing: has a page, and it is not on screen.
pub(super) fn in_background(w: &Win, t: &Tab) -> bool {
    let split = w.split_shown && w.split.is_some_and(|(a, b)| t.id == a || t.id == b);
    t.view.is_some() && t.peek.is_none() && t.id != w.active && !split
}

// ---------------------------------------------------------------- xenon://usage

/// Tabs a page may see and act on: normal windows see each other, a private window only itself.
fn sees(asker: (u32, Kind), w: &Win) -> bool {
    w.id == asker.0 || (asker.1 == Kind::Normal && w.kind == Kind::Normal)
}

fn asker(browser_id: i32) -> Option<(u32, Kind)> {
    let (w, _) = find_browser(browser_id)?;
    Some((w, window_kind(w)?))
}

pub fn report(browser_id: i32) -> J {
    let (Some(me), Some(procs)) = (asker(browser_id), processes()) else { return json!({ "ready": false }) };
    let mut unloaded = 0;
    let tabs: Vec<(Option<Browser>, J)> = shell(|s| {
        s.wins
            .iter()
            .filter(|w| sees(me, w))
            .flat_map(|w| w.tabs.iter().map(move |t| (w, t)))
            .filter_map(|(w, t)| {
                let Some(v) = &t.view else {
                    unloaded += 1;
                    return None;
                };
                let title = if t.title.is_empty() { tab_fallback_title(&t.url) } else { t.title.clone() };
                let ws = w.spaces.list.iter().find(|x| x.id == t.ws && w.spaces.list.len() > 1).map(|x| &x.name);
                Some((v.browser(), json!({ "id": t.id, "title": title, "url": t.url, "icon": t.icon, "ws": ws, "idle": in_background(w, t) })))
            })
            .collect()
    });
    let tm = state(|s| s.manager.as_ref().map(|m| m.0.clone()));
    let mut rows: Vec<Vec<J>> = vec![vec![]; procs.len()];
    let mut starting = vec![];
    for (b, tab) in tabs {
        let task = b.zip(tm.as_ref()).map_or(-1, |(b, tm)| tm.task_id_for_browser_id(b.identifier()));
        match procs.iter().position(|p| p.tasks.contains(&task)) {
            Some(i) => rows[i].push(tab),
            None => starting.push(tab),
        }
    }
    let sum = |it: &mut dyn Iterator<Item = &Process>| it.fold((0, 0.0), |(m, c), p| (m + p.memory, c + p.cpu));
    let total = sum(&mut procs.iter());
    let other = sum(&mut procs.iter().zip(&rows).filter(|(_, r)| r.is_empty()).map(|(p, _)| p));
    let mut groups: Vec<J> = procs.iter().zip(rows).filter(|(_, r)| !r.is_empty()).map(|(p, r)| json!({ "memory": p.memory, "cpu": p.cpu, "tabs": r })).collect();
    groups.extend(starting.into_iter().map(|t| json!({ "memory": 0, "cpu": 0, "tabs": [t] })));
    json!({
        "ready": true, "memory": total.0, "cpu": total.1, "groups": groups, "unloaded": unloaded,
        "other": { "memory": other.0, "cpu": other.1 }, "limit_gb": settings::get().memory_limit_gb,
    })
}

/// A button on the usage page. "ask" unloads only if nothing would be lost; see `is_loaded`.
pub fn act(browser_id: i32, tab: u32, what: &str) -> bool {
    let Some(me) = asker(browser_id) else { return false };
    let Some(win_id) = shell(|s| s.wins.iter().find(|w| sees(me, w) && w.tabs.iter().any(|t| t.id == tab)).map(|w| w.id)) else { return false };
    match what {
        "show" => {
            focus_tab(tab);
            if let Some(w) = win(win_id, |w| w.window.clone()).flatten() {
                w.activate();
            }
        }
        "close" => close_tab(win_id, tab),
        "unload" => unload_tab(win_id, tab),
        "ask" => {
            if let Some((_, b)) = tab_browser(tab) {
                crate::inject::ask_idle(&b);
            }
        }
        _ => return false,
    }
    true
}

pub fn is_loaded(tab: u32) -> bool {
    shell(|s| s.wins.iter().flat_map(|w| &w.tabs).any(|t| t.id == tab && t.view.is_some() && !t.unloading))
}

// ---------------------------------------------------------------- Memory limit

/// Start checking if a limit is set; the checks end by themselves once it is off.
pub fn watch_limit() {
    if settings::get().memory_limit_gb > 0 && !state(|s| std::mem::replace(&mut s.checking, true)) {
        check();
    }
}

fn check() {
    let limit = settings::get().memory_limit_gb as i64;
    if limit == 0 {
        state(|s| s.checking = false);
        return;
    }
    let next = match processes() {
        None => 1_500,
        Some(p) if p.iter().map(|p| p.memory).sum::<i64>() <= limit.saturating_mul(GB) => CHECK_MS,
        // One at a time: measure again before the next one goes.
        Some(_) if shell(|s| s.wins.iter().flat_map(|w| &w.tabs).any(|t| t.unloading)) => SETTLE_MS,
        Some(_) => {
            let idle: Vec<(u32, u128)> = shell(|s| {
                s.wins.iter().flat_map(|w| w.tabs.iter().filter(|t| in_background(w, t) && !t.loading).map(|t| (t.id, t.last_active.elapsed().as_millis()))).collect()
            });
            let pick = state(|s| {
                s.asked.retain(|_, at| at.elapsed().as_secs() < RECENT_SECS);
                let pick = least_recent(&idle, |id| s.asked.contains_key(&id));
                if let Some(t) = pick {
                    s.asked.insert(t, Instant::now());
                }
                pick
            });
            match pick.and_then(tab_browser) {
                Some((_, b)) => {
                    // A page that plays or holds typing does not answer and stays.
                    crate::inject::ask_idle(&b);
                    SETTLE_MS
                }
                None => CHECK_MS,
            }
        }
    };
    on_ui_delayed(next, check);
}

/// The tab (id, milliseconds since used) that was left longest ago, if any may go.
fn least_recent(tabs: &[(u32, u128)], skip: impl Fn(u32) -> bool) -> Option<u32> {
    tabs.iter().filter(|t| t.1 >= RECENT_SECS as u128 * 1000 && !skip(t.0)).max_by_key(|t| t.1).map(|t| t.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_processes_count_once() {
        let p = by_process(&[(0, 40, 1.0), (1, 200, 5.0), (2, 200, 5.0), (3, 200, 0.0), (4, 40, 1.0), (5, 0, 0.0), (6, -1, 0.0)]);
        assert_eq!(p.iter().map(|p| p.tasks.clone()).collect::<Vec<_>>(), [vec![0], vec![1, 2], vec![3], vec![4], vec![5], vec![6]]);
        assert_eq!(p.iter().map(|p| p.memory).sum::<i64>(), 480);
    }

    #[test]
    fn oldest_tab_goes_first() {
        let tabs = [(1, 70_000), (2, 90_200), (3, 90_100), (4, 5_000)];
        assert_eq!(least_recent(&tabs, |_| false), Some(2));
        assert_eq!(least_recent(&tabs, |t| t == 2), Some(3));
        assert_eq!(least_recent(&[(4, 5_000), (5, 59_000)], |_| false), None, "just left");
    }
}
