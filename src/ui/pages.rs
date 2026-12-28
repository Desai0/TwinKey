use super::*;
use twinkey::config::Sound;

fn audio_menu(ui: &mut Ui, label: &str, value: &mut Sound) {
    const CHOICES: [(Sound, &str); 4] = [
        (Sound::Silent, "Выключен"),
        (Sound::Click, "Щелчок"),
        (Sound::Bell, "Колокольчик"),
        (Sound::Alert, "Сигнал"),
    ];
    ui.horizontal(|ui| {
        ui.label(strong(label, 14.));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled_ui(*value != Sound::Silent, |ui| button(ui, "▶", false))
                .inner
            {
                twinkey::sound::play(*value);
            }
            ComboBox::from_id_salt(label)
                .width(134.)
                .selected_text(CHOICES[*value as usize].1)
                .show_ui(ui, |ui| {
                    for (id, name) in CHOICES {
                        if ui.selectable_value(value, id, name).changed() {
                            twinkey::sound::play(id);
                        }
                    }
                });
        });
    });
}

fn mode_box(ui: &mut Ui, id: &str, value: &mut Mode) {
    let labels = [
        (Mode::Allow, "Обычный режим"),
        (Mode::Manual, "Только вручную"),
        (Mode::Off, "Отключить"),
    ];
    ComboBox::from_id_salt(id)
        .width(144.)
        .selected_text(labels[*value as usize].1)
        .show_ui(ui, |ui| {
            for (kind, name) in labels {
                ui.selectable_value(value, kind, name);
            }
        });
}

