use super::*;
use serde_json::json;

fn as_json(rules: &Specifiers) -> Value {
    Value::Object(
        rules
            .iter()
            .map(|(key, url)| (key.clone(), json!(url.as_ref().map(Url::as_str))))
            .collect(),
    )
}

#[derive(Default)]
struct Checks {
    parsed: usize,
    resolved: usize,
    failures: Vec<String>,
}

// Inherit fields down the unmodified WPT data tree as test-helper.js does.
// This checks the parser and resolver directly without an iframe harness.
impl Checks {
    fn visit(&mut self, node: &Value, parent: &Value, path: &str) {
        let mut row = parent.clone();
        for (key, value) in node.as_object().unwrap() {
            if key != "tests" {
                row[key] = value.clone();
            }
        }
        if let Some(children) = node["tests"].as_object() {
            for (name, child) in children {
                self.visit(child, &row, &format!("{path} / {name}"));
            }
            return;
        }
        let base = row["importMapBaseURL"].as_str().unwrap();
        let source = row["importMap"].to_string();
        let input = row["importMap"].as_str().unwrap_or(&source);
        let rules = Rules::parse(input, base);
        if let Some(expected) = row.get("expectedParsedImportMap") {
            self.parsed += 1;
            let actual = rules.as_ref().map_or(Value::Null, |rules| {
                let scopes = Value::Object(
                    rules
                        .scopes
                        .iter()
                        .map(|(k, v)| (k.clone(), as_json(v)))
                        .collect(),
                );
                json!({"scopes":scopes,"imports":as_json(&rules.imports)})
            });
            if actual != *expected {
                self.failures
                    .push(format!("{path}: got {actual}, expected {expected}"));
            }
        }
        if let Some(expected) = row["expectedResults"].as_object() {
            let mut maps = ImportMaps::default();
            maps.merge(rules.unwrap());
            let referrer = row["baseURL"].as_str().unwrap();
            for (spec, url) in expected {
                self.resolved += 1;
                let result = maps.resolve(spec, referrer).ok().map(String::from);
                if result.as_deref() != url.as_str() {
                    self.failures
                        .push(format!("{path}: {spec:?} got {result:?}, expected {url}"));
                }
            }
        }
    }
}

#[test]
fn upstream_import_map_data() {
    let mut checks = Checks::default();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/upstream/import-maps/data-driven/resources");
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "json") {
            let data = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            checks.visit(
                &data,
                &json!({}),
                path.file_name().unwrap().to_str().unwrap(),
            );
        }
    }
    assert!(checks.failures.is_empty(), "{}", checks.failures.join("\n"));
    assert_eq!((checks.parsed, checks.resolved), (56, 228));
}

#[test]
fn rejected_maps_leave_prior_rules_and_resolved_prefixes_intact() {
    let base = "https://example.org/app/main.js";
    let mut maps = ImportMaps::default();
    maps.merge(Rules::parse(r#"{"imports":{"pkg/":"./vendor/"}}"#, base).unwrap());
    assert_eq!(maps.resolve("pkg/a", base).unwrap().path(), "/app/vendor/a");
    for source in [
        r#"{"imports":{"pkg/a":"./new"},"integrity":[]}"#,
        r#"{"imports":{"pkg/a":"./new"},"scopes":{"./":false}}"#,
    ] {
        assert!(
            matches!(Rules::parse(source,base),Err(e) if e.as_native().is_some_and(|e|e.is_type()))
        );
    }
    assert!(matches!(Rules::parse("{",base),Err(e) if e.as_native().is_some_and(|e|e.is_syntax())));
    maps.merge(
        Rules::parse(
            r#"{
        "imports":{"pkg/a":"./changed","pkg/b":"./b"},
        "scopes":{"./":{"pkg/":"./override/"},"/other/":{"pkg/":"./alt/"}}
    }"#,
            base,
        )
        .unwrap(),
    );
    assert_eq!(maps.resolve("pkg/a", base).unwrap().path(), "/app/vendor/a");
    assert_eq!(maps.resolve("pkg/b", base).unwrap().path(), "/app/b");
    assert_eq!(
        maps.resolve("pkg/a", "https://example.org/other/app.js")
            .unwrap()
            .path(),
        "/app/alt/a"
    );
}
