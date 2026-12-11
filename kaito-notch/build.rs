fn main() {
    embed_resource::compile("kaito.rc", embed_resource::NONE).manifest_optional().unwrap(); // exe icon
    let cfg = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/menu.slint", cfg).expect("ui/menu.slint");
}
