use meshine_runtime::bridge::Session;
use serde_json::{Value, json};

#[test]
fn counter_trace() {
    let mut session = Session::new();
    let load = json!({"op":"load","yaml":include_str!("../../examples/runtime/counter.yaml")});
    let trace: Vec<(Value, Value)> =
        serde_json::from_str(include_str!("../fixtures/counter.json")).unwrap();
    session.send(&load.to_string());
    for (command, expected) in trace {
        let response: Value = serde_json::from_str(&session.send(&command.to_string())).unwrap();
        if expected.is_string() {
            assert_eq!(response, json!({"error":expected}));
        } else {
            assert_eq!(response, json!({"tree":expected,"calls":[],"writes":[]}));
        }
    }
}

fn send(session: &mut Session, command: Value) -> Value {
    serde_json::from_str(&session.send(&command.to_string())).unwrap()
}

#[test]
fn unsupported_payloads_finish_the_request_and_allow_retry() {
    let mut session = Session::new();
    let load = json!({"op":"load","yaml":include_str!("../../examples/runtime/directory.yaml"),
        "grants":{"files":{"service":{"id":"files/1","methods":{"list":{"args":["string","integer"],"result":"object"}}},"snapshot":{}}}});
    assert!(send(&mut session, load).get("tree").is_some());
    for next in [Value::Null, json!(1.5), json!(20.0)] {
        let click = send(&mut session, json!({"op":"click","id":"home"}));
        let id = &click["calls"][0]["id"];
        let failed = send(
            &mut session,
            json!({"op":"finish_call","id":id,"result":{"Ok":{"next":next}}}),
        );
        assert_eq!(
            failed["tree"]["Column"][2]["Text"],
            "Unsupported method result"
        );
        assert_eq!(send(&mut session, json!({"op":"render"})), failed);
    }
}

#[test]
fn malformed_write_completion_requires_a_fresh_sample() {
    let mut session = Session::new();
    let load = json!({"op":"load","yaml":include_str!("../../examples/runtime/volume.yaml"),
        "grants":{"audio":{"service":{"id":"audio/1","properties":{"volume":{"type":"integer","writable":true}}},"snapshot":{"volume":20}}}});
    send(&mut session, load);
    send(
        &mut session,
        json!({"op":"observe","model":"audio.volume","value":20,"revision":4}),
    );
    let edit = send(
        &mut session,
        json!({"op":"edit","model":"audio.volume","value":30}),
    );
    let result = send(
        &mut session,
        json!({"op":"finish_write","id":edit["writes"][0]["id"],"result":{"Ok":[30,null]}}),
    );
    assert_eq!(result["tree"]["Column"][0]["Slider"]["status"], "Stale");
}

#[test]
fn invalid_samples_disable_edits() {
    let mut session = Session::new();
    let load = json!({"op":"load","yaml":include_str!("../../examples/runtime/volume.yaml"),
        "grants":{"audio":{"service":{"id":"audio/1","properties":{"volume":{"type":"integer","writable":true}}},"snapshot":{"volume":20}}}});
    send(&mut session, load);
    send(
        &mut session,
        json!({"op":"observe","model":"audio.volume","value":20,"revision":4}),
    );
    let err = send(
        &mut session,
        json!({"op":"observe","model":"audio.volume","value":20.5,"revision":5}),
    );
    assert!(err.get("error").is_some());
    let view = send(&mut session, json!({"op":"render"}));
    assert_eq!(view["tree"]["Column"][0]["Slider"]["status"], "Stale");
}

