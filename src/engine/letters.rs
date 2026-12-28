// Index 0 is the beginning/end of a word. Inputs use lowercase and ё → е.
pub const STRIDE: usize = 33;
pub const HISTORY: usize = STRIDE * STRIDE;
pub fn letter(c: char) -> Option<usize> {
    match c {
        'a'..='z' => Some(c as usize - 'a' as usize + 1),
        'а'..='я' => Some(c as usize - 'а' as usize + 1),
        _ => None,
    }
}
