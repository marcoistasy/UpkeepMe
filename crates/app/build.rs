fn main() {
    // Development builds keep Slint's element names, which the
    // keyboard tests use to find rows. Release builds leave them out.
    let debug_info = std::env::var("PROFILE").is_ok_and(|profile| profile != "release");
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug_info);
    slint_build::compile_with_config(".", config).unwrap();
}
