//! Argumentos de `watchdog kit …` na forma canonica (porta de `main` de
//! `leader_kit.py`). Tudo o que o `argparse` trataria de outro jeito (erro de uso, ajuda, abreviacao,
//! `--opcao=valor`, valor vazio ou que comeca com `-`, opcao repetida, escolha invalida) volta como `None`:
//! o Python responde e nada foi feito.
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub enum Kit {
    Abrir(Abrir),
    Fechar { repo: String, issue: i64, copia: String, comentario: String },
    Perguntar { repo: String, grupo: String, ticket: String, duvida: Option<String> },
    Desbloquear { repo: String, grupo: String, ticket: String },
    Listar { repo: String, grupo: Option<String> },
    Checar { repo: String, grupo: String, ticket: String, etapa: i64, resumo: String },
    Encerrar { repo: String, grupo: String, concluida: Vec<String>, bloqueada: Vec<String> },
}

#[derive(Debug, PartialEq)]
pub struct Abrir {
    pub repo: String,
    pub ticket: String,
    pub grupo: String,
    pub lider: String,
    pub workspace: String,
    pub leva: String,
    pub aceite: String,
    pub spec: String,
    pub depende: Vec<String>,
    pub capacidade: i64,
    pub session: Option<String>,
    pub revisor: Option<String>,
    pub base: Option<String>,
    pub fim: Option<String>,
    pub harness: Option<String>,
    pub modelo: Option<String>,
}

struct Flags {
    single: HashMap<&'static str, String>,
    many: HashMap<&'static str, Vec<String>>,
}

fn collect(args: &[String], single: &[&'static str], many: &[&'static str]) -> Option<Flags> {
    let mut flags = Flags { single: HashMap::new(), many: HashMap::new() };
    let mut i = 0;
    while i < args.len() {
        let name = args[i].strip_prefix("--")?;
        let value = args.get(i + 1)?;
        if value.is_empty() || value.starts_with('-') {
            return None;
        }
        if let Some(key) = single.iter().find(|k| **k == name) {
            if flags.single.insert(key, value.clone()).is_some() {
                return None;
            }
        } else if let Some(key) = many.iter().find(|k| **k == name) {
            flags.many.entry(key).or_default().push(value.clone());
        } else {
            return None;
        }
        i += 2;
    }
    Some(flags)
}

fn digits(value: &str) -> Option<i64> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

pub fn parse(args: &[String]) -> Option<Kit> {
    let (action, rest) = args.split_first()?;
    match action.as_str() {
        "abrir" => {
            let mut f = collect(rest, &["ticket", "grupo", "lider", "workspace", "leva", "aceite", "spec", "capacidade", "session", "revisor", "base", "fim", "harness", "modelo", "repo"], &["depende"])?;
            let mut take = |k: &str| f.single.remove(k);
            let capacidade = match take("capacidade") {
                Some(v) => digits(&v)?,
                None => 4,
            };
            let revisor = take("revisor");
            if revisor.as_deref().is_some_and(|v| v != "Standards" && v != "Spec") {
                return None;
            }
            let harness = take("harness");
            if harness.as_deref().is_some_and(|v| v != "codex" && v != "claude") {
                return None;
            }
            Some(Kit::Abrir(Abrir {
                ticket: take("ticket")?,
                grupo: take("grupo")?,
                lider: take("lider")?,
                workspace: take("workspace")?,
                leva: take("leva")?,
                aceite: take("aceite")?,
                spec: take("spec")?,
                depende: f.many.remove("depende").unwrap_or_default(),
                capacidade,
                session: take("session"),
                revisor,
                base: take("base"),
                fim: take("fim"),
                harness,
                modelo: take("modelo"),
                repo: take("repo")?,
            }))
        }
        "fechar" => {
            let mut f = collect(rest, &["repo", "issue", "copia", "comentario"], &[])?;
            Some(Kit::Fechar { repo: f.single.remove("repo")?, issue: digits(&f.single.remove("issue")?)?, copia: f.single.remove("copia")?, comentario: f.single.remove("comentario")? })
        }
        "perguntar" | "responder" => {
            let normalized: Vec<String> = rest.iter().map(|s| if s == "--tarefa" { "--ticket".into() } else { s.clone() }).collect();
            let allowed = if action == "perguntar" { vec!["repo", "grupo", "ticket", "duvida"] } else { vec!["repo", "grupo", "ticket"] };
            let mut f = collect(&normalized, &allowed, &[])?;
            let duvida = if action == "perguntar" { Some(f.single.remove("duvida")?) } else { None };
            Some(Kit::Perguntar { repo: f.single.remove("repo")?, grupo: f.single.remove("grupo")?, ticket: f.single.remove("ticket")?, duvida })
        }
        "desbloquear" => {
            let mut f = collect(rest, &["repo", "grupo", "ticket"], &[])?;
            Some(Kit::Desbloquear { repo: f.single.remove("repo")?, grupo: f.single.remove("grupo")?, ticket: f.single.remove("ticket")? })
        }
        "listar" => {
            let mut f = collect(rest, &["grupo", "repo"], &[])?;
            Some(Kit::Listar { repo: f.single.remove("repo")?, grupo: f.single.remove("grupo") })
        }
        "checar" => {
            let mut f = collect(rest, &["grupo", "ticket", "resumo", "etapa", "repo"], &[])?;
            let etapa = digits(&f.single.remove("etapa")?).filter(|e| (1..=3).contains(e))?;
            Some(Kit::Checar { repo: f.single.remove("repo")?, grupo: f.single.remove("grupo")?, ticket: f.single.remove("ticket")?, etapa, resumo: f.single.remove("resumo")? })
        }
        "encerrar" => {
            let mut f = collect(rest, &["grupo", "repo"], &["concluida", "bloqueada"])?;
            Some(Kit::Encerrar {
                repo: f.single.remove("repo")?,
                grupo: f.single.remove("grupo")?,
                concluida: f.many.remove("concluida").unwrap_or_default(),
                bloqueada: f.many.remove("bloqueada").unwrap_or_default(),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn canonical_forms_parse() {
        assert_eq!(parse(&a(&["listar", "--repo", "/p"])), Some(Kit::Listar { repo: "/p".into(), grupo: None }));
        let checar = parse(&a(&["checar", "--grupo", "g", "--ticket", "T1", "--resumo", "ok", "--etapa", "2", "--repo", "/p"]));
        assert!(matches!(checar, Some(Kit::Checar { etapa: 2, .. })));
        let encerrar = parse(&a(&["encerrar", "--grupo", "g", "--concluida", "T1|ok", "--concluida", "T2|ok", "--repo", "/p"]));
        assert!(matches!(encerrar, Some(Kit::Encerrar { ref concluida, .. }) if concluida.len() == 2));
    }

    #[test]
    fn anything_argparse_would_judge_differently_is_left_to_python() {
        for case in [
            vec!["listar"],
            vec!["listar", "--repo"],
            vec!["listar", "--repo=/p"],
            vec!["listar", "--rep", "/p"],
            vec!["listar", "--repo", "/p", "--repo", "/q"],
            vec!["listar", "--repo", "-x"],
            vec!["listar", "--repo", ""],
            vec!["checar", "--grupo", "g", "--ticket", "T", "--resumo", "r", "--etapa", "4", "--repo", "/p"],
            vec!["abrir", "--repo", "/p", "--revisor", "Other"],
            vec!["fechar", "--repo", "/p"],
            vec![],
        ] {
            assert_eq!(parse(&a(&case)), None, "{case:?}");
        }
    }
}
