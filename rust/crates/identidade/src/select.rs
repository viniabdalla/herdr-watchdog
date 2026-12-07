//! Escolha da conversa: nunca automatica quando ha mais de uma candidata
//! (ficha da Identidade; spec #49, Testing Decisions, linha 104).
use crate::{error::runtime, Binding, IdentityError};

#[derive(Debug, PartialEq)]
pub enum Selection {
    One(Binding),
    /// Mais de uma candidata: o chamador pede a escolha, nunca decide.
    ChoiceRequired(Vec<Binding>),
}

/// `bindings.select`: `thread` so vale sem `pane` (como no Python).
pub fn select(
    candidates: &[Binding],
    pane: Option<&str>,
    session: Option<&str>,
    thread: Option<&str>,
) -> Result<Selection, IdentityError> {
    let mut chosen: Vec<Binding> = candidates.to_vec();
    let pane = pane.filter(|p| !p.is_empty());
    if let Some(pane) = pane {
        chosen.retain(|b| b.pane == pane);
    }
    let identity = session.filter(|s| !s.is_empty()).or(if pane.is_none() { thread.filter(|t| !t.is_empty()) } else { None });
    if let Some(identity) = identity {
        chosen.retain(|b| b.session == identity);
    }
    match chosen.len() {
        0 => Err(runtime(
            "No verified conversation matches.",
        )),
        1 => Ok(Selection::One(chosen.remove(0))),
        _ => Ok(Selection::ChoiceRequired(chosen)),
    }
}

/// Add project comparison evidence without changing pane/session selection rules.
pub fn select_project(
    candidates: &[Binding], pane: Option<&str>, session: Option<&str>, thread: Option<&str>,
    repo: &std::path::Path, errors: &[String],
) -> Result<Selection, IdentityError> {
    select(candidates, pane, session, thread).map_err(|_| {
        let mut detail = format!("No verified conversation matches. Project paths compared: requested {}.", repo.display());
        if !errors.is_empty() {
            detail.push(' ');
            detail.push_str(&errors.join("; "));
        }
        runtime(detail)
    })
}
