//! The head of tokens in capitals typed in Russian letters whose Russian reading is the commoner, after Russian text or where
//! they open one (cycle v104 on): an abbreviation typed as meant (`президент ФК`, `работает в СФ`), or a Latin one typed in the Russian layout all
//! the same (`в ФК` for `AR`). It answers the class alone and reads how far the rest of the model leans, the upper-case head
//! among it, which answers the other tokens in capitals.
//!
//! The counts of the two readings are read in steps: every step a difference reaches is a feature of its own, so a pair far
//! apart (`UI` 3 907 times, `ГШ` 48) has the weight of every nearer one under it, and a pair of a difference the training met
//! once does not stand on that one pair. Crossed with each other and with the rest they are read coarsely. A weight for every
//! difference and for every pair of differences, as the upper-case head reads them, learned the training's pairs by heart: of
//! 3 000 sentences typed whole in the English layout 100 were left wrong, and 85 with the steps. The stems of the words around,
//! which might tell what a text is about, were tried as well and changed nothing (cycle v104).
use super::{
    Checked, ContextEvidence, FeatureError, Pairs, TermTables, all_cyrillic, band, capital_readings, clamp_int, count, dominant, first, flag, general_token, has_alpha, head_pairs, last, latin_words_before, lean_evidence,
    letters_and_digits, magnitude, measures, shouted_word, without_trailing_sign,
};
use crate::constants::{
    ABBREVIATION_NON_INITIAL_LETTERS, ALNUM_COMMON_LATIN_BUCKET, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS, UPPER_COARSE_BANDS, UPPER_COARSE_WIDTH,
    UPPER_HEAD_MAX_LETTERS, UPPER_HEAD_MIN_LETTERS, UPPER_MAGNITUDE_MAX, UPPER_RUSSIAN_FEATURE_PREFIX, UPPER_RUSSIAN_MIN_LEAD,
};
use crate::context_model::{ALNUM_GENERAL_CYRILLIC, ALNUM_GENERAL_LATIN, TERM_EDGE_SIGNS, bucket_of};
use ks_text::pystr;
use std::borrow::Cow;

/// A feature for every step from the least up to `value`: `name:from:1` to `name:from:value` of a count's order of
/// magnitude, and from `-bound + 1` of a difference of two.
fn steps(name: &str, least: i64, value: i64) -> impl Iterator<Item = String> {
    (least..=value).map(move |step| format!("{name}:from:{step}"))
}

/// Whether a reading of a token in capitals stands in the text before it, as a word of its own.
fn earlier(before: &str, reading: &str) -> bool {
    pystr::split(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS)).into_iter().any(|word| pystr::strip_chars(word, TERM_EDGE_SIGNS) == reading)
}

/// A token in capitals and its other reading, without the small `б` or `ю` such a token typed in the Russian layout ends in
/// where its Latin reading ends in a comma or a full stop: `ГАСб` is `UFC,`, and no Russian word is written so.
fn capital_core<'a>(original: &'a str, alternative: &'a str) -> (&'a str, &'a str) {
    let (core, read) = without_trailing_sign(original, alternative);
    if pystr::isupper(core) && !pystr::isupper(original) { (core, read) } else { (original, alternative) }
}

/// The letters of a token in capitals with a number in it, and of its other reading, where a key of it types a sign in the
/// English layout: `ТЭ2` is `N"2`, and the frozen model made that of every such name (`ЭР2`, `ТЭ130`, `ЧМЭ3`; cycle v110). Its
/// letters say what `ТЭ` does. Any other pair stays as it is: `ЬЗ3` for `MP3` is the heads' of tokens with digits, and
/// `ЭЬЗ3Э` for `"MP3"`, whose signs stand around a Latin token or close a quote after it, the rest of the model's.
fn capital_letters<'a>(original: &'a str, alternative: &'a str) -> (Cow<'a, str>, Cow<'a, str>) {
    let digit = |c: char| c.is_ascii_digit();
    let around = alternative.ends_with('"') || (!alternative.starts_with(char::is_alphanumeric) && !alternative.ends_with(char::is_alphanumeric));
    if original.contains(digit) && !around {
        let read = alternative.replace(digit, "");
        if !pystr::isalpha(&read) {
            return (Cow::Owned(original.replace(digit, "")), Cow::Owned(read));
        }
    }
    (Cow::Borrowed(original), Cow::Borrowed(alternative))
}

/// A token of `UPPER_HEAD_MIN_LETTERS` to `UPPER_HEAD_MAX_LETTERS` Russian letters in capitals after text with more Cyrillic
/// letters than Latin ones, or with no letter at all. The comma or the full stop after a Latin abbreviation, typed with `б` or
/// `ю`, is set aside (`capital_core`), and so is the number of a name whose key types a sign (`capital_letters`).
#[must_use]
pub fn upper_russian_shape(original: &str, alternative: &str, before: &str) -> bool {
    let (original, alternative) = capital_core(original, alternative);
    let (original, _) = capital_letters(original, alternative);
    (UPPER_HEAD_MIN_LETTERS..=UPPER_HEAD_MAX_LETTERS).contains(&count(&original))
        && pystr::isalpha(&original)
        && pystr::isupper(&original)
        && all_cyrillic(&original)
        && (!has_alpha(before) || dominant(&pystr::casefold(last(before, ACTION_FEATURE_BEFORE_CONTEXT_CHARACTERS))) == "ru")
}

