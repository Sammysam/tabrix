//! D86: prints the assistant's exact instructions (with the lookups), for making
//! training data that matches what the app sends: `cargo run -p api-server --example print_system_prompt`.
#![allow(clippy::print_stdout)]

fn main() {
    let company = std::env::args().nth(1).unwrap_or_else(|| "Lotus Spice & Tea Traders".to_string());
    let today = std::env::args().nth(2).unwrap_or_else(|| "2026-11-15".to_string());
    let currency = std::env::args().nth(3).unwrap_or_else(|| "LKR".to_string());
    print!("{}", assistant::chat::system_prompt(&company, &today, &currency, &api_server::assistant_tools::specs()));
}
