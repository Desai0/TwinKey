use std::{collections::BTreeMap, env, fs, path::PathBuf};
#[path = "assets/icon.rs"]
mod icon;

#[path = "src/engine/letters.rs"]
mod letters;

// Smooth character trigrams over dictionary *types* so rare inflections
// count too. Quantize negative log likelihood to eighths of a bit.
fn letter_costs(words: &BTreeMap<String, u64>, alphabet: usize) -> Vec<u8> {
    use letters::{HISTORY, STRIDE, letter};
    let mut counts = vec![0usize; HISTORY * STRIDE];
    for key in words.keys() {
        let mut state = 0;
        for symbol in key.chars().map(|c| letter(c).unwrap()).chain([0]) {
            counts[state * STRIDE + symbol] += 1;
            state = (state * STRIDE + symbol) % HISTORY;
        }
    }
    let mut table = Vec::with_capacity(counts.len());
    for row in counts.chunks_exact(STRIDE) {
        let total = row.iter().sum::<usize>() as f64 + (alphabet + 1) as f64 * 0.25;
        for &n in row {
            table.push((8. * (total / (n as f64 + 0.25)).log2()).round() as u8);
        }
    }
    table
}

fn main() {
    let dest = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=assets/icon.rs");
    icon::generate(&dest);
    println!("cargo:rerun-if-changed=src/engine/letters.rs");
    for language in ["ru", "en"] {
        let name = format!("data/{language}.txt");
        println!("cargo:rerun-if-changed={name}");
        let raw = fs::read_to_string(name).unwrap();
        let mut words = BTreeMap::<String, u64>::new();
        for line in raw.lines() {
            let (word, n) = line.split_once(' ').unwrap();
            *words.entry(word.replace('ё', "е")).or_default() += n.parse::<u64>().unwrap();
        }
        let costs = letter_costs(&words, if language == "ru" { 32 } else { 26 });
        fs::write(dest.join(format!("{language}.costs")), costs).unwrap();
        let file = fs::File::create(dest.join(format!("{language}.fst"))).unwrap();
        let mut builder = fst::MapBuilder::new(std::io::BufWriter::new(file)).unwrap();
        builder.insert("", words.values().sum()).unwrap();
        builder.extend_iter(words).unwrap();
        builder.finish().unwrap();
    }
    for language in ["rus", "eng"] {
        let name = format!("data/{language}.ngrams");
        println!("cargo:rerun-if-changed={name}");
        let raw = fs::read_to_string(name).unwrap();
        let rows = raw.lines().map(|line| {
            let (key, value) = line.split_once('\t').unwrap();
            (key, value.parse::<u64>().unwrap())
        });
        let total = rows
            .clone()
            .filter(|(k, _)| *k != "^" && !k.contains(' '))
            .map(|(_, n)| n)
            .sum();
        let file = fs::File::create(dest.join(format!("{language}.fst"))).unwrap();
        let mut builder = fst::MapBuilder::new(std::io::BufWriter::new(file)).unwrap();
        builder.insert("", total).unwrap();
        builder.extend_iter(rows).unwrap();
        builder.finish().unwrap();
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "TwinKey")
            .set("FileDescription", "TwinKey");
        res.set_icon(dest.join("twinkey.ico").to_str().unwrap());
        res.compile().expect("Windows SDK resource compiler");
    }
}
