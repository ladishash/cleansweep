//! Decides whether a folder or registry key name belongs to a program.
use regex::Regex;
use std::sync::LazyLock;

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\(\[\{][^\)\]\}]*[\)\]\}]").unwrap());
static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i) - [a-z]{2}-[a-z]{2}(\.proof)?$").unwrap());
static VERSION_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(v|ver|version)\.?\s*\d[\w.\-]*").unwrap());
static VERSION_DOTTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d+(\.\d+)+\w*").unwrap());
static BITNESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(x64|x86|64[- ]?bit|32[- ]?bit|win64|win32)\b").unwrap());
static EXE_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)([-_ ]?(win64|win32|x64|x86|shipping))+$").unwrap());

/// Names too common to prove that something belongs to one program.
const GENERIC: &[&str] = &[
    "app", "apps", "application", "applications", "bin", "binaries", "build", "cache", "client", "common", "config", "core",
    "data", "default", "desktop", "documents", "download", "downloads", "driver", "drivers", "engine", "files", "game",
    "gamedata", "games", "google", "helper", "home", "install", "installer", "intel", "java", "launcher", "lib", "local",
    "logs", "main", "microsoft", "nvidia", "amd", "plugins", "portable", "program", "programs", "project", "release",
    "resources", "roaming", "runtime", "server", "service", "setup", "shared", "software", "steam", "system", "temp",
    "test", "tools", "uninstall", "uninstaller", "update", "updater", "user", "users", "win", "windows", "x64", "x86",
];

/// Products that keep several versions side by side in one folder. The bare name is never proof for just one of them.
const SIDE_BY_SIDE: &[&str] = &["python", "java", "jdk", "nodejs", "ruby", "php", "postgresql", "mysql", "matlab", "unity", "blender", "dotnet"];

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Drops version numbers, "(x64)" and similar, but keeps plain numbers: "Ace Combat 8" is not "Ace Combat".
pub fn clean(name: &str) -> String {
    let mut s = name.to_string();
    for r in [&BRACKETS, &LANGUAGE, &VERSION_WORD, &VERSION_DOTTED, &BITNESS] {
        s = r.replace_all(&s, " ").into_owned();
    }
    if norm(&s).is_empty() { name.to_string() } else { s.trim().to_string() }
}

pub fn exe_name(stem: &str) -> String {
    norm(&EXE_SUFFIX.replace(stem, ""))
}

pub fn is_generic(n: &str) -> bool {
    n.chars().count() < 3 || GENERIC.contains(&n) || n.chars().all(|c| c.is_ascii_digit())
}

/// "ACE COMBAT 8: WINGS OF THEVE" -> "ACE COMBAT 8"
fn head(name: &str) -> Option<&str> {
    let cut = [":", " - ", " \u{2013} "].iter().filter_map(|s| name.find(s)).min()?;
    Some(name[..cut].trim()).filter(|h| !h.is_empty())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Hit { No, Weak, Strong }

#[derive(Default, Debug, Clone)]
pub struct Terms {
    pub strong: Vec<String>,
    pub weak: Vec<String>,
    pub others: Vec<String>,
    pub vendor: String,
    /// A game without a known publisher: an exact, distinctive name is enough inside any vendor folder.
    pub trust_pairs: bool,
    makers: Vec<String>,
}

pub struct TermInput<'a> {
    pub name: &'a str,
    pub publisher: &'a str,
    pub dir_leaf: Option<&'a str>,
    pub key_name: Option<&'a str>,
    /// Names read from the game itself (Unity's app.info).
    pub products: &'a [String],
    pub exe_stems: &'a [String],
    pub weak_names: &'a [String],
    pub other_names: &'a [String],
    /// Publishers of the other installed programs.
    pub other_makers: &'a [String],
    pub is_game: bool,
}

