mod cli_tests;

use agfix::{Args, Command, parse};

fn main() {
    let _ = (Args::default, Command::Detect, parse);
    println!("agfix — Antigravity CLI region-gate patcher");
}
