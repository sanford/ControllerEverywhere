//! Words that go on from what's typed so far, commonest first.

use std::collections::HashSet;
use std::sync::OnceLock;

/// Made by scripts/make-words.py.
const LIST: &str = include_str!("words.txt");

struct Words {
    /// Each as it's written, small, and small without its apostrophe.
    all: Vec<(&'static str, String, String)>,
    known: HashSet<String>,
}

fn words() -> &'static Words {
    static WORDS: OnceLock<Words> = OnceLock::new();
    WORDS.get_or_init(|| {
        let all: Vec<_> = LIST.lines().map(|w| (w, w.to_lowercase(), w.to_lowercase().replace('\'', ""))).collect();
        Words { known: all.iter().map(|w| w.1.clone()).collect(), all }
    })
}

/// One letter wrong, missing or extra, or two the wrong way round.
fn one_slip(a: &[u8], b: &[u8]) -> bool {
    let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    match a.len() as isize - b.len() as isize {
        0 => !a.is_empty() && (a[1..] == b[1..] || (a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])),
        1 => a[1..] == *b,
        -1 => *a == b[1..],
        _ => false,
    }
}

/// With the capitals of what's typed.
fn like(typed: &str, word: &str) -> String {
    let mut first = typed.chars().filter(|c| c.is_ascii_alphabetic());
    if !first.next().is_some_and(|c| c.is_ascii_uppercase()) {
        return word.into();
    }
    let rest: Vec<char> = first.collect();
    if !rest.is_empty() && rest.iter().all(|c| c.is_ascii_uppercase()) {
        return word.to_uppercase();
    }
    word[..1].to_uppercase() + &word[1..]
}

/// Up to `most` of them. What's typed isn't one, since that's always offered.
pub fn suggest(typed: &str, most: usize) -> Vec<String> {
    let small = typed.to_lowercase();
    if small.is_empty() {
        return Vec::new();
    }
    let words = words();
    // Only a word nobody knows can be a slip, and a short one could be anything.
    let slips = small.len() >= 3 && !words.known.contains(&small);
    let mut found: Vec<(usize, String)> = Vec::new();
    for (i, (word, lower, bare)) in words.all.iter().enumerate() {
        let score = if lower.starts_with(&small) || bare.starts_with(&small) {
            i
        } else if slips && one_slip(small.as_bytes(), lower.as_bytes()) {
            500 + i * 20
        } else {
            continue;
        };
        let word = like(typed, word);
        if word != typed {
            found.push((score, word));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).take(most).collect()
}

/// So the first letter isn't the slow one.
pub fn load() {
    words();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_words_come_first_and_slips_are_offered() {
        let first = |typed: &str| suggest(typed, 4);
        assert_eq!(first("th"), ["the", "that", "this", "that's"]);
        assert_eq!(first("Th")[0], "The");
        assert_eq!(first("TH")[0], "THE");
        assert_eq!(first("teh")[0], "the");
        assert_eq!(first("recieve")[0], "receive");
        assert_eq!(first("dont")[0], "don't");
        assert!(first("i").contains(&"I".into()), "{:?}", first("i"));
        assert!(first("im").contains(&"I'm".into()), "{:?}", first("im"));
        assert!(!first("the").contains(&"the".into()));
        assert_eq!(first("xqzv"), [""; 0]);
        assert_eq!(first(""), [""; 0]);
    }

    #[test]
    fn suggesting_is_quick() {
        load();
        let start = std::time::Instant::now();
        for _ in 0..20 {
            suggest("xqz", 4);
        }
        // Far from the real 30 ms a letter allowed, on a busy computer too.
        assert!(start.elapsed().as_millis() < 20 * 30, "{:?}", start.elapsed());
    }
}
