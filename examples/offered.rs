//! Asks an agent what it lets be chosen, as the Agent panel does before a conversation: `cargo run --example offered omp`.
use typecase_agent::{AgentKind, Chosen};

fn main() {
    let kind = match std::env::args().nth(1).as_deref() {
        Some("pi") => AgentKind::Pi,
        Some("claude") => AgentKind::Claude,
        _ => AgentKind::Omp,
    };
    let folder = std::env::temp_dir().join("typecase-offered-example");
    let search = typecase_agent::path::search_path(&folder.join("bin"));
    let started = std::time::Instant::now();
    match typecase_agent::offered(kind, None, &folder, &search, &Chosen::default()) {
        Ok(settings) => {
            for setting in settings {
                let providers: std::collections::BTreeSet<_> = setting
                    .choices
                    .iter()
                    .filter_map(|choice| choice.provider.clone())
                    .collect();
                println!(
                    "{} ({:?}): {} choices, current {:?}, providers {:?}",
                    setting.name,
                    setting.kind,
                    setting.choices.len(),
                    setting.current,
                    providers
                );
            }
        }
        Err(why) => println!("not asked: {why}"),
    }
    println!("in {:?}", started.elapsed());
}