#[test]
fn property_requests_track_revisions_restarts_and_late_replies() {
    let mut s = Session::new();
    let yaml = include_str!("../../examples/runtime/volume.yaml");
    let service: Value =
        serde_yaml_ng::from_str(include_str!("../../examples/runtime/audio.service.yaml")).unwrap();
    send(
        &mut s,
        json!({"op":"load","yaml":yaml,"grants":{"audio":{"service":service,"snapshot":{"volume":0}}}}),
    );
    let poll = json!({"op":"poll_property","model":"audio.volume"});
    let edit = |value| json!({"op":"edit","model":"audio.volume","value":value});
    let finish = |id: Value, result: Value| json!({"op":"finish_property","id":id,"result":result});
    let request = |response: Value| response["properties"][0]["id"].clone();
    let first = request(send(&mut s, poll.clone()));
    assert!(send(&mut s, poll.clone()).get("properties").is_none());
    let sample = json!({"epoch":"a","value":25,"revision":4});
    send(&mut s, finish(first, sample.clone()));
    let late = request(send(&mut s, poll.clone()));
    let write = send(&mut s, edit(50));
    assert_eq!(write["writes"], json!([]));
    assert_eq!(
        write["properties"][0]["payload"],
        json!({"epoch":"a","base_revision":4,"value":50})
    );
    send(&mut s, edit(80));
    assert_eq!(
        send(&mut s, finish(late, Value::Null))["tree"]["Column"][1]["Text"],
        "Volume: 80%"
    );
    let next = send(
        &mut s,
        finish(request(write), json!({"epoch":"a","value":50,"revision":5})),
    );
    assert_eq!(next["properties"][0]["payload"]["base_revision"], 5);
    let conflict = send(
        &mut s,
        finish(
            request(next),
            json!({"epoch":"a","value":30,"revision":6,"conflict":true}),
        ),
    );
    assert_eq!(conflict["tree"]["Column"][1]["Text"], "Volume: 30%");
    assert!(conflict.get("properties").is_none());
    let write = request(send(&mut s, edit(10)));
    send(&mut s, edit(20));
    let restart = send(
        &mut s,
        finish(
            write,
            json!({"epoch":"b","revision":1,"value":40,"conflict":true}),
        ),
    );
    assert_eq!(restart["tree"]["Column"][1]["Text"], "Volume: 40%");
    assert!(restart.get("properties").is_none());
    let write = send(&mut s, edit(90));
    assert_eq!(write["properties"][0]["payload"]["epoch"], "b");
    let failed = send(&mut s, finish(request(write), Value::Null));
    assert_eq!(failed["tree"]["Column"][0]["Slider"]["status"], "Stale");
    let late = request(send(&mut s, poll));
    send(&mut s, json!({"op":"disconnect","model":"audio.volume"}));
    assert_eq!(send(&mut s, finish(late, sample)), failed);
}