/// How often the two sources of the capitals table together spell each reading, the Latin one first.
fn spelled_in_all(latin: &str, cyrillic: &str, tables: &TermTables) -> Checked<(u64, u64)> {
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let spelled = |reading: &str| capitals.web(reading) + capitals.technical(reading);
    Ok((spelled(latin), spelled(cyrillic)))
}

/// Whether the other reading of a token is an opening quote and a Latin token with digits that text writes often
/// (`ALNUM_COMMON_LATIN_BUCKET`), while none writes the Russian one: `ЭЬЗ3` is `"MP3`, and `ЭР2` a train, though `H2` is common.
fn opens_a_quote(original: &str, alternative: &str, tables: &TermTables) -> Checked<bool> {
    let Some(latin) = alternative.strip_prefix('"').filter(|token| letters_and_digits(token)) else { return Ok(false) };
    let tokens = tables.alnum().map_err(|_| FeatureError("invalid term frequency table"))?;
    let written = |token: &str, section: &str, general: &str| tokens.alphabet(section).count(&pystr::casefold(token)).max(tokens.alphabet(general).count(&general_token(token)));
    Ok(bucket_of(written(latin, "latin", ALNUM_GENERAL_LATIN)) >= ALNUM_COMMON_LATIN_BUCKET && written(original, "cyrillic", ALNUM_GENERAL_CYRILLIC) == 0)
}

/// A token of the shape (`upper_russian_shape`) whose Russian reading is the commoner in capitals, spelled at least half as
/// often again as the Latin one (`UPPER_RUSSIAN_MIN_LEAD`): the frozen model turned `президент ФК` into `президент AR` at
/// p=1.00, `СФ` and `ТП` with it, and `ФК` that opens the text, and the upper-case head beside it did not outvote it. A word as
/// common as `МЫ` (`shouted_word`), typed with Caps Lock, is left to the frozen model: a head fitted on abbreviations made `VS`
/// of it. A pair whose Latin reading is the commoner or a currency code (`МТВ` and `VND`) stays with the upper-case head (`ФШ`
/// and `AI`) or, alive, with the frozen model (`ЗК` and `PR`), as do one no source spells (`ШВЛ` and `IDK`) and one whose
/// counts are too near to tell its readings apart (`РР` 62 and `HH` 55): given them, this head converted fewer (the battery of
/// words in capitals, cycle v104). So does a token typed in the English layout, where the upper-case head lacked little (9 of 14 000
/// sentences) and this one left `LH` meant as `ДР`. Whatever the counts, a token a key of which types a sign is asked about: no
/// text writes `T"{`, while `ЕЭХ`, which no text writes either, is three letters (the frozen model converted it). `СПб` is no
/// token in capitals with a comma typed after it: Russian text writes it so (`TermTables::written_capitals`), and this head,
/// which had met no such word, made `CG,` of it (cycle v106). The question reads the token, its other reading, the text before
/// it and the tables, as the trainer routes frames by them; a table that does not load is an error.
pub fn upper_russian_question(original: &str, alternative: &str, before: &str, tables: &TermTables) -> Checked<bool> {
    if !upper_russian_shape(original, alternative, before) {
        return Ok(false);
    }
    if !pystr::isupper(original) && tables.written_capitals().map_err(|_| FeatureError("invalid double capitals frequency table"))?.contains(original) {
        return Ok(false);
    }
    let (original, alternative) = capital_core(original, alternative);
    if opens_a_quote(original, alternative, tables)? {
        return Ok(false);
    }
    let (original, alternative) = capital_letters(original, alternative);
    let (latin, cyrillic) = capital_readings(&original, &alternative);
    if !pystr::isalpha(&latin) {
        return Ok(true);
    }
    let (latin_count, cyrillic_count) = spelled_in_all(&latin, &cyrillic, tables)?;
    let (many, few) = UPPER_RUSSIAN_MIN_LEAD;
    let code = tables.capitals().is_ok_and(|capitals| capitals.currency(&latin));
    Ok(cyrillic_count > 0 && cyrillic_count * few >= latin_count * many && !code && !shouted_word(&cyrillic, tables))
}

