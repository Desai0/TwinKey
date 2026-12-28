use super::*;

fn snapshot(before: &str, layout: Layout, trigger: Trigger) -> Snapshot<'_> {
    Snapshot {
        before,
        layout,
        trigger,
        app: "sample",
        focus: 1,
        selection: "",
    }
}

#[test]
fn pending_short_words_switch_once_and_undo_as_one_edit() {
    let rules = Rules::bundled();
    for ru in [Layout::Ru, Layout::RuMac] {
        for instant in [true, false] {
            let mut engine = Engine::new(rules.clone());
            let cfg = Settings {
                instant,
                mac_keys: ru == Layout::RuMac,
                ..Default::default()
            };
            for phrase in ["Я тут", "я тут", "Я там", "I am"] {
                let english = phrase.is_ascii();
                let (from, to) = if english {
                    (ru, Layout::En)
                } else {
                    (Layout::En, ru)
                };
                let typed = manual(phrase, ru, to);
                let mut before = String::from("🍀 ");
                let mut applied = false;
                for c in typed.chars().chain([' ']) {
                    before.push(c);
                    let event = if c == ' ' {
                        Trigger::Boundary
                    } else {
                        Trigger::Input
                    };
                    let (action, _) = engine.plan(snapshot(&before, from, event), &cfg, ru);
                    if action.is_empty() {
                        continue;
                    }
                    assert_eq!(action.change, Change::Auto);
                    assert_eq!(action.layout, Some(to));
                    assert_eq!(
                        event,
                        if instant && !english {
                            Trigger::Input
                        } else {
                            Trigger::Boundary
                        }
                    );
                    assert_eq!(
                        action.delete,
                        typed.chars().count() + usize::from(!instant || english)
                    );
                    engine.applied(&action);
                    applied = true;
                    let corrected = format!("🍀 {} ", action.insert.trim_end());
                    assert!(
                        engine
                            .plan(snapshot(&corrected, to, Trigger::Boundary), &cfg, ru)
                            .0
                            .is_empty()
                    );
                    let (undo, _) =
                        engine.plan(snapshot(&corrected, to, Trigger::Convert), &cfg, ru);
                    assert_eq!(undo.change, Change::Undo);
                    assert_eq!(undo.layout, Some(from));
                    assert_eq!(undo.insert, format!("{typed} "));
                    assert_eq!(undo.delete, phrase.chars().count() + 1);
                    engine.applied(&undo);
                    assert!(
                        engine
                            .plan(
                                snapshot(&format!("{typed} "), from, Trigger::Boundary),
                                &cfg,
                                ru
                            )
                            .0
                            .is_empty()
                    );
                    engine.reset();
                    break;
                }
                assert!(applied);
                assert_eq!(engine.preview(&typed, &cfg), phrase);
                assert_eq!(before.trim_start_matches("🍀 ").trim_end(), typed);
                assert_eq!(before.ends_with(' '), !instant || english);
            }
        }
    }
}

#[test]
fn late_boundary_recovers_the_pending_phrase_without_touching_its_prefix() {
    let mut engine = Engine::new(Rules::bundled());
    let cfg = Settings::default();
    for phrase in ["Я тут написал", "Ты тут был", "Я тут!"] {
        let (first, last) = phrase.rsplit_once(' ').unwrap();
        for typed in [
            manual(phrase, Layout::Ru, Layout::Ru),
            format!("{} {last}", manual(first, Layout::Ru, Layout::Ru)),
        ] {
            if typed.split_whitespace().count() == 2 && typed.chars().any(layout::cyr) {
                continue;
            }
            let before = format!("💬  {typed} ");
            let (action, _) = engine.plan(
                snapshot(&before, Layout::En, Trigger::Boundary),
                &cfg,
                Layout::Ru,
            );
            assert_eq!(action.delete, typed.chars().count() + 1);
            assert_eq!(action.insert, format!("{phrase} "));
            assert_eq!(action.layout, Some(Layout::Ru));
        }
    }
}

