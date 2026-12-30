use pinyin::{ToPinyin, ToPinyinMulti};
use unicode_normalization::UnicodeNormalization;
use wana_kana::{ConvertJapanese, IsJapaneseChar, Options};

// Lower scores sort first. The caller breaks ties in regional catalog order.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Score {
    Number,
    Exact,
    Reading,
    OtherReading,
    Prefix,
    OtherPrefix,
    Substring,
    OtherSubstring,
    Homophone,
    OtherHomophone,
    Fuzzy,
    OtherFuzzy,
}

impl Score {
    fn alternate(self) -> Self {
        match self {
            Self::Reading => Self::OtherReading,
            Self::Prefix => Self::OtherPrefix,
            Self::Substring => Self::OtherSubstring,
            Self::Homophone => Self::OtherHomophone,
            Self::Fuzzy => Self::OtherFuzzy,
            score => score,
        }
    }
}

fn normalize(text: &str) -> String {
    text.nfkc()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

fn separator(c: char) -> bool {
    matches!(
        c,
        '·' | '・' | '.' | '-' | '=' | '&' | '/' | ':' | '!' | '?' | '〔' | '〕' | '“' | '”'
    )
}

// Keep boundaries on both ends so e.g. " lin " never matches " ling ".
// Letters in names such as C呆 occupy their own slot, too.
fn syllables(text: &str) -> Option<String> {
    let mut result = String::from(" ");
    let mut has_han = false;
    let mut previous = None;
    for c in text.chars().filter(|&c| !separator(c)) {
        if let Some(reading) = c.to_pinyin() {
            // Correct specific names where the dictionary's first pronunciation
            // is for a different use of the character.
            let sound = match (previous, c) {
                (Some('拉' | '美' | '伊' | '列' | '克'), '什') => "shi",
                (Some('信' | '森'), '长' | '長') => "chang",
                (None, '长' | '長') if text.starts_with("长尾") || text.starts_with("長尾") => {
                    "chang"
                }
                (Some('雾' | '霧'), '都') => "du",
                (Some('武' | '段' | '以' | '三' | '宝' | '寶'), '藏') => "zang",
                (Some('主'), '角') => "jue",
                _ => reading.plain(),
            };
            result.push_str(sound);
            has_han = true;
        } else {
            // Keep unknown symbols as boundaries without losing nearby readings.
            result.push(c);
        }
        result.push(' ');
        previous = Some(c);
    }
    has_han.then_some(result)
}

// Only catalog entries are expanded. The first path always uses the corrected
// reading, including when a dictionary's default is a different pronunciation.
fn expand_readings(name: &str, primary: &str) -> Vec<String> {
    let mut paths = vec![String::from(" ")];
    let chars = name.chars().filter(|&c| !separator(c));
    for (c, preferred) in chars.zip(primary.split_whitespace()) {
        let mut sounds = vec![preferred];
        if let Some(readings) = c.to_pinyin_multi() {
            for reading in readings {
                let sound = reading.plain();
                if !sounds.contains(&sound) {
                    sounds.push(sound);
                }
            }
        }
        let count = paths.len();
        for sound in &sounds[1..] {
            for i in 0..count {
                paths.push(format!("{}{sound} ", paths[i]));
            }
        }
        for path in &mut paths[..count] {
            path.push_str(preferred);
            path.push(' ');
        }
    }
    paths
}

pub(super) struct Query {
    text: String,
    syllables: Option<String>,
    fuzzy_pinyin: Option<String>,
}

impl Query {
    pub(super) fn new(raw: &str) -> Self {
        let text = normalize(raw);
        let fuzzy_pinyin = text
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == 'ü')
            .then(|| text.replace('ü', "v"));
        Self {
            syllables: syllables(&text),
            text,
            fuzzy_pinyin,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub(super) fn number(&self) -> Option<u32> {
        if self.text.bytes().all(|c| c.is_ascii_digit()) {
            self.text.parse().ok()
        } else {
            None
        }
    }

    fn score_text(&self, normalized: &str, full: Score) -> Option<Score> {
        if normalized == self.text {
            Some(full)
        } else if normalized.starts_with(&self.text) {
            Some(Score::Prefix)
        } else if normalized.contains(&self.text) {
            Some(Score::Substring)
        } else {
            None
        }
    }

    pub(super) fn score_literal(&self, text: &str) -> Option<Score> {
        self.score_text(&normalize(text), Score::Exact)
    }

    pub(super) fn score_np(&self, text: &str) -> Option<Score> {
        self.score_literal(text)
            .map(|score| score.max(Score::Prefix))
    }
}

#[derive(Default)]
struct Readings {
    syllables: Vec<Box<str>>,
    pinyin: Vec<Box<str>>,
    initials: Vec<Box<str>>,
}

impl Readings {
    fn add(&mut self, syllables: String) {
        let initials: String = syllables
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .collect();
        let pinyin = syllables.replace(' ', "");
        if pinyin.contains('ü') {
            self.pinyin.push(pinyin.replace('ü', "v").into_boxed_str());
        }
        self.pinyin.push(pinyin.into_boxed_str());
        self.initials.push(initials.into_boxed_str());
        self.syllables.push(syllables.into_boxed_str());
    }

    fn score(&self, query: &Query) -> Option<Score> {
        if let Some(sounds) = &query.syllables {
            return self
                .syllables
                .iter()
                .any(|s| s.contains(sounds))
                .then_some(Score::Homophone);
        }
        let direct = self
            .pinyin
            .iter()
            .chain(&self.initials)
            .filter_map(|s| query.score_text(s, Score::Reading))
            .min();
        if direct.is_some() {
            return direct;
        }
        let input = query.fuzzy_pinyin.as_deref()?;
        self.pinyin
            .iter()
            .any(|s| {
                s.len().abs_diff(input.len()) <= 1
                    && s.bytes().all(|c| c.is_ascii_alphanumeric())
                    && strsim::osa_distance(s, input) == 1
            })
            .then_some(Score::Fuzzy)
    }
}

#[derive(Default)]
pub(super) struct Terms {
    chinese: Vec<String>,
    exact_aliases: Vec<String>,
    primary: Readings,
    other: Readings,
    literals: Vec<String>,
    readings: Vec<String>,
}

impl Terms {
    // Historical codes like 裁定者229 must not turn a search for 2 into a hit.
    pub(super) fn add_exact_alias(&mut self, text: &str) {
        self.exact_aliases.push(normalize(text));
    }

    pub(super) fn add_chinese(&mut self, text: &str) {
        let name = normalize(text);
        if self.chinese.contains(&name) {
            return;
        }
        let Some(syllables) = syllables(&name) else {
            self.add_literal(text);
            return;
        };
        let readings = expand_readings(&name, &syllables);
        self.primary.add(syllables);
        for reading in readings.into_iter().skip(1) {
            self.other.add(reading);
        }
        self.chinese.push(name);
    }

    // Called after aliases and nicknames are known. A key that's primary for
    // any name of this servant outranks the same key from another reading.
    pub(super) fn deduplicate(&mut self) {
        for (primary, other) in [
            (&mut self.primary.syllables, &mut self.other.syllables),
            (&mut self.primary.pinyin, &mut self.other.pinyin),
            (&mut self.primary.initials, &mut self.other.initials),
        ] {
            primary.sort_unstable();
            primary.dedup();
            other.sort_unstable();
            other.dedup();
            other.retain(|key| primary.binary_search(key).is_err());
            primary.shrink_to_fit();
            other.shrink_to_fit();
        }
    }

    pub(super) fn add_literal(&mut self, text: &str) {
        let name = normalize(text);
        if !name.is_empty() && !self.literals.contains(&name) {
            self.literals.push(name);
        }
    }

    pub(super) fn add_japanese(&mut self, name: &str, ruby: Option<&str>) {
        self.add_literal(name);
        let name = normalize(name);
        self.add_kana_forms(&name);
        // Never infer a kanji reading. A missing or malformed ruby can only
        // fall back to a name made entirely of kana and separators.
        if let Some(kana) = ruby
            .and_then(|s| kana_reading(s, true))
            .or_else(|| kana_reading(&name, false))
        {
            if kana != name {
                self.add_kana_forms(&kana);
            }
            self.add_reading(
                kana.to_katakana_with_opt(Options {
                    pass_romaji: true,
                    ..Default::default()
                })
                .to_romaji(),
            );
        }
    }

    fn add_kana_forms(&mut self, text: &str) {
        let options = Options {
            pass_romaji: true,
            keep_prolonged_sound_mark: true,
            ..Default::default()
        };
        self.add_reading(text.to_hiragana_with_opt(options.clone()));
        self.add_reading(text.to_katakana_with_opt(options));
    }

    fn add_reading(&mut self, reading: String) {
        if !reading.is_empty()
            && !self.literals.contains(&reading)
            && !self.readings.contains(&reading)
        {
            self.readings.push(reading);
        }
    }

    pub(super) fn score(&self, query: &Query) -> Option<Score> {
        if self.exact_aliases.contains(&query.text) {
            return Some(Score::Exact);
        }
        let direct = self
            .chinese
            .iter()
            .chain(&self.literals)
            .filter_map(|name| query.score_text(name, Score::Exact))
            .chain(
                self.readings
                    .iter()
                    .filter_map(|reading| query.score_text(reading, Score::Reading)),
            )
            .chain(self.primary.score(query))
            .min();
        if matches!(direct, Some(Score::Exact | Score::Reading)) {
            return direct;
        }
        let best = direct
            .into_iter()
            .chain(self.other.score(query).map(Score::alternate))
            .min();
        if best.is_none()
            && query.syllables.is_some()
            && self.chinese.iter().any(|name| {
                let mut letters = name.chars();
                query.text.chars().all(|c| letters.any(|next| c == next))
            })
        {
            return Some(Score::Fuzzy);
        }
        best
    }
}

fn kana_reading(text: &str, from_ruby: bool) -> Option<String> {
    let mut kana = normalize(text);
    kana.retain(|c| !separator(c));
    // A supplied reading may itself contain letters (e.g. ナゾノヒロインX).
    // Keep those letters verbatim, but reject Latin-only data and unread kanji.
    let mut has_kana = false;
    for c in kana.chars() {
        if c.is_kana() {
            has_kana |= c != 'ー';
        } else if !(from_ruby && c.is_ascii_alphanumeric()) {
            return None;
        }
    }
    has_kana.then_some(kana)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chinese(names: &[&str]) -> Terms {
        let mut terms = Terms::default();
        for name in names {
            terms.add_chinese(name);
        }
        terms.deduplicate();
        terms
    }

    fn check(terms: &Terms, queries: &[&str], score: Option<Score>) {
        for input in queries {
            assert_eq!(terms.score(&Query::new(input)), score, "{input}");
        }
    }

    #[test]
    fn normalizes_input_and_keeps_mixed_names_and_unreadable_literals() {
        assert!(Query::new("　 ").is_empty());
        assert_eq!(Query::new(" ２８４ ").number(), Some(284));
        assert_eq!(Query::new("+284").number(), None);
        let mut terms = chinese(&["C呆", "★未知"]);
        terms.add_literal("King Arthur");
        check(
            &terms,
            &["Ｃ呆", "c 呆", "★未知", "king ARTHUR"],
            Some(Score::Exact),
        );
        check(&terms, &["cdai", "CD"], Some(Score::Reading));
        check(&terms, &["C待"], Some(Score::Homophone));
        check(&terms, &["ArTh"], Some(Score::Substring));
        check(&terms, &["kingarthru"], None);
    }

    #[test]
    fn both_localizations_and_aliases_contribute_independent_readings() {
        let terms = chinese(&["斯卡哈·斯卡蒂", "斯卡薩哈=斯卡蒂", "伟大的石像神"]);
        check(&terms, &["sikaha", "sikasaha"], Some(Score::Prefix));
        check(&terms, &["shixiangshen"], Some(Score::Substring));
        let terms = chinese(&["阿尔托莉雅·潘德拉贡"]);
        check(&terms, &["aertuoliya", "aetly"], Some(Score::Prefix));
        check(&terms, &["tuoliya"], Some(Score::Substring));
        check(&terms, &["阿尔托莉亚"], Some(Score::Homophone));
        check(
            &chinese(&["玛修·基列莱特"]),
            &["马修"],
            Some(Score::Homophone),
        );
        check(
            &chinese(&["阿拉什", "织田信长", "宫本武藏", "旅行者", "長尾景虎"]),
            &[
                "alashi",
                "ztxc",
                "gongbenwuzang",
                "lüxingzhe",
                "lvxingzhe",
                "cwjh",
            ],
            Some(Score::Reading),
        );
    }

    #[test]
    fn reads_polyphonic_characters_in_names_and_nicknames_by_context() {
        let jack = chinese(&["雾都弃子"]);
        check(&jack, &["wudu"], Some(Score::Prefix));
        check(&jack, &["五度"], Some(Score::Homophone));
        for name in ["宝藏院胤舜", "寶藏院胤舜"] {
            check(
                &chinese(&[name]),
                &["bzyys", "baozangyuanyinshun"],
                Some(Score::Reading),
            );
        }
        let nickname = chinese(&["三藏"]);
        check(&nickname, &["sanz"], Some(Score::Prefix));
        check(&nickname, &["三葬"], Some(Score::Homophone));
        check(
            &chinese(&["都是", "收藏"]),
            &["doushi", "shoucang"],
            Some(Score::Reading),
        );
    }

    #[test]
    fn expanded_keys_are_unique_and_primary_wins_across_names() {
        // 都 has two readings, but both have the same initial.
        let jack = chinese(&["雾都", "雾都"]);
        assert_eq!(jack.chinese.len(), 1);
        assert_eq!(jack.primary.initials.len(), 1);
        assert!(jack.other.initials.is_empty());
        check(&jack, &["wudu", "wd"], Some(Score::Reading));
        check(&jack, &["wudou"], Some(Score::OtherReading));

        // Both translations produce both pronunciations of 藏. A third
        // name makes the alternative pronunciation primary for this id.
        let translated = chinese(&["宝藏院", "寶藏院"]);
        assert_eq!(translated.primary.syllables.len(), 1);
        assert_eq!(translated.other.syllables.len(), 1);
        assert_eq!(translated.other.pinyin.len(), 1);
        assert_eq!(translated.other.initials.len(), 1);
        for names in [["宝藏院", "宝仓院"], ["宝仓院", "宝藏院"]] {
            let terms = chinese(&names);
            assert!(terms.other.syllables.is_empty());
            assert!(terms.other.pinyin.is_empty());
            assert!(terms.other.initials.is_empty());
            check(&terms, &["baocangyuan", "bcy"], Some(Score::Reading));
        }
    }

    #[test]
    fn unreadable_symbols_preserve_readings_on_each_side() {
        for name in ["谜之Alterego·Λ", "謎之Alterego．Λ"] {
            let terms = chinese(&[name]);
            check(&terms, &[name], Some(Score::Exact));
            check(
                &terms,
                &["mizhi", "mizhialterego", "mz"],
                Some(Score::Prefix),
            );
            check(&terms, &["密之"], Some(Score::Homophone));
        }
        for name in ["梅★林", "梅#林"] {
            let terms = chinese(&[name]);
            check(&terms, &["lin"], Some(Score::Substring));
            check(&terms, &["meilin", "ml", "梅琳"], None);
        }
    }

    #[test]
    fn umlaut_and_v_share_full_pinyin_typo_correction() {
        let traveler = chinese(&["旅行者"]);
        check(&traveler, &["lüxingze", "lvxingze"], Some(Score::Fuzzy));
        check(&chinese(&["绿茶"]), &["LÜCAH", "lvcah"], Some(Score::Fuzzy));
        check(&traveler, &["lüxize"], None);
    }

    #[test]
    fn compares_whole_syllables_and_only_corrects_full_latin_pinyin() {
        let merlin = chinese(&["梅林"]);
        check(
            &merlin,
            &["meilin", "ｍｅｉ　ＬＩＮ", "ml"],
            Some(Score::Reading),
        );
        check(&merlin, &["梅琳"], Some(Score::Homophone));
        check(&merlin, &["梅玲", "mx", "meln"], None);
        check(&chinese(&["梅玲"]), &["梅琳"], None);
        check(&chinese(&["西安"]), &["先"], None);
        check(
            &merlin,
            &["meiln", "meiliin", "meilon", "meilni"],
            Some(Score::Fuzzy),
        );
        check(&chinese(&["玛丽·安托瓦内特"]), &["ml"], Some(Score::Prefix));
    }

    #[test]
    fn nicknames_share_fuzzy_matching_but_never_join_other_fields() {
        let terms = chinese(&["大英雄", "杀狐", "阿尔托莉雅·潘德拉贡"]);
        check(&terms, &["sh", "shahu"], Some(Score::Reading));
        check(&terms, &["shah"], Some(Score::Prefix));
        check(&terms, &["沙狐"], Some(Score::Homophone));
        check(
            &terms,
            &["大雄", "阿托雅", "shau", "shhau"],
            Some(Score::Fuzzy),
        );
        check(&terms, &["雄大", "雅托阿", "大狐", "英杀", "daxiong"], None);
        assert_eq!(Query::new("永世").score_np("永世"), Some(Score::Prefix));
        assert_eq!(Query::new("理乡").score_np("理想乡"), None);
    }

    #[test]
    fn ruby_supplies_kanji_reading_without_guessing_from_the_name() {
        let mut terms = chinese(&["牛若丸"]);
        terms.add_japanese("牛若丸", None);
        check(&terms, &["nrw", "niuruowan"], Some(Score::Reading));
        check(&terms, &["ushiwakamaru", "うしわかまる"], None);
        terms.add_japanese("牛若丸", Some("ウシワカマル"));
        check(
            &terms,
            &["ushiwakamaru", "ウシワカマル", "うしわかまる"],
            Some(Score::Reading),
        );
        terms.add_japanese("謎のヒロインX", Some("ナゾノヒロインX"));
        check(
            &terms,
            &["なぞのひろいんX", "nazonohiroinx"],
            Some(Score::Reading),
        );
    }

    #[test]
    fn old_catalog_supports_kana_long_vowels_gemination_and_contractions() {
        let mut terms = Terms::default();
        terms.add_japanese("オベロン", None);
        terms.add_japanese("マーリン", Some("  "));
        terms.add_japanese("ジャック・ザ・リッパー", Some("不明"));
        terms.add_japanese("大いなる石像神", None);
        check(
            &terms,
            &["oberon", "おべろん", "まーりん", "maarin", "jakkuzarippaa"],
            Some(Score::Reading),
        );
        check(&terms, &["ﾏｰﾘﾝ"], Some(Score::Exact));
        check(&terms, &["大いなる", "大イナル"], Some(Score::Prefix));
        check(&terms, &["oberom", "marin"], None);
    }
}
