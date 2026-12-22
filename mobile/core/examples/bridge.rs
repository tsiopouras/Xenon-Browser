//! For test/page.cjs: the calls Kotlin makes into the core, as one JSON array per line.
use std::io::{BufRead, Write};
use xenon::{cosmetic, generic, kind, settings, shields};

fn main() {
    settings::set("{}");
    shields::init(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lists"), &std::env::temp_dir().join("xenon-mobile-none"));
    while !shields::is_ready() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let a: Vec<String> = serde_json::from_str(&line).unwrap();
        let out = match a[0].as_str() {
            "check" => shields::check(&a[1], &a[2], kind(&a[1], &a[3], a[4] == "1", "GET", false), 1).is_some().to_string(),
            "cosmetic" => cosmetic(&a[1]).unwrap_or_default(),
            _ => generic(&a[1]),
        };
        println!("{}", serde_json::json!(out));
        std::io::stdout().flush().unwrap();
    }
}
