//! The phone's half of the sync, to try against a real Xenon: phone <address> <key> <question as JSON>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    println!("{}", xenon::exchange(&a[1], &a[2], &a[3]));
}
