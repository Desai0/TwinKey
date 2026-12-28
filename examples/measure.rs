//! Replays independent typing sessions. Run tools/context.py to generate the
//! optional dev/test splits. This program never installs OS event handlers.
use twinkey::{
    config::Settings,
    engine::{Engine, Rules, manual},
    platform::{Layout, Snapshot, Trigger},
};
fn main() {
    let rules = Rules::bundled();
    let cfg = Settings {
        instant: !std::env::args().any(|v| v == "slow"),
        mac_keys: cfg!(target_os = "macos") || std::env::args().any(|v| v == "mac"),
        ..Default::default()
    };
    let ru = if cfg.mac_keys {
        Layout::RuMac
    } else {
        Layout::Ru
    };
    let groups = [
        (
            "ru one",
            "да|нет|тут|там|как|где|что|кто|уже|ещё|вот|так|можно|ладно|ок|ну|ты|он|мы|не",
        ),
        (
            "ru phrase",
            "Мы дома|Он там|Вы где|Ты как|Кто там|Где ты|Я уже дома|Я могу|Он не смог|Мы за|Вы тут|Я всё понял|Ты же знаешь|Это ты|Не надо|Как ты|Она тут|Да нет|Что там|Я хочу спать",
        ),
        (
            "ru prep",
            "в доме|в офисе|на месте|на связи|у меня|у нас|у них|к нам|к тебе|с ним|с ней|с утра|до завтра|за мной|за что|по делу|не могу|ну да|а ты|и что",
        ),
        (
            "en phrase",
            "I am here|it is me|are you ok|we are home|hi there|no way|of course|I do|how are you|yes please",
        ),
        (
            "keep",
            "Ctrl Z|Gen Z|Plan B|I am here|see you|on my way|no way|ok bro|in my room|go to bed|at home|I like it|API key|GitHub API|HTTP OK|YT Music|vs code|hi there|we can|is it ok",
        ),
        (
            "mixed",
            "Я за API|Я в Zoom|Мы в IT|ты в TG|он на YouTube|Это мой IP|мы в чате|тест на ПК|файл в PDF|Он из США",
        ),
    ];
    for (group, items) in groups {
        measure(&rules, &cfg, ru, group, items.split('|'), true);
    }
    if std::env::args().any(|v| v == "words") {
        for lang in ["ru", "en"] {
            let words = std::fs::read_to_string(format!("data/{lang}.txt")).unwrap();
            let top = words
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .take(10000);
            for start in ["wrong", "correct"] {
                measure(
                    &rules,
                    &cfg,
                    ru,
                    &format!("{lang}-words-{start}"),
                    top.clone(),
                    false,
                );
            }
        }
        let slang = std::fs::read_to_string("data/slang.txt").unwrap();
        measure(
            &rules,
            &cfg,
            ru,
            "slang-correct",
            slang.split_whitespace(),
            false,
        );
    }
    for split in std::env::args()
        .skip(1)
        .filter(|s| matches!(s.as_str(), "dev" | "test" | "audit"))
    {
        for lang in ["rus", "eng"] {
            let file = std::fs::read_to_string(format!("target/{lang}-{split}.txt")).unwrap();
            for start in ["wrong", "correct"] {
                measure(
                    &rules,
                    &cfg,
                    ru,
                    &format!("{lang}-{split}-{start}"),
                    file.lines(),
                    false,
                );
            }
        }
    }
}
fn measure<'a>(
    rules: &std::sync::Arc<Rules>,
    cfg: &Settings,
    ru: Layout,
    group: &str,
    items: impl Iterator<Item = &'a str>,
    verbose: bool,
) {
    let mut missed = vec![];
    let mut total = 0;
    let mut any_layout = 0;
    let mut input_events = 0;
    let mut durations = vec![];
    let start = std::time::Instant::now();
    let immutable = matches!(group, "keep" | "mixed");
    let wrong = !immutable && !group.ends_with("-correct");
    let goal = if group.starts_with("ru") {
        ru
    } else {
        Layout::En
    };
    for want in items {
        total += 1;
        let mut e = Engine::new(rules.clone());
        let mut layout = if !wrong {
            goal
        } else if goal == ru {
            Layout::En
        } else {
            ru
        };
        let mut buf = String::new();
        let mut switched = false;
        for c in want.chars().chain([' ']) {
            if !immutable && layout != goal {
                buf.push_str(&manual(&c.to_string(), ru, layout));
            } else {
                buf.push(c);
            }
            let trigger = if buf.ends_with([' ', '.', ',', ':', ';', '!', '?']) {
                Trigger::Boundary
            } else {
                Trigger::Input
            };
            let now = std::time::Instant::now();
            let (a, _) = e.plan(
                Snapshot {
                    before: &buf,
                    app: "fixture",
                    focus: 1,
                    layout,
                    selection: "",
                    trigger,
                },
                cfg,
                ru,
            );
            durations.push(now.elapsed().as_nanos());
            input_events += 1;
            if !a.is_empty() {
                for _ in 0..a.delete {
                    buf.pop().unwrap();
                }
                buf.push_str(&a.insert);
                if let Some(l) = a.layout {
                    layout = l;
                    switched = true;
                }
                e.applied(&a);
            }
        }
        any_layout += usize::from(switched);
        if buf.trim_end() != want || (wrong && layout != goal) {
            missed.push(format!("{} => {}", want, buf.trim_end()));
        }
    }
    let elapsed = start.elapsed();
    durations.sort_unstable();
    println!(
        "{} {}/{}; layout changed {}; p99 {:.1} µs; {:?} {}",
        group,
        total - missed.len(),
        total,
        any_layout,
        durations[input_events * 99 / 100] as f64 / 1000.,
        elapsed,
        if verbose {
            missed.join(", ")
        } else {
            String::new()
        }
    );
    if !verbose {
        std::fs::write(format!("target/{group}-misses.txt"), missed.join("\n")).unwrap();
    }
}
