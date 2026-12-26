//! The tables a package carries in the place of the models and word lists of the repository (`ks_stored`).
//!
//! The files of the repository are what was trained, sealed and tested, and stay as they are. Each is read here by the
//! loader of the program, with every check of its sums and bounds, and the tables that loader laid out are written as they
//! lie in memory, opened again and compared number for number (`write_table`). Then the program's own loaders are asked to
//! open the package. `ks-pack` runs this while a package is built, on the system the package is for: a dictionary keeps
//! logarithms, and they are to be the ones the program would have counted there.

use crate::constants::{MAX_CONTEXT_ACTION_MODEL_BYTES, MAX_PREFIX_MODEL_BYTES};
use crate::context_model::{self, ContextModel, TermTables, ARTIFACT_FILE as CONTEXT_FILE};
use crate::flat_table::write_artifact_table;
use crate::prefix_model::{self, ARTIFACT_FILE as PREFIX_FILE};
use crate::prefix_schema::VersionedPrefixModel;
use crate::prefix_terms::{PrefixTerms, PREFIX_TERMS_FILE};
use crate::typo_correction::{typo_resource_path, TypoLexicon};
use ks_lang::detector::ProtectedTokens;
use ks_lang::hyphen_parts::{self, HyphenParts};
use ks_lang::identifier_lexicon::{resource_path, IdentifierLexicon, RESOURCE_FILE};
use ks_lang::intent_model::{self, LinearNgramModel};
use ks_lang::language_model::PackagedLexicon;
use ks_lang::lexicon_supplement::supplement_words;
use ks_lang::ortho_model::{self, OrthoModel};
use ks_lang::packaged::write_table;
use ks_lang::yo::{self, YoTable};
use ks_lang::LoadError;
use std::path::Path;

/// The dictionaries of a package, by layout group.
pub const PACKAGED_LOCALES: [&str; 2] = ["en_US", "ru_RU"];

/// Writes every table of a package into its `resources` folder, `output`, from the `resources` folder of the repository and
/// the folder of the frozen word lists.
pub fn write_tables(resources: &Path, lexicons: &Path, output: &Path) -> Result<(), LoadError> {
    let (models, folder) = (resources.join("models"), output.join("models"));
    std::fs::create_dir_all(&folder).map_err(|error| LoadError::os(&error, &folder))?;
    let roots = [lexicons.to_path_buf()];
    let [english, russian] = PACKAGED_LOCALES.map(|locale| {
        let lexicon = PackagedLexicon::build(locale, &supplement_words(resources, locale)?, &roots)?;
        write_table(&folder, &format!("{locale}.lm"), &lexicon)?;
        let typo_file = typo_resource_path(resources, locale);
        write_table(output, &format!("typo-frequency-{locale}.bin"), &TypoLexicon::load(&typo_file, locale)?)?;
        Ok::<PackagedLexicon, LoadError>(lexicon)
    });
    let dictionaries = [english?, russian?];
    write_table(output, yo::RESOURCE_FILE, &YoTable::load(resources)?)?;
    write_table(output, hyphen_parts::RESOURCE_FILE, &HyphenParts::load(resources)?)?;
    write_table(&folder, intent_model::ARTIFACT_FILE, &LinearNgramModel::load(&intent_model::artifact_path(resources))?)?;
    OrthoModel::write_table(&ortho_model::artifact_path(resources), &folder)?;
    write_artifact_table(&models, CONTEXT_FILE, &folder, MAX_CONTEXT_ACTION_MODEL_BYTES, &context_model::weight_spec())?;
    write_artifact_table(&models, PREFIX_FILE, &folder, MAX_PREFIX_MODEL_BYTES, &prefix_model::weight_spec())?;
    TermTables::write_table(&models, &folder)?;
    let (identifiers, tables) = (IdentifierLexicon::load(&resource_path(resources))?, TermTables::load(&models)?);
    write_table(output, RESOURCE_FILE, &identifiers)?;
    let known = |word: &str, group: i64| dictionaries[usize::from(group == 1)].contains(word);
    let terms = PrefixTerms::build(identifiers.identifiers.iter(), ProtectedTokens::load(resources).iter(), tables.term("latin"), tables.term("cyrillic"), known);
    write_table(&folder, PREFIX_TERMS_FILE, &terms)?;
    // The checks a loader makes of a whole model, its sums and thresholds, on the tables themselves.
    ContextModel::load(&folder)?;
    VersionedPrefixModel::load(&folder.join(PREFIX_FILE)).map(drop)
}
