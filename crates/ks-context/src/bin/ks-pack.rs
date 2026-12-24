//! `ks-pack <tree> <resources of the package>`: the tables of a package made of the files of the repository
//! (`ks_context::packaged`). The packaging scripts run it on the system the package is for.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [tree, output] = arguments.as_slice() else {
        eprintln!("usage: ks-pack <tree> <resources of the package>");
        return ExitCode::from(2);
    };
    let tree = Path::new(tree);
    match ks_context::packaged::write_tables(&tree.join("resources"), &tree.join("model/intent_v1/sources"), Path::new(output)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ks-pack: {}: {error}", error.name);
            ExitCode::FAILURE
        }
    }
}
