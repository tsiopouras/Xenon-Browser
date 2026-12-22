use crate::app::us;
use cef::*;
pub fn probe() -> serde_json::Value {
    thread_local!(static TM: std::cell::RefCell<Option<TaskManager>> = const { std::cell::RefCell::new(None) });
    let t0 = std::time::Instant::now();
    TM.with(|t| { let mut t = t.borrow_mut(); if t.is_none() { *t = task_manager_get(); } });
    let tm = TM.with(|t| t.borrow().clone()).unwrap();
    let mut ids = vec![0i64; tm.tasks_count()];
    tm.task_ids_list(Some(&mut ids));
    let raw = ImplTaskManager::get_raw(&tm);
    let mut out = vec![];
    for id in ids {
        let mut i: sys::cef_task_info_t = unsafe { std::mem::zeroed() };
        i.size = std::mem::size_of::<sys::cef_task_info_t>();
        let ok = unsafe { ((*raw).get_task_info.unwrap())(raw, id, &mut i) };
        let t = TaskInfo::from(i);
        out.push(format!("{id} ok={ok} {:?} {} cpu={:.2} mem={} gpu={} infl={}", t.type_, t.title.to_string(), t.cpu_usage, t.memory, t.gpu_memory, t.is_gpu_memory_inflated));
    }
    for (b, _) in crate::shell::page_browsers() { out.push(format!("browser {} {} -> {}", b.identifier(), b.main_frame().map(|f| us(&f.url())).unwrap_or_default(), tm.task_id_for_browser_id(b.identifier()))); }
    out.push(format!("one_ref={} took={:?}", tm.has_one_ref(), t0.elapsed()));
    serde_json::json!(out)
}
pub fn drop_tm() {}
