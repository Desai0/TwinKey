use super::layout::cyr;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{io, path::Path};

const ONE_WEEK: u64 = 7 * 24 * 60 * 60;
const MAX_FILE: u64 = 6 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Download {
    checked: u64,
    typos: String,
    yo: String,
}

pub struct Rules {
    pub(super) typos: HashMap<String, String>,
    yo: HashMap<String, String>,
    pub(super) slang: HashSet<&'static str>,
    pub checked: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Rules {
    pub fn bundled() -> Arc<Self> {
        static BUNDLE: LazyLock<Arc<Rules>> = LazyLock::new(|| {
            Arc::new(
                Rules::parse(
                    include_str!("../../data/typos.csv"),
                    include_str!("../../data/yo.txt"),
                    0,
                )
                .expect("Bundled dictionaries"),
            )
        });
        BUNDLE.clone()
    }

    pub fn load(dir: &Path) -> Arc<Self> {
        let read = || {
            let path = dir.join("rules.json");
            if path.metadata().ok()?.len() > MAX_FILE * 3 {
                return None;
            }
            let pack: Download = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            Self::parse(&pack.typos, &pack.yo, pack.checked)
                .ok()
                .map(Arc::new)
        };
        read().unwrap_or_else(Self::bundled)
    }

    pub fn due(&self) -> bool {
        now().saturating_sub(self.checked) >= ONE_WEEK
    }
    pub fn age_days(&self) -> u64 {
        now().saturating_sub(self.checked) / 86_400
    }
    pub fn lengths(&self) -> (usize, usize) {
        (self.typos.len(), self.yo.len())
    }

    pub fn refresh(dir: &Path) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let agent = ureq::config::Config::builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .new_agent();
        let get = |url: &str| {
            agent
                .get(url)
                .call()?
                .body_mut()
                .with_config()
                .limit(MAX_FILE)
                .read_to_string()
        };
        // No app data, typed words, settings, or identifiers are sent.
        let pack = Download {
            typos: get(
                "https://raw.githubusercontent.com/crate-ci/typos/master/crates/typos-dict/assets/words.csv",
            )?,
            yo: get(
                "https://raw.githubusercontent.com/e2yo/eyo-kernel/master/dictionary/safe.txt",
            )?,
            checked: now(),
        };
        let res = Self::parse(&pack.typos, &pack.yo, pack.checked)?;
        crate::config::atomic_write(&dir.join("rules.json"), &serde_json::to_vec(&pack)?)?;
        Ok(Arc::new(res))
    }

    fn parse(typos: &str, yo: &str, checked: u64) -> io::Result<Self> {
        let mut en = HashMap::with_capacity(90_000);
        let mut russian = HashMap::with_capacity(90_000);
        let valid = |word: &str| {
            (3..=32).contains(&word.len()) && word.bytes().all(|c| c.is_ascii_lowercase())
        };
        for line in typos.lines().take(180_000) {
            if let Some((old, new)) = line.split_once(',')
                && valid(old)
                && valid(new)
                && close(old, new, 3)
            {
                en.insert(old.to_owned(), new.to_owned());
            }
        }
        for line in yo.lines().take(30_000) {
            if line.len() > 512 {
                continue;
            }
            let line = line.split('#').next().unwrap_or("").trim();
            let (base, endings) = line
                .strip_suffix(')')
                .and_then(|v| v.split_once('('))
                .unwrap_or((line, ""));
            let only_lower = base.starts_with('_');
            let base = base.trim_start_matches('_');
            if base.len() > 80 {
                continue;
            }
            for suffix in endings.split('|').take(50) {
                let w = format!("{base}{suffix}");
                if !w.contains(['ё', 'Ё']) || !w.chars().all(cyr) || w.len() > 88 {
                    continue;
                }
                let key = w.replace('ё', "е").replace('Ё', "Е");
                if !only_lower && w.starts_with(char::is_lowercase) {
                    russian.insert(title(&key), title(&w));
                }
                russian.insert(key, w);
                if russian.len() > 360_000 {
                    return Err(io::Error::other("Словарь ё слишком велик"));
                }
            }
        }
        if en.len() < 40_000 || russian.len() < 60_000 {
            return Err(io::Error::other("Получен неполный словарь"));
        }
        for line in include_str!("../../data/corrections.txt").lines() {
            if let Some((old, new)) = line.split_once(' ') {
                en.insert(old.to_owned(), new.to_owned());
            }
        }
        Ok(Self {
            typos: en,
            yo: russian,
            checked,
            slang: include_str!("../../data/slang.txt")
                .split_whitespace()
                .collect(),
        })
    }

    pub(super) fn restore_yo(&self, word: &str) -> String {
        if let Some(w) = self.yo.get(word) {
            return w.clone();
        }
        if word.chars().all(char::is_uppercase)
            && let Some(w) = self.yo.get(&word.to_lowercase())
        {
            return w.to_uppercase();
        }
        word.to_owned()
    }
}

pub(super) fn title(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// Bounded Levenshtein check on the ASCII feed. Disallow unrelated substitutions.
fn close(a: &str, b: &str, limit: usize) -> bool {
    if a.len().abs_diff(b.len()) > limit {
        return false;
    }
    let mut line = [0; 33];
    for (i, c) in line.iter_mut().enumerate() {
        *c = i;
    }
    for (i, x) in a.bytes().enumerate() {
        let mut diag = line[0];
        line[0] = i + 1;
        for (j, y) in b.bytes().enumerate() {
            let n = (line[j] + 1)
                .min(line[j + 1] + 1)
                .min(diag + usize::from(x != y));
            diag = line[j + 1];
            line[j + 1] = n;
        }
    }
    line[b.len()] <= limit
}