#[test]
fn only_approved_providers_supply_routes() {
    let mut s = Session::new();
    let mut load: Value =
        serde_json::from_str(include_str!("../../integration/properties/load.json")).unwrap();
    let provider = json!({"capability":"sound","service":{"id":"io.meshine.audio/1","properties":{"volume":{"type":"integer","min":0,"max":100,"writable":true}}},"routes":{"volume":"org.example.sound.volume.property"}});
    let future = json!({"capability":"lights","service":{"id":"lights/9"},"stream":true});
    load["providers"] = json!([provider]);
    assert_eq!(send(&mut s, load.clone())["error"], "Request access first");
    let access = json!({"op":"request_access","id":"controls","capabilities":[
        {"id":"controls","enabled":true,"manifest":true,"requires":["sound"],"key_exchange":"com.untrusted.key.exchange"},
        {"id":"sound","enabled":true,"key_exchange":"org.example.sound.key.exchange"},
    ]});
    assert_eq!(
        send(&mut s, access.clone()),
        json!({"access":{"capability":"sound","key_exchange":"org.example.sound.key.exchange",
            "describe":"org.example.sound.runtime.describe"}})
    );
    load["bundle"]["providers"] = json!([provider]);
    load["bundle"]["routes"] = json!({"output.volume":"untrusted"});
    let mut wrong = provider.clone();
    wrong["service"]["id"] = json!("io.meshine.audio/2");
    let mut outside = provider.clone();
    outside["routes"]["volume"] = json!("org.example.soundtrack.volume.property");
    for providers in [
        json!([]),
        json!([wrong]),
        json!([outside]),
        json!([provider, provider]),
    ] {
        load["providers"] = providers;
        assert!(send(&mut s, load.clone())["error"].is_string());
    }
    load["providers"] = json!([future, provider]);
    let response = send(&mut s, load);
    assert_eq!(
        response["routes"],
        json!({"output.volume":{"capability":"sound","route":"org.example.sound.volume.property"}})
    );
    assert_eq!(response["tree"]["Slider"]["status"], "Stale");
    assert_eq!(response["properties_ready"], false);
    for (sample, ready) in [
        (json!({"epoch":"a"}), false),
        (json!({"epoch":"a","revision":1,"value":0}), true),
    ] {
        let poll = send(
            &mut s,
            json!({"op":"poll_property","model":"output.volume"}),
        );
        let done = send(
            &mut s,
            json!({"op":"finish_property","id":poll["properties"][0]["id"],"result":sample}),
        );
        assert_eq!(done["properties_ready"], ready);
    }

    // Every later check must resolve to the same provider.
    assert!(send(&mut s, access.clone())["access"].is_object());
    for (index, field, value) in [
        (0, "enabled", json!(false)),
        (0, "requires", json!(["sound", "files"])),
        (1, "enabled", json!(false)),
        (1, "manifest", json!(true)),
        (1, "key_exchange", json!("org.other.key.exchange")),
        (1, "key_exchange", json!(".key.exchange")),
    ] {
        let mut changed = access.clone();
        changed["capabilities"][index][field] = value;
        assert!(send(&mut s, changed)["error"].is_string(), "{field}");
    }
}

#[test]
fn an_app_that_requires_nothing_needs_no_provider() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/local.json")).unwrap();
    let open = |requires: Value, uses: Value| {
        let mut s = Session::new();
        let mut capabilities = fixture["capabilities"].clone();
        capabilities[0]["requires"] = requires;
        let mut bundle = fixture["manifest"].clone();
        bundle["uses"] = uses;
        let access = send(
            &mut s,
            json!({"op":"request_access","id":fixture["id"],"capabilities":capabilities}),
        );
        assert_eq!(access, json!({"access":null}));
        send(
            &mut s,
            json!({"op":"load_bundle","id":fixture["id"],"bundle":bundle,"providers":[]}),
        )
    };
    for requires in [Value::Null, json!([])] {
        let loaded = open(requires, json!({}));
        assert_eq!(loaded["routes"], json!({}));
        assert_eq!(loaded["writable"], false);
        assert_eq!(loaded["properties_ready"], true);
    }
    assert!(open(json!([]), json!({"room":"org.example.climate/1"}))["error"].is_string());
}

#[test]
fn read_only_services_poll_one_snapshot() {
    let mut s = Session::new();
    let fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/status.json")).unwrap();
    send(
        &mut s,
        json!({"op":"request_access","id":fixture["id"],"capabilities":fixture["capabilities"]}),
    );
    let load = |provider: Value| json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":[provider]});
    let provider = &fixture["catalog"][0];
    let mut outside = provider.clone();
    outside["snapshot"] = json!("org.other.status.snapshot");
    let mut write = provider.clone();
    write["snapshot"] = json!("org.example.climate.target.property");
    let mut writable = provider.clone();
    writable["service"]["properties"]["rooms"]["writable"] = json!(true);
    for provider in [outside, write, writable] {
        assert!(send(&mut s, load(provider))["error"].is_string());
    }
    let loaded = send(&mut s, load(provider.clone()));
    assert_eq!(loaded["writable"], false);
    assert_eq!(loaded["properties_ready"], false);
    assert_eq!(
        loaded["routes"]["building"]["route"],
        "org.example.climate.status.snapshot"
    );
    let poll = json!({"op":"poll_property","model":"building"});
    let finish =
        |id: &Value, result: Value| json!({"op":"finish_property","id":id,"result":result});
    let first = send(&mut s, poll.clone());
    assert!(send(&mut s, poll.clone()).get("properties").is_none());
    let first = &first["properties"][0]["id"];
    let partial = send(&mut s, finish(first, json!({"occupied":true})));
    assert_eq!(partial["properties_ready"], false);

    let next = send(&mut s, poll.clone());
    let next = &next["properties"][0]["id"];
    let late = send(&mut s, finish(first, fixture["sample"].clone()));
    assert_eq!(late["properties_ready"], false);
    let ready = send(&mut s, finish(next, fixture["sample"].clone()));
    assert_eq!(ready["properties_ready"], true);
    assert_eq!(
        ready["tree"]["Column"][1]["Keyed"]["child"]["Text"],
        "Lab: 21"
    );

    let lost = send(&mut s, poll);
    let lost = send(&mut s, finish(&lost["properties"][0]["id"], Value::Null));
    assert_eq!(lost["properties_ready"], false);
}