/// All the head reads: how often each reading is spelled in capitals in Russian web and news text and in Russian technical
/// text, by steps of an order of magnitude, and by how many orders one outnumbers the other in both kinds of text together
/// (`CA` stands 21 and 119 times in them, `СФ` 258 times in the first alone); the same for the two as words in any case, which
/// tells a word typed with Caps Lock; whether the lexicons know each reading and write the Cyrillic one in capitals; the
/// letters; whether the Cyrillic reading has a letter no Russian word starts with, which no abbreviation of Russian words has,
/// whether a key of it types a sign in the English layout (`ЭП` is `"G`), which no Latin abbreviation has, and whether one was
/// set aside after it (`capital_core`), which no Russian one has; how many words of Latin letters stand before it, and whether
/// either reading stands there already; by how much the letters read better in one layout, the measure left for an
/// abbreviation no text spells; how far the rest of the model leans to the other reading (`lean`), which alone knows the words
/// around; the boundary and how the word after it was given. Every piece is read with where the token stands, opening the text
/// or after Russian text.
pub(super) fn capitals_evidence(item: &ContextEvidence, tables: &TermTables, lean: Option<f64>) -> Checked<Pairs> {
    let capitals = tables.capitals().map_err(|_| FeatureError("invalid capitals frequency table"))?;
    let (original, alternative) = capital_core(&item.original, &item.alternative);
    let tail = format!("tail:{}", flag(count(original) < count(&item.original)));
    let (original, alternative) = capital_letters(original, alternative);
    let (latin, cyrillic) = capital_readings(&original, &alternative);
    let order = |value: u64| magnitude(value, UPPER_MAGNITUDE_MAX);
    let web = (order(capitals.web(&latin)), order(capitals.web(&cyrillic)));
    let technical = (order(capitals.technical(&latin)), order(capitals.technical(&cyrillic)));
    let spelled = spelled_in_all(&latin, &cyrillic, tables)?;
    let (folded_latin, folded_cyrillic) = (pystr::casefold(&latin), pystr::casefold(&cyrillic));
    let russian = order(tables.term("russian").count(&folded_cyrillic));
    let english = order(tables.term("english").count(&folded_latin).max(tables.term("latin").count(&folded_latin)));
    let (ratio, caseless) = (order(spelled.0) - order(spelled.1), russian - english);
    let coarse = |name: &str, value: i64| format!("{name}:{}", clamp_int(value.div_euclid(UPPER_COARSE_WIDTH), UPPER_COARSE_BANDS));
    let (wide_ratio, wide_caseless) = (coarse("ratio", ratio), coarse("caseless", caseless));
    let wide_prose = format!("prose:{}", russian.div_euclid(UPPER_COARSE_WIDTH));
    let seen = format!("seen:{}:{}", flag(spelled.0 > 0), flag(spelled.1 > 0));
    let known = format!("known:{}:{}", flag(item.target_known), flag(item.source_known));
    let listed = format!("lexicon:{}", flag(capitals.lexicon(&cyrillic)));
    let letters = format!("letters:{}", count(&latin));
    let non_initial = format!("non_initial:{}", flag(cyrillic.chars().any(|c| ABBREVIATION_NON_INITIAL_LETTERS.contains(&c))));
    let sign = format!("sign:{}", flag(!pystr::isalpha(&latin)));
    let trigger = format!("trigger:{}", first(&item.trigger, ACTION_FEATURE_FIELD_LABEL_MAX_CHARACTERS));
    let after = format!("after:{}", item.after_origin.as_str());
    let among = format!("among:{}", latin_words_before(&item.field.before));
    let echo = format!("echo:{}:{}", flag(earlier(&item.field.before, &latin)), flag(earlier(&item.field.before, &cyrillic)));
    let delta = format!("delta:{}", band(item.score_delta, OWN_CLASS_DELTA_BAND_WIDTH, OWN_CLASS_DELTA_BANDS));
    let place = format!("before:{}", if has_alpha(&item.field.before) { "ru" } else { "none" });
    let here = format!(":{place}");

    let leaning = lean_evidence(UPPER_RUSSIAN_FEATURE_PREFIX, &here, lean, &[&wide_ratio, &wide_caseless, &seen, &known, &after])?;
    let mut names: Vec<String> = Vec::new();
    for (name, value) in [("web:latin", web.0), ("web:cyrillic", web.1), ("technical:latin", technical.0), ("technical:cyrillic", technical.1), ("prose:cyrillic", russian), ("prose:latin", english)] {
        names.extend(steps(name, 1, value));
    }
    for (name, value) in [("ratio", ratio), ("caseless", caseless)] {
        names.extend(steps(name, 1 - UPPER_MAGNITUDE_MAX, value));
    }
    for (head, others) in [
        (&wide_ratio, vec![&wide_caseless, &wide_prose, &known, &listed, &letters, &after, &among, &delta]),
        (&wide_caseless, vec![&known, &letters, &after]),
        (&seen, vec![&known, &non_initial, &delta, &among, &after]),
        (&sign, vec![&letters, &seen, &after]),
        (&tail, vec![&wide_ratio, &wide_caseless, &seen, &delta]),
    ] {
        names.extend(others.into_iter().map(|name| format!("{head}:{name}")));
    }
    names.extend([wide_ratio, wide_caseless, seen, known, listed, letters, non_initial, sign, tail, trigger, after, among, echo, delta]);
    let mut pairs = head_pairs(UPPER_RUSSIAN_FEATURE_PREFIX, &["bias".to_owned(), place], "");
    pairs.extend(head_pairs(UPPER_RUSSIAN_FEATURE_PREFIX, &names, &here));
    pairs.extend(measures(UPPER_RUSSIAN_FEATURE_PREFIX, &here, &[("capitals", ratio), ("prose", caseless)], item.score_delta)?);
    pairs.extend(leaning);
    Ok(pairs)
}
