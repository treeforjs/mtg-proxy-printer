//! `magiccraft`: the app, or a command when the first argument names one.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = if magiccraft::cli::is_command(&args) {
        magiccraft::cli::run(&args)
    } else {
        magiccraft::app::run(args.iter().map(std::path::PathBuf::from).collect())
    };
    std::process::exit(code);
}