#[test]
fn ambiguous_letters_respect_boundaries_and_personal_rules() {
    let mut engine = Engine::new(Rules::bundled());
    let mut cfg = Settings::default();
    for typed in [
        "Z ",
        "vs ",
        "yt ",
        "VS Code ",
        "LF ",
        "B C ",
        "Ctrl Z ",
        "Gen Z ",
        "Z never ",
        "Z NEN ",
        "Z https://nen ",
        "Z nen42 ",
    ] {
        assert!(
            engine
                .plan(
                    snapshot(typed, Layout::En, Trigger::Boundary),
                    &cfg,
                    Layout::Ru
                )
                .0
                .is_empty(),
            "{typed}"
        );
    }
    // An unambiguous three-letter word can now switch by itself. A tab
    // or newline must still isolate the preceding token from that edit.
    for separator in ["\t", "\n", "  "] {
        let typed = manual("тут ", Layout::Ru, Layout::Ru);
        let before = format!("Z{separator}{typed}");
        let (action, _) = engine.plan(
            snapshot(&before, Layout::En, Trigger::Boundary),
            &cfg,
            Layout::Ru,
        );
        assert_eq!(action.delete, typed.chars().count());
        assert_eq!(action.layout, Some(Layout::Ru));
    }
    let typed = manual("Я тут ", Layout::Ru, Layout::Ru);
    let key = typed.split_whitespace().next_back().unwrap().to_lowercase();
    cfg.words.insert(key.clone());
    assert!(
        engine
            .plan(
                snapshot(&typed, Layout::En, Trigger::Boundary),
                &cfg,
                Layout::Ru
            )
            .0
            .is_empty()
    );
    cfg.words.clear();
    cfg.replacements.insert(key.clone(), "расшифровка".into());
    let (a, _) = engine.plan(
        snapshot(&typed, Layout::En, Trigger::Boundary),
        &cfg,
        Layout::Ru,
    );
    assert_eq!(a.delete, key.chars().count() + 1);
}
#[test]
fn undo_excludes_rejected_span_but_allows_next_correction() {
    let cfg = Settings::default();
    let mut engine = Engine::new(Rules::bundled());
    for (from, to, first, next) in [
        (Layout::En, Layout::Ru, "Я тут", "написал"),
        (Layout::Ru, Layout::En, "I am", "ready"),
    ] {
        let original = manual(first, Layout::Ru, to);
        let before = format!("{original} ");
        let (replace, _) =
            engine.plan(snapshot(&before, from, Trigger::Boundary), &cfg, Layout::Ru);
        assert_eq!(replace.layout, Some(to));
        engine.applied(&replace);
        let (undo, _) = engine.plan(
            snapshot(&replace.insert, to, Trigger::Convert),
            &cfg,
            Layout::Ru,
        );
        assert_eq!(undo.change, Change::Undo);
        engine.applied(&undo);
        let following = manual(next, Layout::Ru, to);
        let combined = format!("{}{following} ", undo.insert);
        let (action, _) = engine.plan(
            snapshot(&combined, from, Trigger::Boundary),
            &cfg,
            Layout::Ru,
        );
        assert_eq!(action.layout, Some(to));
        assert_eq!(action.delete, following.chars().count() + 1);
        engine.reset();
    }
}

#[test]
fn letter_keys_that_look_like_punctuation_do_not_end_a_known_prefix() {
    let cfg = Settings::default();
    for ru in [Layout::Ru, Layout::RuMac] {
        let mut engine = Engine::new(Rules::bundled());
        for actual in ["тебе", "можно", "уже", "собрал", "обязательно", "каждый"]
        {
            let raw = manual(actual, ru, ru);
            for (at, ch) in raw
                .char_indices()
                .filter(|(_, ch)| matches!(ch, ',' | ';' | '.' | ':'))
            {
                let before = &raw[..at + ch.len_utf8()];
                assert!(
                    engine
                        .plan(snapshot(before, Layout::En, Trigger::Boundary), &cfg, ru)
                        .0
                        .is_empty()
                );
            }
            let (action, _) = engine.plan(
                snapshot(&format!("{raw} "), Layout::En, Trigger::Boundary),
                &cfg,
                ru,
            );
            assert_eq!(action.layout, Some(ru));
            assert_eq!(action.insert.trim_end(), actual);
        }
    }
}