/// "Quux Labs Ltd." -> "quuxlabsltd", "quuxlabs", "quux"
fn maker_names(publisher: &str) -> [String; 3] {
    const FORMS: &[&str] = &["inc", "llc", "ltd", "limited", "gmbh", "corp", "corporation", "co", "company", "sa", "ab", "ag", "bv", "oy", "srl", "sro", "pty", "kg", "plc", "team"];
    let words: Vec<String> = publisher.split(|c: char| !c.is_alphanumeric()).map(norm).filter(|w| !w.is_empty()).collect();
    let end = words.iter().rposition(|w| !FORMS.contains(&w.as_str())).map_or(0, |i| i + 1);
    [norm(publisher), words[..end].concat(), vendor_word(publisher)]
}

/// First word of the publisher, used to recognise vendor folders ("Bandai Namco Aces Inc." -> "bandai").
pub fn vendor_word(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric()).map(norm).find(|w| !w.is_empty() && w != "the").unwrap_or_default()
}

impl Terms {
    pub fn new(i: TermInput) -> Terms {
        let mut strong = vec![norm(&clean(i.name)), norm(i.name)];
        let mut weak: Vec<String> = Vec::new();
        if let Some(l) = i.dir_leaf {
            strong.push(norm(&clean(l)));
            strong.push(norm(l));
        }
        if let Some(k) = i.key_name {
            strong.push(norm(&clean(k.strip_suffix("_is1").unwrap_or(k))));
        }
        strong.extend(i.products.iter().map(|p| norm(p)));
        let heads: Vec<String> = [Some(i.name), i.dir_leaf].into_iter().flatten().filter_map(head).map(|h| norm(&clean(h))).collect();
        for h in heads {
            // The short form only counts when the program itself uses it, otherwise a whole series would match.
            if strong.contains(&h) || i.exe_stems.iter().any(|e| exe_name(e) == h) { strong.push(h) } else { weak.push(h) }
        }
        let full = strong[0].clone();
        let words = i.name.split_whitespace().count();
        let vendor = vendor_word(i.publisher);
        let trust_pairs = i.is_game && vendor.is_empty() && words >= 2 && full.chars().count() >= 8;
        for e in i.exe_stems.iter().map(|e| exe_name(e)) {
            if e.chars().count() >= 5 && full.starts_with(&e) && full != e {
                // "acecombat" must not stand for "acecombat8"
                if full[e.len()..].starts_with(|c: char| c.is_ascii_digit()) { continue }
                weak.push(e);
            }
        }
        weak.extend(i.weak_names.iter().map(|w| norm(w)));
        let others: Vec<String> = i.other_names.iter().flat_map(|o| [norm(&clean(o)), norm(o)]).collect();
        let (shared, mut strong): (Vec<_>, Vec<_>) = strong.into_iter().filter(|t| !is_generic(t)).partition(|t| others.contains(t) || SIDE_BY_SIDE.contains(&t.as_str()));
        weak.extend(shared);
        strong.sort();
        strong.dedup();
        weak.retain(|w| !is_generic(w) && !strong.contains(w));
        weak.sort();
        weak.dedup();
        Terms { strong, weak, others, vendor, trust_pairs, makers: i.other_makers.iter().flat_map(|m| maker_names(m)).filter(|m| m.chars().count() >= 3).collect() }
    }

    pub fn hit(&self, name: &str) -> Hit {
        let (n, raw) = (norm(&clean(name)), norm(name));
        if is_generic(&n) { return Hit::No }
        let is = |list: &[String]| list.contains(&n) || list.contains(&raw);
        if is(&self.strong) || self.strong.iter().any(|t| raw.strip_prefix(t.as_str()) == Some("updater")) { return Hit::Strong }
        if is(&self.weak) { return Hit::Weak }
        if is(&self.others) { return Hit::No }
        let longer = |t: &String| {
            t.chars().count() >= 5 && raw.strip_prefix(t.as_str()).is_some_and(|r| !r.starts_with(|c: char| c.is_numeric()))
        };
        if self.strong.iter().any(longer) { Hit::Weak } else { Hit::No }
    }

