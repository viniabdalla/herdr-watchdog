//! Selection dispatch: preview is read-only; confirmation validates the same photo,
//! pane, group and integration base before staging the group and using Entrega.
//! The UI never constructs a goal or decides task identities.
use serde_json::{json, Value};
use std::path::PathBuf;
use watchdog_base::{
    disk::{self, StateRoot},
    git,
    herdr::Herdr,
    process::Process,
};
use watchdog_entrega::{Entrega, SendError, SendOptions};
use watchdog_identidade::{link, Binding};
use watchdog_todo::{
    dispatch_preview::{self, Offer as Classification},
    long_run,
    snapshot::{locked, Snapshot},
};

#[derive(Clone)]
pub struct Context {
    pub process: Process,
    pub repo: PathBuf,
    pub binding_file: Option<PathBuf>,
}

pub struct Offer {
    pub snapshot: Snapshot,
    pub ids: Vec<String>,
    pub binding: Binding,
    pub folder: Option<String>,
    pub prompt: String,
    pub mode: String,
    pub previous: Option<Value>,
    pub group: Value,
    pub new_base: bool,
    pub classification: Classification,
    pub verify: bool,
}

type Result<T> = std::result::Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Context {
    fn api(&self) -> Herdr {
        Herdr::new(self.process.herdr_bin(), self.process.env.get("WATCHDOG_SESSION").map(str::to_string))
    }
    fn root(&self) -> StateRoot {
        self.process.state_root()
    }
    pub fn leader(&self) -> Result<Binding> {
        let file = self.binding_file.as_ref().ok_or("Unbound · open with watchdog to review or send")?;
        link::linked_leader(file, &self.repo, &self.api()).map_err(error)
    }

    fn folder(&self, binding: &Binding) -> Option<String> {
        self.api().pane_get(&binding.pane).ok().and_then(|v| {
            v["pane"]
                .get("foreground_cwd")
                .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
                .or_else(|| v["pane"].get("cwd"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
    }

    fn integration(&self) -> Result<(String, String)> {
        let path = self.repo.join("AGENTS.md");
        let text = if path.exists() {
            String::from_utf8(disk::read_regular(&path, disk::MAX_READ).map_err(error)?).map_err(error)?
        } else {
            String::new()
        };
        let section = text
            .lines()
            .skip_while(|l| l.trim_end() != "## Dispatch")
            .skip(1)
            .take_while(|l| !l.starts_with("## "));
        let configured = section
            .filter_map(|l| l.strip_prefix("Branch de integração:"))
            .find_map(|l| l.trim().strip_prefix('`').and_then(|s| s.split('`').next()).map(str::to_string));
        let run = |args: &[&str]| git::git(&self.repo, args).map_err(|e| format!("Não foi possível ler a branch de integração: {e}"));
        let branch = match configured {
            Some(b) => b,
            None => run(&["symbolic-ref", "--short", "HEAD"])?,
        };
        let base = run(&["rev-parse", "--verify", &format!("refs/heads/{branch}^{{commit}}")])?;
        Ok((branch, base))
    }

    fn goal(&self, binding: &Binding, group: &Value) -> String {
        let all_here = group["members"]
            .as_array()
            .is_some_and(|m| !m.is_empty() && m.iter().all(|k| group["modes"][k.as_str().unwrap_or("")] == "here"));
        let action = if all_here { "Implementar nesta sessão" } else { "Concluir" };
        let execution = if all_here {
            "Implemente em worktree própria a partir da integração; integre com as mesmas checagens e avise \"Tn concluído\"."
        } else {
            "Implemente nesta sessão as tarefas com modo here, em worktree própria a partir da integração; despache um executor por tarefa com modo dispatch ou sem modo registrado. Integre com as mesmas checagens e avise \"Tn concluído\"."
        };
        let path = self.root().path().join(long_run::relative_path(&self.repo));
        let standard = self.process.root.as_ref().unwrap().join("docs/dispatch.md");
        let prefix = if matches!(binding.kind.as_str(), "codex" | "claude") { "/goal " } else { "" };
        format!("{prefix}{action} somente as tarefas do grupo do Watchdog em {}, acompanhadas no TODO.md de {}. Leia o padrão do dispatch {} e a seção ## Dispatch do AGENTS.md do projeto. {execution} Leia o modo por identidade no campo modes do grupo a cada atualização; siga os ponteiros de aceite e avise ao concluir ou bloquear o grupo.", path.display(), self.repo.display(), standard.display())
    }

    pub fn preview(&self, snapshot: &Snapshot, ids: &[String], mode: &str) -> Result<Offer> {
        if !matches!(mode, "dispatch" | "here" | "verify") {
            return Err("Modo de despacho inválido".into());
        }
        snapshot.assert_current().map_err(error)?;
        let binding = self.leader()?;
        let tasks = snapshot.selected(ids).map_err(error)?;
        if mode == "verify" {
            let prompt = format!("Verifique se estas tarefas do TODO.md estão realmente prontas: {}. Para cada uma, confira o Resumo/Aceite contra as evidências (commits, testes, issue no GitHub) e responda: pronta (com evidência) ou não pronta (o que falta). Se confirmar, atualize o TODO.md e a issue.", tasks.iter().map(|t| t.title.trim()).collect::<Vec<_>>().join("; "));
            return Ok(Offer {
                snapshot: snapshot.clone(),
                ids: ids.to_vec(),
                folder: self.folder(&binding),
                binding,
                prompt,
                mode: mode.into(),
                previous: None,
                group: Value::Null,
                new_base: false,
                classification: Classification {
                    classification: vec![],
                    warnings: vec![],
                },
                verify: true,
            });
        }
        let previous = long_run::record(&self.repo, &self.root()).map_err(error)?;
        let keys = previous
            .as_ref()
            .and_then(|v| v["members"].as_array())
            .map(|m| m.iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>())
            .unwrap_or_default();
        let old = long_run::members(snapshot, &keys);
        let restart = !old.is_empty() && old.iter().all(|t| t.is_some_and(|t| t.done));
        let mut members = if restart { vec![] } else { keys };
        let chosen: Vec<String> = tasks.iter().map(|t| long_run::identity(snapshot, t)).collect();
        if long_run::members(snapshot, &chosen).iter().any(Option::is_none) {
            return Err("A seleção contém uma tarefa ambígua no TODO.md".into());
        }
        let mut added = vec![];
        for (task, key) in tasks.iter().zip(chosen) {
            if !members.contains(&key) {
                members.push(key);
                added.push(*task);
            }
        }
        let mut group = previous.clone().unwrap_or_else(|| json!({}));
        group["members"] = json!(members);
        let ended = group["notices"]["ended"].is_object();
        let map = group.as_object_mut().unwrap();
        if ended {
            map.shift_remove("notices");
            map.shift_remove("goal");
        }
        if restart {
            for field in ["base", "integration_branch", "goal", "modes"] {
                map.shift_remove(field);
            }
        }
        let mut modes = group.get("modes").cloned().unwrap_or_else(|| json!({}));
        for task in &added {
            modes[long_run::identity(snapshot, task)] = json!(mode);
        }
        group["modes"] = modes;
        let new_base = group.get("base").is_none();
        // Verify Leader does not need a Git repo or alter a group.
        if new_base {
            let (branch, base) = self.integration()?;
            group["integration_branch"] = json!(branch);
            group["base"] = json!(base);
        }
        let prompt = if !restart
            && !ended
            && previous
                .as_ref()
                .is_some_and(|v| v["goal"]["kind"] == binding.kind && v["goal"]["session"] == binding.session)
        {
            format!(
                "Grupo atualizado: {}",
                if added.is_empty() {
                    "nenhuma tarefa nova.".to_string()
                } else {
                    added.iter().map(|t| format!("+{}", t.title)).collect::<Vec<_>>().join(", ")
                }
            )
        } else {
            self.goal(&binding, &group)
        };
        let folder = self.folder(&binding);
        Ok(Offer {
            snapshot: snapshot.clone(),
            ids: ids.to_vec(),
            binding,
            folder,
            prompt,
            mode: mode.into(),
            previous,
            group,
            new_base,
            classification: Classification {
                classification: dispatch_preview::classify(snapshot, ids).map_err(error)?,
                warnings: dispatch_preview::warnings(&self.repo),
            },
            verify: false,
        })
    }

    pub fn deliver(&self, offer: &Offer, allow_blocked: bool) -> Result<String> {
        let root = self.root();
        let _guard = locked(&self.repo, &root).map_err(error)?;
        offer.snapshot.assert_current().map_err(error)?;
        offer.snapshot.selected(&offer.ids).map_err(error)?;
        let live = self.leader()?;
        if live.pane != offer.binding.pane {
            return Err("O pane do líder mudou; confira uma nova prévia antes de despachar".into());
        }
        if offer.verify {
            return self
                .send(&live.pane, &offer.prompt, None)
                .map(|_| format!("Pedido de verificação enviado à sessão principal ({} tarefa(s))", offer.ids.len()));
        }
        if dispatch_preview::blocked(&offer.classification) && !allow_blocked {
            return Err("Nenhuma tarefa livre; escolha incluir, cancelar ou mandar assim mesmo".into());
        }
        if long_run::record(&self.repo, &root).map_err(error)? != offer.previous {
            return Err("O grupo mudou; confira uma nova prévia antes de despachar".into());
        }
        let fresh;
        let offer = if (live.kind.as_str(), live.session.as_str()) != (offer.binding.kind.as_str(), offer.binding.session.as_str()) {
            fresh = self.preview(&offer.snapshot, &offer.ids, &offer.mode)?;
            &fresh
        } else {
            offer
        };
        if offer.new_base {
            let (branch, base) = self.integration()?;
            if offer.group["integration_branch"] != branch || offer.group["base"] != base {
                return Err("A integração mudou; confira uma nova prévia antes de despachar".into());
            }
        }
        let mut staged = offer.group.clone();
        if offer.previous.as_ref().is_some_and(|v| v["notices"]["ended"].is_object()) {
            staged["notices"] = offer.previous.as_ref().unwrap()["notices"].clone();
        }
        long_run::store_record(&self.repo, &root, &staged).map_err(error)?;
        let mut state = offer.group.clone();
        state["goal"] = json!({"kind": live.kind, "account": live.account, "session": live.session});
        let callback = json!({"path": root.path().join(long_run::relative_path(&self.repo)), "expected": staged, "value": state});
        self.send(&live.pane, &offer.prompt, Some(callback))?;
        long_run::store_record(&self.repo, &root, &state).map_err(error)?;
        Ok(format!("Despacho enviado · grupo com {} tarefa(s)", state["members"].as_array().unwrap().len()))
    }

    pub(crate) fn send(&self, pane: &str, text: &str, callback: Option<Value>) -> Result<()> {
        watchdog_entrega::send_confirming(
            &Entrega::from_process(&self.process),
            pane,
            text,
            self.process.env.get("WATCHDOG_SESSION"),
            &SendOptions::default(),
            callback,
        )
        .map(|_| ())
        .map_err(|e| match e {
            SendError::Pending(m) => format!("Despacho guardado; aguarde a confirmação, sem reenviar. {m}"),
            SendError::Failed(m) => m,
        })
    }
}