#[test]
fn context_respects_nonprose_and_explicit_rules_in_both_directions() {
    let mut engine = Engine::new(Rules::bundled());
    let mut cfg = Settings::default();
    for (layout, phrase) in [(Layout::En, "I am"), (Layout::Ru, "Мы дома")] {
        let from = if layout == Layout::En {
            Layout::Ru
        } else {
            Layout::En
        };
        let raw = manual(phrase, Layout::Ru, layout);
        let first = raw.split_whitespace().next().unwrap();
        let key = first.to_lowercase();
        cfg.words.insert(key.clone());
        let (action, _) = engine.plan(
            snapshot(&format!("{raw} "), from, Trigger::Boundary),
            &cfg,
            Layout::Ru,
        );
        assert!(action.delete <= raw.chars().count() - first.chars().count());
        cfg.words.remove(&key);
    }
    for raw in [
        "https://ghbdtn.com",
        "me@ghbdtn.ru",
        "name_ghbdtn",
        "v2.ghbdtn",
        "Ctrl Z",
        "git pull",
        "VS Code",
        "Я в Zoom",
        "проект на GitHub",
    ] {
        assert!(
            engine
                .plan(
                    snapshot(&format!("{raw} "), Layout::En, Trigger::Boundary),
                    &cfg,
                    Layout::Ru
                )
                .0
                .is_empty()
        );
    }
}
#[test]
fn short_words_can_switch_before_the_second_word_and_ambiguous_pairs_can_wait() {
    let cfg = Settings::default();
    let mut engine = Engine::new(Rules::bundled());
    for (from, to, phrase) in [
        (Layout::En, Layout::Ru, "Ты тут"),
        (Layout::Ru, Layout::En, "We can"),
        (Layout::En, Layout::Ru, "мы дома"),
        (Layout::Ru, Layout::En, "of course"),
    ] {
        let mut layout = from;
        let mut text = String::new();
        for part in phrase.split_whitespace() {
            if layout == to {
                text.push_str(part);
            } else {
                text.push_str(&manual(part, Layout::Ru, layout));
            }
            text.push(' ');
            let (action, _) =
                engine.plan(snapshot(&text, layout, Trigger::Boundary), &cfg, Layout::Ru);
            if let Some(new) = action.layout {
                for _ in 0..action.delete {
                    text.pop().unwrap();
                }
                text.push_str(&action.insert);
                engine.applied(&action);
                layout = new;
            }
        }
        assert_eq!(layout, to);
        assert_eq!(text.trim_end(), phrase);
        engine.reset();
    }
}

#[test]
fn character_backoff_waits_for_a_boundary_and_honors_exceptions() {
    let mut cfg = Settings::default();
    let mut engine = Engine::new(Rules::bundled());
    let raw = manual("пофиксил", Layout::Ru, Layout::Ru);
    let snap = |trigger| snapshot(&raw, Layout::En, trigger);
    assert!(
        engine
            .plan(snap(Trigger::Input), &cfg, Layout::Ru)
            .0
            .is_empty()
    );
    assert_eq!(
        engine
            .plan(snap(Trigger::Boundary), &cfg, Layout::Ru)
            .0
            .layout,
        Some(Layout::Ru)
    );
    cfg.words.insert(raw.clone());
    assert!(
        engine
            .plan(snap(Trigger::Boundary), &cfg, Layout::Ru)
            .0
            .is_empty()
    );
}