    /// A "Vendor\Product" pair, such as Google\Chrome for "Google Chrome".
    pub fn pair_hit(&self, parent: &str, name: &str) -> Hit {
        let joined = norm(parent) + &norm(name);
        if self.strong.contains(&joined) { return Hit::Strong }
        match self.hit(name) {
            Hit::Strong if self.trust_pairs || self.is_vendor(parent) => Hit::Strong,
            Hit::Strong => Hit::Weak,
            Hit::Weak if self.is_vendor(parent) => Hit::Weak,
            _ => Hit::No,
        }
    }

    /// A folder or key with this name holds things of other installed programs by the same maker.
    pub fn is_other_maker(&self, name: &str) -> bool {
        self.makers.contains(&norm(name))
    }

    pub fn is_vendor(&self, name: &str) -> bool {
        self.vendor.chars().count() >= 2 && vendor_word(name) == self.vendor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(name: &str, publisher: &str, leaf: Option<&str>, exes: &[&str], others: &[&str]) -> Terms {
        let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Terms::new(TermInput {
            name, publisher, dir_leaf: leaf, key_name: None, products: &[], exe_stems: &v(exes), weak_names: &[], other_names: &v(others), other_makers: &[], is_game: false,
        })
    }

    #[test]
    fn cleans_versions_but_keeps_sequel_numbers() {
        assert_eq!(norm(&clean("7-Zip 24.09 (x64)")), "7zip");
        assert_eq!(norm(&clean("Arduino IDE 2.3.11")), "arduinoide");
        assert_eq!(norm(&clean("ACE COMBAT\u{2122} 8")), "acecombat8");
        assert_eq!(norm(&clean("Tool version 5")), "tool");
    }

    #[test]
    fn sequels_do_not_match_each_other() {
        let t = terms("ACE COMBAT 8: WINGS OF THEVE", "Bandai Namco Aces Inc.", Some("ACE COMBAT 8"), &["AceCombat8"], &[]);
        assert_eq!(t.hit("ACE COMBAT 8"), Hit::Strong);
        assert_eq!(t.hit("AceCombat8"), Hit::Strong);
        assert_eq!(t.hit("Ace Combat 6"), Hit::No);
        assert_eq!(t.hit("Ace Combat"), Hit::No);
        assert_eq!(t.hit("AceCombat80"), Hit::No);
        assert_eq!(t.pair_hit("BANDAI NAMCO Entertainment", "ACE COMBAT 8"), Hit::Strong);
        let p = terms("Portal", "Valve", None, &[], &[]);
        assert_eq!(p.hit("Portal 2"), Hit::No);
    }

    #[test]
    fn series_name_alone_is_only_a_maybe() {
        let t = terms("Assassin's Creed: Unity", "Ubisoft", None, &["ACU"], &[]);
        assert_eq!(t.hit("Assassins Creed"), Hit::Weak);
    }

    #[test]
    fn other_programs_and_generic_names_are_left_alone() {
        let t = terms("Python 3.13.1 (64-bit)", "Python Software Foundation", None, &[], &["Python 3.14.0 (64-bit)"]);
        assert_eq!(t.hit("Python"), Hit::Weak);
        assert_eq!(terms("Game", "X", None, &[], &[]).hit("Game"), Hit::No);
        let a = terms("Arduino", "Arduino SA", None, &[], &["Arduino IDE 2.3.11"]);
        assert_eq!(a.hit("Arduino IDE"), Hit::No);
    }

    #[test]
    fn vendor_and_product_pairs() {
        let t = terms("Google Chrome", "Google LLC", None, &[], &[]);
        assert_eq!(t.pair_hit("Google", "Chrome"), Hit::Strong);
        assert_eq!(t.pair_hit("Google", "Drive"), Hit::No);
        assert_eq!(terms("AMD Ryzen Master", "Advanced Micro Devices, Inc.", None, &[], &[]).pair_hit("AMD", "RyzenMaster"), Hit::Strong);
        assert_eq!(terms("Python 3.14.10 (64-bit)", "Python Software Foundation", None, &[], &[]).hit("Python"), Hit::Weak);
        assert_eq!(terms("Foo", "Bar Inc", None, &[], &[]).pair_hit("Elsewhere", "Foo"), Hit::Weak);
    }
}