impl App {
    pub(super) fn typing(&mut self, ui: &mut Ui, cfg: &mut Settings) {
        header(
            ui,
            "Ввод текста",
            "Настройте сочетания клавиш и поведение TwinKey при наборе.",
        );
        split(ui, (ui.available_width() - 54.) * 0.49, |left, ui| {
            group(left, "Горячие клавиши");
            option(
                left,
                Some(12),
                "Переключить язык",
                "Короткое нажатие Shift",
                &mut cfg.single,
            );
            line(left);
            option(
                left,
                Some(13),
                "Исправить или отменить",
                "Нажмите Shift дважды или используйте дополнительную клавишу",
                &mut cfg.double,
            );
            line(left);
            option(
                left,
                Some(14),
                "Переключить авторежим",
                "Нажмите оба Shift одновременно",
                &mut cfg.chord,
            );
            line(left);
            row(
                left,
                "Esc · отменить и запомнить",
                "Вернуть исходный текст и добавить исключение в словарь",
                &mut cfg.escape,
            );
            group(ui, "При наборе");
            row(
                ui,
                "До пробела",
                "Менять язык сразу, как только удалось распознать слово",
                &mut cfg.instant,
            );
            line(ui);
            row(
                ui,
                "Обучение",
                "Запоминать повторный набор и две одинаковые замены двойным Shift",
                &mut cfg.learning,
            );
            line(ui);
            row(
                ui,
                "Типографика",
                "Заменять -- на тире и парные Э на кавычки «ёлочки»",
                &mut cfg.typography,
            );
            #[cfg(target_os = "macos")]
            {
                line(ui);
                row(
                    ui,
                    "Вставка без оформления",
                    "Вместо ⌘V использовать ⌥⇧⌘V",
                    &mut cfg.plain_paste,
                );
                line(ui);
                row(
                    ui,
                    "Русская раскладка Mac",
                    "Отключите для «Русской — ПК», если установлены обе",
                    &mut cfg.mac_keys,
                );
            }
        });
        ui.add_space(6.);
        ui.label(muted(
            "Выученные слова сохраняются в словаре. Счётчики повторов сбрасываются при выходе.",
        ));
    }
    pub(super) fn words(&mut self, ui: &mut Ui, cfg: &mut Settings) {
        header(
            ui,
            "Личный словарь",
            "Ваши исключения и замены всегда имеют приоритет.",
        );
        split(ui, ui.available_width() * 0.36, |left, ui| {
            group(
                left,
                if self.editing.is_some() {
                    "Изменить правило"
                } else {
                    "Добавить правило"
                },
            );
            let width = left.available_width() - 22.;
            let first = input(left, &mut self.word, width, "Слово или фраза");
            let second = input(left, &mut self.replacement, width, "Заменить на…");
            left.add_space(3.);
            left.label(muted(
                "Оставьте второе поле пустым, чтобы не исправлять слово.",
            ));
            left.add_space(8.);
            if button(left, "Сохранить", true) || first || second {
                let key = self.word.trim().to_lowercase();
                let value = self.replacement.trim();
                if key.is_empty() || key.chars().count() > 128 || key.chars().any(char::is_control)
                {
                    self.notice = "Введите до 128 печатных знаков.".into();
                } else if self.editing.as_ref().is_some_and(|old| old != &key)
                    && (cfg.words.contains(&key) || cfg.replacements.contains_key(&key))
                {
                    self.notice = "Такое правило уже есть.".into();
                } else if value.chars().count() > 100 || value.chars().any(char::is_control) {
                    self.notice = "В замене может быть до 100 печатных знаков.".into();
                } else {
                    if let Some(old) = self.editing.take() {
                        cfg.words.remove(&old);
                        cfg.replacements.remove(&old);
                    }
                    if value.is_empty() || value == key {
                        cfg.replacements.remove(&key);
                        cfg.words.insert(key);
                    } else {
                        cfg.words.remove(&key);
                        cfg.replacements.insert(key, value.into());
                    }
                    self.word.clear();
                    self.replacement.clear();
                    self.filter.clear();
                    self.notice.clear();
                }
            }
            if self.editing.is_some() && button(left, "Отмена", false) {
                self.editing = None;
                self.word.clear();
                self.replacement.clear();
                self.notice.clear();
            }
            ui.horizontal(|ui| {
                ui.label(strong(
                    format!("Правила  ·  {}", cfg.words.len() + cfg.replacements.len()),
                    16.,
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    input(ui, &mut self.filter, 142., "Поиск по словарю");
                });
            });
            let filter = self.filter.trim().to_lowercase();
            let mut remove = None;
            let mut shown = 0;
            for (key, value) in cfg
                .words
                .iter()
                .map(|k| (k, None))
                .chain(cfg.replacements.iter().map(|(k, v)| (k, Some(v))))
            {
                if !key.contains(&filter)
                    && !value.is_some_and(|v| v.to_lowercase().contains(&filter))
                {
                    continue;
                }
                if shown > 0 {
                    line(ui);
                }
                shown += 1;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 174.);
                        ui.label(strong(key, 15.));
                        ui.label(muted(value.map_or_else(
                            || "Не исправлять".into(),
                            |v| format!("Заменять на «{v}»"),
                        )));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Убрать", false) {
                            remove = Some(key.clone());
                        }
                        if button(ui, "Править", false) {
                            self.word = key.clone();
                            self.editing = Some(key.clone());
                            self.replacement = value.cloned().unwrap_or_default();
                            self.notice.clear();
                        }
                    });
                });
            }
            if shown == 0 {
                art::empty(ui, true);
                ui.vertical_centered(|ui| {
                    if filter.is_empty() {
                        ui.label(strong("Пока нет личных правил", 16.));
                        if cfg.escape {
                            ui.label(muted(
                                "Нажмите Esc сразу после автозамены. Исключение появится здесь.",
                            ));
                        } else if cfg.learning {
                            ui.label(muted(
                                "Если TwinKey ошибся, сотрите слово и наберите его снова.",
                            ));
                            ui.label(muted("Новое исключение появится здесь."));
                        } else {
                            ui.label(muted("Добавьте первое слово слева."));
                        }
                    } else {
                        ui.label(muted("Подходящих правил нет"));
                    }
                });
                ui.add_space(14.);
            }
            if let Some(key) = remove {
                if self.editing.as_ref() == Some(&key) {
                    self.editing = None;
                    self.word.clear();
                    self.replacement.clear();
                }
                cfg.words.remove(&key);
                cfg.replacements.remove(&key);
            }
        });
    }

    pub(super) fn programs(&mut self, ui: &mut Ui, cfg: &mut Settings) {
        header(
            ui,
            "Программы",
            "Для каждого приложения можно выбрать свой режим исправлений.",
        );
        split(ui, ui.available_width() * 0.36, |left, ui| {
            group(left, "Добавить программу");
            let hint = if cfg!(windows) {
                "Имя .exe или полный путь"
            } else {
                "Идентификатор приложения"
            };
            let submit = input(left, &mut self.program, left.available_width() - 22., hint);
            left.horizontal(|ui| {
                if button(ui, "Обзор…", false) {
                    #[cfg(windows)]
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Программы", &["exe"])
                        .pick_file()
                    {
                        self.program = path.display().to_string();
                    }
                    #[cfg(target_os = "macos")]
                    if let Some(path) = rfd::FileDialog::new()
                        .set_directory("/Applications")
                        .add_filter("Программы", &["app"])
                        .pick_file()
                    {
                        if let Some(id) = plist::Value::from_file(path.join("Contents/Info.plist"))
                            .ok()
                            .and_then(|v| {
                                v.as_dictionary()?
                                    .get("CFBundleIdentifier")?
                                    .as_string()
                                    .map(str::to_owned)
                            })
                        {
                            self.program = id;
                        } else {
                            self.notice = "Не удалось прочитать идентификатор приложения.".into();
                        }
                    }
                }
                mode_box(ui, "new-mode", &mut self.mode);
            });
            left.add_space(3.);
            left.label(muted(match self.mode {
                Mode::Manual => "Работают только горячие клавиши.",
                Mode::Allow => "Общие настройки действуют и в играх, и в редакторах кода.",
                Mode::Off => "Горячие клавиши и автопереключение отключены.",
            }));
            left.add_space(8.);
            if button(left, "Добавить", true) || submit {
                let app = config::normalize_app(&self.program);
                if app.is_empty() {
                    self.notice = "Выберите программу или введите имя.".into();
                } else {
                    cfg.apps.insert(app, self.mode);
                    self.program.clear();
                    self.notice.clear();
                }
            }
            row(
                ui,
                "Ручной режим для игр и IDE",
                "Только горячие клавиши в известных редакторах кода и играх из Games и SteamApps",
                &mut cfg.skip_games,
            );
            ui.add_space(6.);
            for name in cfg.apps.keys().cloned().collect::<Vec<_>>() {
                line(ui);
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 245.;
                    ui.allocate_ui_with_layout(
                        vec2(width, 38.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(width);
                            ui.add(
                                Label::new(strong(name.rsplit('/').next().unwrap_or(&name), 14.))
                                    .truncate(),
                            )
                            .on_hover_text(&name);
                        },
                    );
                    mode_box(ui, &name, cfg.apps.get_mut(&name).unwrap());
                    if button(ui, "Убрать", false) {
                        cfg.apps.remove(&name);
                    }
                });
            }
            ui.add_space(9.);
            if cfg.apps.is_empty() {
                art::empty(ui, false);
                ui.vertical_centered(|ui| {
                    ui.label(strong("Индивидуальных правил пока нет", 16.));
                    ui.label(muted("Выберите программу и задайте для неё режим работы."));
                });
            }
        });
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, cfg: &mut Settings) {
        header(
            ui,
            "Система",
            concat!("TwinKey   /   ", env!("CARGO_PKG_VERSION")),
        );
        split(ui, (ui.available_width() - 54.) * 0.51, |left, ui| {
            row(
                left,
                "Запускать при входе",
                "Открывать TwinKey в фоне с последними настройками",
                &mut cfg.startup,
            );
            line(left);
            row(
                left,
                "Меньше движения",
                "Отключить анимацию клавиш и переходы",
                &mut cfg.reduce_motion,
            );
            left.add_space(10.);
            group(left, "Звуки");
            audio_menu(left, "Раскладка", &mut cfg.switch_sound);
            audio_menu(left, "Исправление", &mut cfg.typo_sound);
            group(ui, "Обновления TwinKey");
            row(
                ui,
                "Обновлять автоматически",
                "Стабильные версии с GitHub раз в день. Изменения вступят в силу после перезапуска.",
                &mut cfg.app_updates,
            );
            if cfg.app_updates
                && !cfg!(debug_assertions)
                && self.next_check.is_some()
                && self.release.is_none()
                && button(ui, "Проверить версию", false)
            {
                self.next_check = Some(std::time::Instant::now());
                ui.ctx().request_repaint();
            }
            if !self.release_status.is_empty() {
                ui.label(muted(&self.release_status));
            }
            ui.hyperlink_to(
                "Релизы на GitHub",
                "https://github.com/Desai0/TwinKey/releases",
            );
            ui.add_space(12.);
            group(ui, "Языковые правила");
            row(
                ui,
                "Обновлять раз в неделю",
                "Загружать словари опечаток и буквы «ё» с GitHub",
                &mut cfg.updates,
            );
            line(ui);
            let (typos, yo) = self.rules.lengths();
            ui.label(strong(
                if self.rules.checked == 0 {
                    "Встроенные словари".into()
                } else {
                    format!("Дней с обновления — {}", self.rules.age_days())
                },
                14.,
            ));
            ui.label(muted(format!("Опечаток — {typos}. Форм с «ё» — {yo}.")));
            if self.update_result.is_none() && button(ui, "Обновить сейчас", false) {
                self.fetch(ui.ctx());
            }
            if !self.update_message.is_empty() {
                ui.label(muted(&self.update_message));
            }
            ui.add_space(6.);
            ui.label(muted("Текст обрабатывается на устройстве. Введённые слова и личные правила не отправляются."));
            left.add_space(12.);
            #[cfg(target_os = "macos")]
            {
                let status = self.rt.status().editor_status;
                left.label(strong("Диагностика ввода", 14.));
                left.label(muted(if status.is_empty() {
                    "Ожидание ввода"
                } else {
                    status
                }));
            }
            if button(left, "Выйти из TwinKey", false) {
                self.exiting = true;
            }
            ui.collapsing("Источники и лицензии", |ui| {
                ui.hyperlink_to(
                    "FrequencyWords · OpenSubtitles 2018 · CC BY-SA 4.0",
                    "https://github.com/hermitdave/FrequencyWords",
                );
                ui.hyperlink_to("Tatoeba · CC BY 2.0 FR", "https://tatoeba.org/en/downloads");
                ui.hyperlink_to("typos · MIT", "https://github.com/crate-ci/typos");
                ui.hyperlink_to("eyo-kernel · MIT", "https://github.com/e2yo/eyo-kernel");
                ui.hyperlink_to(
                    "Onest · SIL Open Font License 1.1",
                    "https://github.com/googlefonts/onest",
                );
                ui.collapsing("Лицензия шрифта", |ui| {
                    ui.label(muted(include_str!("../../assets/OFL-Onest.txt")));
                });
                ui.label(muted(self.dir.display().to_string()));
            });
        });
    }
}