#[test]
fn rejection_commits_only_after_editor_success_and_survives_restart() {
    use crate::{config, runtime::Runtime};
    let rules = Rules::bundled();
    for (raw, layout) in [
        ("ghbdtn", Layout::En),
        ("ВОт", Layout::Ru),
        ("Z nen", Layout::En),
        ("--", Layout::Ru),
        ("опечтака", Layout::Ru),
        ("аюграм", Layout::RuMac),
    ] {
        let mut cfg = Settings {
            enabled: true,
            typography: true,
            learning: false,
            double: false,
            ..Default::default()
        };
        if raw == "аюграм" {
            cfg.replacements.insert(raw.into(), "а юграм".into());
        }
        let rt = Runtime::new(cfg, rules.clone(), || {});
        let input = format!("{raw} ");
        let edit = rt.plan(snapshot(&input, layout, Trigger::Boundary));
        assert!(!edit.is_empty(), "{raw}");
        rt.applied(&edit);
        let after = snapshot(&edit.insert, edit.layout.unwrap_or(layout), Trigger::Reject);
        assert!(rt.plan(Snapshot { focus: 99, ..after }).is_empty());
        assert!(
            rt.plan(Snapshot {
                before: "other ",
                ..after
            })
            .is_empty()
        );
        let elsewhere = format!("other {}", edit.insert);
        assert!(
            rt.plan(Snapshot {
                before: &elsewhere,
                ..after
            })
            .is_empty()
        );
        let rollback = rt.plan(after);
        assert_eq!(rollback.change, Change::Reject);
        assert_eq!(rollback.layout, Some(layout));
        assert_eq!(rollback.insert, input);
        assert_eq!(rollback.delete, edit.insert.chars().count());
        assert_eq!(rt.settings().1, 0);
        rt.applied(&rollback);
        assert!(rt.plan(after).is_empty());
        let (cfg, revision) = rt.settings();
        assert_eq!(revision, 1);
        assert_eq!(cfg.words.len(), 1);
        assert!(cfg.replacements.is_empty());
        let tmp = tempfile::tempdir().unwrap();
        config::save(tmp.path(), &cfg).unwrap();
        let mut loaded = config::read_settings(tmp.path()).unwrap();
        let mut fresh = Engine::new(rules.clone());
        let mut ongoing = String::new();
        for c in input.chars() {
            ongoing.push(c);
            let event = if c == ' ' {
                Trigger::Boundary
            } else {
                Trigger::Input
            };
            assert!(
                fresh
                    .plan(snapshot(&ongoing, layout, event), &loaded, Layout::Ru)
                    .0
                    .is_empty(),
                "{ongoing}"
            );
        }
        loaded.words.clear();
        if raw != "аюграм" {
            assert!(
                !fresh
                    .plan(
                        snapshot(&input, layout, Trigger::Boundary),
                        &loaded,
                        Layout::Ru
                    )
                    .0
                    .is_empty()
            );
        }
    }
}

#[test]
fn retyping_a_partially_erased_replacement_is_local_and_does_not_switch() {
    use crate::runtime::Runtime;
    for (source, expanded, remaining) in [
        ("аюграм", "а юграм", "а"),
        ("привет", "привееет", "прив"),
        ("telegram", "телеграм", ""),
    ] {
        let mut cfg = Settings {
            enabled: true,
            ..Default::default()
        };
        cfg.replacements.insert(source.into(), expanded.into());
        let rt = Runtime::new(cfg, Rules::bundled(), || {});
        let layout = layout::direction(source, Layout::Ru);
        let input = format!("пишу {source} ");
        let change = rt.plan(snapshot(&input, layout, Trigger::Boundary));
        assert!(!change.is_empty());
        rt.applied(&change);
        let mut text = format!("пишу {remaining}");
        assert!(rt.plan(snapshot(&text, layout, Trigger::Erase)).is_empty());
        for c in source.strip_prefix(remaining).unwrap().chars().chain([' ']) {
            text.push(c);
            assert!(
                rt.plan(snapshot(
                    &text,
                    layout,
                    if c == ' ' {
                        Trigger::Boundary
                    } else {
                        Trigger::Input
                    }
                ))
                .is_empty()
            );
        }
        let (learned, _) = rt.settings();
        assert!(learned.words.contains(source));
        assert!(learned.replacements.is_empty());
    }
}
