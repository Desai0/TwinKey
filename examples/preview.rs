use twinkey::{
    config::Settings,
    engine::{Engine, Rules, manual},
    platform::Layout,
};

fn main() {
    let rules = Rules::bundled();
    let engine = Engine::new(rules.clone());
    let config = Settings::default();
    let (typos, yo) = rules.lengths();
    println!("{typos} / {yo}");
    for input in std::env::args().skip(1) {
        println!(
            "{}  ->  {}  /  {}",
            input,
            engine.preview(&input, &config),
            manual(&input, Layout::Ru, Layout::En)
        );
    }
}
