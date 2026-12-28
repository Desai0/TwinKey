"""Rebuild local word n-gram counts from Tatoeba; never reads an app profile.

Usage: rtk proxy python tools/context.py
Cached detailed exports and held-out examples are local build inputs only.
"""
import bz2
from collections import Counter
import hashlib
from pathlib import Path
import re
from urllib.request import urlretrieve

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / "target"
DATA = ROOT / "data"
BITS = 20
MASK = (1 << BITS) - 1


def corpus(lang):
    filename = lang + "_sentences_detailed.tsv.bz2"
    path = CACHE / filename
    if not path.exists():
        url = f"https://downloads.tatoeba.org/exports/per_language/{lang}/{filename}"
        urlretrieve(url, path)
    return path


def collect(lang):
    path = corpus(lang)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    letters = "а-яёА-ЯЁ" if lang == "rus" else "A-Za-z"
    tokenize = re.compile(f"[{letters}]+")
    simple = re.compile(f"[{letters}]+(?: [{letters}]+)+[.?!]?")
    vocab = {"^": 1}
    counts = Counter()
    held = [{}, {}]
    users = set()
    rows = 0
    with bz2.open(path, "rt", encoding="utf-8") as src:
        for record in src:
            _, _, text, user, *_ = record.split("\t")
            words = tokenize.findall(text.lower().replace("ё", "е"))
            if not words:
                continue
            # Group duplicates and case/punctuation variants into the same split.
            h = hashlib.blake2b(" ".join(words).encode(), digest_size=8).digest()
            bucket = int.from_bytes(h, "little") % 20
            if bucket < 2:
                if (2 <= len(words) <= 6 and min(map(len, words)) <= 3
                        and simple.fullmatch(text)):
                    held[bucket][h] = text.rstrip(".?!")
                continue
            if user and user != r"\N":
                users.add(user)
            rows += 1
            prev, pair = 1, 0
            counts[1] += 1
            for w in words:
                current = vocab.setdefault(w, len(vocab)+1)
                counts[current] += 1
                counts[(prev << BITS) | current] += 1
                if pair:
                    counts[(pair << BITS) | current] += 1
                pair, prev = (prev << BITS) | current, current
    assert len(vocab) <= MASK and rows > 300_000
    for fold, sample in zip(("dev", "test"), held):
        assert len(sample) >= 2000
        (CACHE / f"{lang}-{fold}.txt").write_text(
            "".join(sample[h] + "\n" for h in sorted(sample)[:2000]),
            encoding="utf-8", newline="\n")
    # Reserve a separate audit shard, disjoint from both previous samples.
    assert len(held[1]) >= 4000
    (CACHE / f"{lang}-audit.txt").write_text(
        "".join(held[1][h] + "\n" for h in sorted(held[1])[2000:4000]),
        encoding="utf-8", newline="\n")
    labels = [""] + list(vocab)
    model = {}
    for key, n in counts.items():
        order = (key.bit_length()+BITS-1)//BITS
        if n < (0, 3, 3, 5)[order]:
            continue
        parts = []
        while key:
            parts.append(labels[key & MASK])
            key >>= BITS
        model[" ".join(reversed(parts))] = n
    print(lang, digest, rows, Counter(k.count(" ")+1 for k in model))
    with (DATA / f"{lang}.ngrams").open("w", encoding="utf-8", newline="\n") as out:
        for k in sorted(model):
            out.write(f"{k}\t{model[k]}\n")
    return f"{lang}: {rows} training sentences, SHA-256 of {path.name}: {digest}\n", users


if __name__ == "__main__":
    CACHE.mkdir(exist_ok=True)
    stats, contributors = [], set()
    for lang in ("rus", "eng"):
        descriptor, users = collect(lang)
        stats.append(descriptor)
        contributors.update(users)
    (DATA / "TATOEBA.txt").write_text(
        "Tatoeba contributors — English and Russian detailed sentence exports\n"
        "https://tatoeba.org/en/downloads\n"
        "CC BY 2.0 FR https://creativecommons.org/licenses/by/2.0/fr/\n"
        "Changes: normalized words, held out 10% by text hash, counted frequent "
        "1-3 word sequences. Only aggregate counts are distributed.\n"
        + "".join(stats) + "\nContributors listed in the exports (including anonymous contributions):\n"
        + ", ".join(sorted(contributors)) + "\n", encoding="utf-8", newline="\n")
