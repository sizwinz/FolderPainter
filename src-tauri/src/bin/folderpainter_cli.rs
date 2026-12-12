fn main() {
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let code = folderpainter_lib::cli::run_dedicated_cli(&args);
    if code != 0 {
        std::process::exit(code);
    }
}
