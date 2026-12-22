//! One question to a page through the channel Chromium's developer tools use, which stays closed otherwise.

use crate::app::on_ui_delayed;
use cef::*;
use serde_json::{Value as J, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

type Done = Box<dyn FnOnce(Option<J>)>;

thread_local! {
    /// Id of the question -> who waits for the answer, and the listener that will hear it.
    static OPEN: RefCell<HashMap<i32, (Done, Registration)>> = RefCell::default();
    /// Far away from the ids the developer tools themselves count up.
    static NEXT: Cell<i32> = const { Cell::new(1_900_000_000) };
}

wrap_dev_tools_message_observer! {
    struct Answer {
        id: i32,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(&self, _browser: Option<&mut Browser>, message_id: ::std::os::raw::c_int, success: ::std::os::raw::c_int, result: Option<&[u8]>) {
            if message_id == self.id {
                let answer = serde_json::from_slice::<J>(result.unwrap_or_default()).ok().filter(|_| success == 1);
                let id = self.id;
                // Not from in here: this listener goes with its question.
                on_ui_delayed(0, move || finish(id, answer));
            }
        }
    }
}

fn finish(id: i32, answer: Option<J>) {
    if let Some((done, _)) = OPEN.with_borrow_mut(|o| o.remove(&id)) {
        done(answer);
    }
}

/// Ask; `done` gets the result, or None if the page refuses, is gone or does not answer within `ms`.
pub fn ask(b: &Browser, method: &str, params: J, ms: i64, done: impl FnOnce(Option<J>) + 'static) {
    let id = NEXT.get();
    NEXT.set(id + 1);
    let Some(h) = b.host() else { return done(None) };
    let Some(listener) = h.add_dev_tools_message_observer(Some(&mut Answer::new(id))) else { return done(None) };
    OPEN.with_borrow_mut(|o| o.insert(id, (Box::new(done), listener)));
    let text = json!({"id": id, "method": method, "params": params}).to_string();
    if h.send_dev_tools_message(Some(text.as_bytes())) != 1 {
        return finish(id, None);
    }
    on_ui_delayed(ms, move || finish(id, None));
}
