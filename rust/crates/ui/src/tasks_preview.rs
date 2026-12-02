//! Send preview: render exactly the offer returned by Despacho.
use ratatui::text::Line;
use watchdog_despacho::selection::Offer;
use watchdog_todo::dispatch_preview;

pub fn rows(offer: &Offer) -> Vec<Line<'static>> {
    let mut lines = vec![];
    lines.push(Line::from(if offer.verify {
        "Verify Leader · pedir verificação ao líder"
    } else {
        "Confirmar despacho"
    }));
    lines.push(Line::from(format!("Pane do líder: {}", offer.binding.pane)));
    lines.push(Line::from(format!("Harness: {}", offer.binding.kind)));
    lines.push(Line::from(format!("Pasta: {}", offer.folder.as_deref().unwrap_or("não informada pelo Herdr"))));
    if !offer.verify {
        lines.push(Line::from(if offer.mode == "here" { "Implementar aqui" } else { "Despachar" }));
        lines.extend(
            dispatch_preview::rows(&offer.classification)
                .into_iter()
                .map(|(s, _)| Line::from(crate::picker::printable(&s))),
        );
    }
    lines.push(Line::from(""));
    lines.extend(offer.prompt.lines().map(|s| Line::from(crate::picker::printable(s))));
    lines.push(Line::from("Enter: confirmar · Esc: cancelar · j/k: rolar"));
    if !offer.verify && dispatch_preview::blocked(&offer.classification) {
        lines.push(Line::from("!: mandar assim mesmo · i: incluir dependências"));
    }
    lines
}
