#[cfg(unix)]
use super::with_reply;
use super::{Peer, Value, json, note, server, tempdir};

#[test]
fn without_configuration_lookup_uses_only_local_words() {
    let tmp = tempdir().unwrap();
    let mut cmd = server(&tmp.path().join("demo"));
    cmd.env_remove("MEM_PICKER")
        .env_remove("MEM_EMBED")
        .env_remove("MEM_EMBED_SOCKET")
        .env("HOME", tmp.path());
    let mut p = Peer::start(cmd);
    let saved = p.call("remember", &note("blue paint"));
    assert_eq!(saved["embedded"], false);
    let found = p.call("find", &json!({"query":"paint","need":"colour"}));
    assert_eq!(found["memory"]["id"], saved["id"]);
    assert_eq!(found["retrieval"], "words");
    assert_eq!(found["picker"], "disabled");
    assert_eq!(found["calls"], json!([]));
}

#[test]
fn find_filters_sources_and_exposes_picker_failure() {
    let tmp = tempdir().unwrap();
    let mut cmd = server(&tmp.path().join("demo"));
    cmd.env("MEM_PICKER", r#"["missing-picker-executable"]"#);
    let mut p = Peer::start(cmd);
    let blue = note("파랑 물감");
    p.call("remember", &blue);
    let mut other = note("파랑 물감");
    other["subject"] = json!("other");
    p.call("remember", &other);
    let result = p.call(
        "find",
        &json!({"query":"파랑","need":"물감","subject":"demo"}),
    );
    assert_eq!(result["memory"]["id"], 1);
    assert_eq!(result["memory"]["source"], blue["source"]);
    assert_eq!(result["picker"], "unavailable");
    assert_eq!(result["retrieval"], "words");
    assert!(result["confidence"].is_number());
    assert_eq!(
        p.call("find", &json!({"query":"파랑","need":"물감","kind":"fact"}))["memory"],
        Value::Null
    );
}

#[test]
fn matching_only_the_requested_subject_is_not_an_answer() {
    let tmp = tempdir().unwrap();
    let mut p = Peer::start(server(&tmp.path().join("demo")));
    let subject = "museum restoration committee";
    let mut record = note("Museum restoration committee chose oak shelving");
    record["subject"] = json!(subject);
    p.call("remember", &record);
    let lookup = |topic: &str| json!({"subject":subject,"query":format!("{subject}: {topic}"),"need":"decision"});
    assert_eq!(p.call("find", &lookup("shelving"))["memory"]["id"], 1);
    assert_eq!(p.call("find", &lookup("parking"))["memory"], Value::Null);
}

#[test]
#[cfg(unix)]
fn moderate_similarity_without_support_abstains_instead_of_guessing() {
    let tmp = tempdir().unwrap();
    let database = tmp.path().join("trial");
    let mut axis = vec![0.0_f32; 1024];
    axis[0] = 1.0;
    let mut cmd = server(&database);
    with_reply(&mut cmd, "MEM_EMBED", &json!({"vec":axis}));
    let mut writer = Peer::start(cmd);
    for s in ["archived negatives", "outdoor bench"] {
        assert_eq!(writer.call("remember", &note(s))["embedded"], true);
    }
    drop(writer);
    axis[0] = 0.52;
    axis[1] = (1.0 - axis[0] * axis[0]).sqrt();
    let mut cmd = server(&database);
    with_reply(&mut cmd, "MEM_EMBED", &json!({"vec":axis}));
    let mut p = Peer::start(cmd);
    let out = p.call("find", &json!({"query":"library fees","need":"amount"}));
    assert_eq!(out["retrieval"], "hybrid");
    assert_eq!(out["memory"], Value::Null);
}
