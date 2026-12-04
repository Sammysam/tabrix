//! Speed and answer check of the model:
//! `cargo run --release -p assistant --example bench -- <models folder> [model id]`
//! (the folder holds `<model id>/`). Prints load time, each answer and its speed.
#![allow(clippy::print_stdout, clippy::float_arithmetic)]

use assistant::chat::{prompt, system_prompt, system_turn, Message, Role};
use assistant::{catalog, engine::Engine, store};
use std::io::Write;

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("models folder");
    let model = args.next().map_or(catalog::DEFAULT, |id| catalog::by_id(&id).expect("model id"));
    let dir = store::model_dir(std::path::Path::new(&root), &model);
    let t = std::time::Instant::now();
    let mut engine = Engine::load(&dir, &model).expect("load");
    println!("{} ({}): loaded in {} ms", model.name, model.label, t.elapsed().as_millis());
    let sys = system_prompt("Lotus Spice & Tea Traders", "2026-11-15", "LKR", "");
    let t = std::time::Instant::now();
    engine.prime(&system_turn(&sys)).expect("prime");
    println!("instructions read in {} ms", t.elapsed().as_millis());
    let (mut tokens, mut ms) = (0usize, 0u128);
    for q in [
        "What is the difference between an invoice and a bill?",
        "What does reconciling a bank account mean?",
        "Why would the bank balance in TallyCheck differ from my bank statement?",
    ] {
        let msgs = vec![Message { role: Role::User, content: q.into() }];
        let p = prompt(&sys, &msgs, &[], |_| true);
        println!("\n> {q}");
        let stats = engine
            .generate(Some(&system_turn(&sys)), &p, 250, 1, &[], |s| {
                print!("{s}");
                let _ = std::io::stdout().flush();
                true
            })
            .expect("generate");
        tokens += stats.answer_tokens;
        ms += stats.answer_ms;
        println!(
            "\n[question read in {} ms; {} tokens in {} ms = {:.1} tokens/s]",
            stats.prompt_ms,
            stats.answer_tokens,
            stats.answer_ms,
            stats.answer_tokens as f64 * 1000.0 / stats.answer_ms.max(1) as f64
        );
    }
    println!("\nAVERAGE {:.1} tokens/s", tokens as f64 * 1000.0 / ms.max(1) as f64);
}
