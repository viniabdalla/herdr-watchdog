//! O seletor (ratatui): as teclas, sem terminal. Spec #49, historia 3 (linha 49): Esc cancela antes de
//! qualquer mudanca; o modulo do seletor nem recebe o Herdr, entao nao ha como mutar.
use ratatui::crossterm::event::KeyCode;
use watchdog_ui::picker::{account_labels, conversation_step, layout_step, Step};

#[test]
fn escape_and_q_cancel_the_layout_choice_and_keep_the_selection() {
    for key in [KeyCode::Esc, KeyCode::Char('q')] {
        assert_eq!(layout_step(3, key), (3, Step::Cancel));
    }
}

#[test]
fn enter_applies_the_selected_layout_only() {
    assert_eq!(layout_step(4, KeyCode::Enter), (4, Step::Done));
    assert_eq!(layout_step(1, KeyCode::Char('3')), (3, Step::Continue));
}

#[test]
fn layout_selection_wraps_in_both_directions() {
    assert_eq!(layout_step(4, KeyCode::Down).0, 1);
    assert_eq!(layout_step(1, KeyCode::Up).0, 4);
    assert_eq!(layout_step(2, KeyCode::Char('j')).0, 3);
    assert_eq!(layout_step(2, KeyCode::Char('k')).0, 1);
}

#[test]
fn conversation_choice_cancels_with_escape_and_wraps() {
    assert_eq!(conversation_step(1, 3, KeyCode::Esc), (1, Step::Cancel));
    assert_eq!(conversation_step(2, 3, KeyCode::Down).0, 0);
    assert_eq!(conversation_step(0, 3, KeyCode::Up).0, 2);
    assert_eq!(conversation_step(1, 3, KeyCode::Enter), (1, Step::Done));
}

#[test]
fn account_labels_name_default_accounts_and_extend_collisions() {
    let home = std::path::Path::new("/home/v");
    let labels = account_labels(&["/home/v/.codex".into(), "/data/a/work".into(), "/data/b/work".into(), "/home/v/.claude".into()], home);
    assert_eq!(labels, ["Default account", "a/work", "b/work", "Default account"]);
}
