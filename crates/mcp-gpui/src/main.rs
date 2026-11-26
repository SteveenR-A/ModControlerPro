use std::sync::Arc;

fn parse_initial_nxm(args: impl IntoIterator<Item = String>) -> Option<String> {
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--nxm" {
            if let Some(url) = iter.next() {
                if url.to_ascii_lowercase().starts_with("nxm://") {
                    return Some(url);
                }
            }
        } else if let Some(url) = arg.strip_prefix("--nxm=") {
            if url.to_ascii_lowercase().starts_with("nxm://") {
                return Some(url.to_string());
            }
        } else if arg.to_ascii_lowercase().starts_with("nxm://") {
            return Some(arg);
        }
    }
    None
}

fn main() {
    let initial_nxm = parse_initial_nxm(std::env::args());

    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("No se pudo iniciar el runtime Tokio"),
    );

    let core = mcp_core::AppCore::initialize_default()
        .expect("No se pudo inicializar el motor de Mod Controler Pro");

    mcp_gpui::views::app::run_app(core, runtime, initial_nxm);
}
