//! `mtg-proxy-printer`: the app, or a command when the first argument names one.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = if mtg_proxy_printer::cli::is_command(&args) {
        mtg_proxy_printer::cli::run(&args)
    } else {
        mtg_proxy_printer::app::run(args.first().map(std::path::PathBuf::from))
    };
    std::process::exit(code);
}
