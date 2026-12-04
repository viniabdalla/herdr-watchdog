//! Matt skill discovery and confirmed delivery. UI edits only the offered line.
use crate::selection::Context;
use std::path::Path;
use watchdog_base::{disk, pytext};
use watchdog_identidade::Binding;
use watchdog_todo::{long_run, snapshot::Snapshot};

pub const SKILLS: [&str; 6] = ["grill-with-docs", "to-spec", "to-tickets", "retro", "code-review", "merge-danger"];
pub struct Offer {
    pub binding: Binding,
    pub key: char,
    pub prompt: String,
    pub warning: String,
}

pub fn installed(context: &Context, binding: &Binding) -> Vec<(char, String)> {
    if !["codex", "claude"].contains(&binding.kind.as_str()) {
        return vec![];
    }
    let home = context.process.env.home();
    let account = if binding.account.starts_with("~/") {
        home.join(&binding.account[2..])
    } else {
        binding.account.clone().into()
    };
    let mut roots = vec![account.join("skills")];
    if binding.kind == "codex" {
        roots.insert(0, home.join(".agents/skills"));
    }
    roots.extend(
        context
            .repo
            .ancestors()
            .map(|p| p.join(if binding.kind == "codex" { ".agents/skills" } else { ".claude/skills" })),
    );
    SKILLS
        .iter()
        .enumerate()
        .filter(|(_, name)| roots.iter().any(|p| p.join(name).join("SKILL.md").is_file()))
        .map(|(i, name)| (char::from(b'1' + i as u8), format!("{}{name}", if binding.kind == "codex" { "$" } else { "/" })))
        .collect()
}
fn read(path: &Path) -> String {
    disk::read_regular(path, disk::MAX_READ)
        .ok()
        .map(|v| String::from_utf8_lossy(&v).into_owned())
        .unwrap_or_default()
}
pub fn preview(context: &Context, key: char, snapshot: &Snapshot, ids: &[String]) -> Result<Offer, String> {
    let binding = context.leader()?;
    let mut prompt = installed(context, &binding)
        .into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, c)| c)
        .ok_or("Skill indisponível para o harness do líder")?;
    let name = prompt[1..].to_string();
    let mut warning = String::new();
    if matches!(name.as_str(), "to-spec" | "to-tickets") {
        let tracker = read(&context.repo.join("docs/agents/issue-tracker.md"));
        if !tracker
            .lines()
            .any(|l| l.starts_with("##") && ["cópia local", "local copy", "local copies"].iter().any(|s| l.to_lowercase().contains(s)))
        {
            warning = "O tracker do projeto não guarda cópia local das issues; revise antes de enviar.".into();
        }
    }
    if name == "to-tickets" {
        let specs: Vec<_> = std::fs::read_dir(context.repo.join("docs/issues"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "md")
                    && read(p).lines().any(|l| {
                        l.to_lowercase().starts_with("title:") && l[6..].trim_start().trim_start_matches(['\'', '"']).to_lowercase().starts_with("spec:")
                    })
            })
            .collect();
        if specs.len() == 1 {
            prompt += &format!(" {}", specs[0].strip_prefix(&context.repo).unwrap().display());
        }
    }
    if name == "code-review" {
        let group = long_run::record(&context.repo, &context.process.state_root()).map_err(|e| e.to_string())?;
        if let Some((base, branch)) = group.as_ref().and_then(|v| Some((v["base"].as_str()?, v["integration_branch"].as_str()?))) {
            prompt += &format!(" {base}..{branch}");
        } else {
            warning = "Grupo sem base de revisão; preencha o intervalo antes de enviar.".into();
        }
    }
    let mut tasks: Vec<_> = snapshot.tasks.iter().filter(|t| ids.contains(&t.id) && !t.done).collect();
    tasks.sort_by_key(|t| watchdog_todo::snapshot::SECTIONS.iter().position(|s| *s == t.section).unwrap_or(99));
    if !tasks.is_empty() {
        prompt += &format!(
            " Tarefas marcadas em {}: {}",
            snapshot.repo.join("TODO.md").display(),
            tasks
                .iter()
                .map(|t| format!("\"{}\" (ID {})", t.title.split(" — Blocked: ").next().unwrap(), t.id))
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    Ok(Offer { binding, key, prompt, warning })
}
pub fn deliver(context: &Context, offer: &Offer) -> Result<String, String> {
    let live = context.leader()?;
    if live.pane != offer.binding.pane || live.kind != offer.binding.kind {
        return Err("O harness do líder mudou; confira uma nova prévia da skill".into());
    }
    if !installed(context, &live).iter().any(|(key, _)| *key == offer.key) {
        return Err("Skill indisponível; confira uma nova prévia".into());
    }
    let text = pytext::strip(&offer.prompt);
    if text.is_empty() || text.chars().any(|c| !pytext::is_printable(c)) {
        return Err("Digite um comando em uma única linha".into());
    }
    context
        .send(&live.pane, text, None)
        .map_err(|e| e.replacen("Despacho guardado", "Skill guardada", 1))?;
    Ok("Comando enviado ao líder".into())
}
