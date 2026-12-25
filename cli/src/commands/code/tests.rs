use super::*;

#[test]
fn parses_specified_routes() {
    let model = Model::parse("openrouter/mistralai/z-ai/glm-5.4/high").unwrap();
    assert_eq!(model.router.as_deref(), Some("openrouter"));
    assert_eq!(model.provider, "mistralai");
    assert_eq!(model.model, "z-ai/glm-5.4");
    assert_eq!(model.reasoning, "high");
    assert_eq!(model.short_name(), "glm-5.4");

    let model = Model::parse("openrouter/openai/openai/gpt-6.1-sol/high").unwrap();
    assert_eq!(model.provider, "openai");
    assert_eq!(model.model, "openai/gpt-6.1-sol");

    let model = Model::parse("openai/gpt-6.1-sol/high").unwrap();
    assert_eq!(model.router, None);
    assert_eq!(model.provider, "openai");
    assert_eq!(model.model, "gpt-6.1-sol");
    assert_eq!(model.reasoning, "high");
}

#[test]
fn rejects_incomplete_or_unsupported_routes() {
    for route in [
        "",
        "openrouter/z-ai/glm-5.4/high",
        "other/model/high",
        "openai//high",
        "openai/../high",
        "openai/model/high/extra",
    ] {
        assert!(Model::parse(route).is_err(), "{route}");
    }
}

#[test]
fn appends_output_suffix_without_replacing_yaml_extension() {
    assert_eq!(
        appended_path(Path::new("wip.yml"), ".cp.md"),
        PathBuf::from("wip.yml.cp.md")
    );
}
