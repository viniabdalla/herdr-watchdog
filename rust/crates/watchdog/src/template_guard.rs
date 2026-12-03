//! Refuse instruction writes before either a native route or Python forwarding
//! can run, when this binary and its checkout no longer agree on templates.
use std::ffi::OsString;
use std::path::Path;

const WARNING: &str = "templates changed since this binary was built; rebuild watchdog-dev";

/// Returns true when execution must stop. Read-only forms keep their normal
/// output and exit status; the diagnostic goes to stderr even for JSON output.
pub fn refuses(args: &[OsString], root: Option<&Path>) -> bool {
    if !watchdog_todo::serve::uses_instruction_templates(args.first().and_then(|a| a.to_str())) {
        return false;
    }
    let current = root.and_then(|r| super::template_digest::digest(&r.join("docs/templates")).ok());
    if current.as_deref() == Some(env!("WATCHDOG_TEMPLATE_DIGEST")) {
        return false;
    }
    eprintln!("Warning: {WARNING}");
    // Both parsers accept options before the positional action. Skip option
    // values so a project named `apply` does not turn a preview into a write.
    let mut words = args.iter().skip(1);
    while let Some(word) = words.next() {
        let Some(word) = word.to_str() else { continue };
        if word == "--" {
            return words.next().is_some_and(|w| w == "apply");
        }
        if word == "-h"
            || ["--confirm", "--human", "--help"]
                .iter()
                .any(|flag| word.starts_with("--") && flag.starts_with(word))
        {
            continue;
        }
        if word.starts_with('-') {
            if !word.contains('=') {
                words.next();
            }
            continue;
        }
        return word == "apply";
    }
    false
}