fn climate(body: Value, provider: Value) -> (Session, Value) {
    let mut s = Session::new();
    let mut fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/app.json")).unwrap();
    fixture["manifest"]["screens"]["main"]["body"] = body;
    let mut entry = json!({"capability":"climate"});
    entry
        .as_object_mut()
        .unwrap()
        .extend(provider.as_object().unwrap().clone());
    send(
        &mut s,
        json!({"op":"request_access","id":fixture["id"],"capabilities":fixture["capabilities"]}),
    );
    let loaded = send(
        &mut s,
        json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":[entry]}),
    );
    (s, loaded)
}

fn reading(s: &mut Session, model: &str, result: Value) -> Value {
    let poll = send(s, json!({"op":"poll_property","model":model}));
    send(
        s,
        json!({"op":"finish_property","id":poll["properties"][0]["id"],"result":result}),
    )
}

#[test]
fn displayed_writable_properties_are_read_before_the_screen_is_ready() {
    let property = json!({"type":"integer","writable":true,"min":0,"max":100});
    let provider = json!({
        "service":{"id":"org.example.climate/1","properties":{"target":property,"fan":property,"unused":property}},
        "routes":{"target":"org.example.climate.target.property","fan":"org.example.climate.fan.property","unused":"org.example.climate.unused.property"}
    });
    let text = json!({"type":"text","text":"Fan: {{ room.fan }}%"});
    let slider = json!({"type":"slider","model":"room.target","min":0,"max":100});
    let (mut s, loaded) = climate(
        json!({"type":"column","children":[slider, text]}),
        provider.clone(),
    );
    assert_eq!(loaded["routes"].as_object().unwrap().len(), 2);
    assert_eq!(loaded["writable"], true);
    let sample = json!({"epoch":"a","revision":1,"value":40});
    let partial = reading(&mut s, "room.target", sample.clone());
    assert_eq!(partial["properties_ready"], false);
    let ready = reading(&mut s, "room.fan", sample);
    assert_eq!(ready["properties_ready"], true);
    assert_eq!(ready["tree"]["Column"][1]["Text"], "Fan: 40%");

    let (_, loaded) = climate(text, provider);
    assert_eq!(loaded["routes"].as_object().unwrap().len(), 1);
    assert_eq!(loaded["writable"], false);
}

#[test]
fn object_fields_wait_for_the_first_snapshot() {
    let (mut s, loaded) = climate(
        json!({"type":"text","text":"{{ room.info.name }}"}),
        json!({
            "service":{"id":"org.example.climate/1","properties":{"info":{"type":"object"}}},
            "snapshot":"org.example.climate.info.snapshot"
        }),
    );
    assert_eq!(loaded["properties_ready"], false);
    let ready = reading(&mut s, "room", json!({"info":{"name":"Lab"}}));
    assert_eq!(ready["properties_ready"], true);
    assert_eq!(ready["tree"]["Text"], "Lab");
}
