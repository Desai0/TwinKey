"""Rebuild checked-in data only. Ordinary Cargo builds are offline after cargo fetch."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import re
from urllib.request import urlopen

OUT = Path(__file__).resolve().parents[1] / "data"
OUT.mkdir(exist_ok=True)
RAW = "https://raw.githubusercontent.com/"
FREQ = "hermitdave/FrequencyWords/525f9b560de45753a5ea01069454e72e9aa541c6/content/2018/"
TYPO = "crate-ci/typos/b41eb62e9a8096c9ba6636e2365d3f56018a203c/"
EYO = "e2yo/eyo-kernel/95577dfb33127956d1f5bd70d898e2af0df8cd97/"

def fetch(source):
    with urlopen(RAW + source, timeout=90) as response:
        return response.read().decode("utf-8-sig")

def save(name, data):
    (OUT / name).write_text(data, encoding="utf-8", newline="\n")
    print(name, len(data.splitlines()))

def frequency(lang):
    count = 0
    words = []
    pattern = re.compile(r"[а-яё]{2,28}" if lang == "ru" else r"[a-z]{2,28}")
    for line in fetch(FREQ + f"{lang}/{lang}_full.txt").splitlines():
        word, _, frequency = line.rpartition(" ")
        if not frequency.isdigit() or int(frequency) < 10 or not pattern.fullmatch(word):
            continue
        words.append(f"{word} {frequency}\n")
        count += 1
        if count == (210000 if lang == "ru" else 115000):
            break
    if count < 45000:
        raise ValueError(f"Incomplete {lang} download")
    save(lang + ".txt", "".join(words))

if __name__ == "__main__":
    with ThreadPoolExecutor(5) as pool:
        jobs = [pool.submit(frequency, lang) for lang in ("ru", "en")]
        for name, path in [("typos.csv", TYPO + "crates/typos-dict/assets/words.csv"),
                           ("yo.txt", EYO + "dictionary/safe.txt"),
                           ("LICENSE-typos.txt", TYPO + "LICENSE-MIT"),
                           ("LICENSE-eyo.txt", EYO + "LICENSE")]:
            jobs.append(pool.submit(lambda n, p: save(n, fetch(p)), name, path))
        for job in jobs:
            job.result()
