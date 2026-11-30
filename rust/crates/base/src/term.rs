//! Largura do terminal de stdout, como `shutil.get_terminal_size()` do Python.

/// `columns_env` e o valor ja lido de `COLUMNS` (quem chama decide de onde vem).
pub fn columns(columns_env: Option<&str>) -> usize {
    if let Some(n) = columns_env.and_then(|c| c.trim().parse::<usize>().ok()).filter(|n| *n > 0) {
        return n;
    }
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut size) } == 0 && size.ws_col > 0 {
        return size.ws_col as usize;
    }
    80
}
