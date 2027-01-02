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
    let catalog = |entries: Value| json!({"org.example.sound.runtime.describe":entries});
    load["providers"] = catalog(json!([provider]));
    assert_eq!(send(&mut s, load.clone())["error"], "Request access first");
    let access = json!({"op":"request_access","id":"controls","capabilities":[
        {"id":"controls","enabled":true,"manifest":true,"requires":["sound"],"key_exchange":"com.untrusted.key.exchange"},
        {"id":"sound","enabled":true,"key_exchange":"org.example.sound.key.exchange"},
    ]});
    assert_eq!(
        send(&mut s, access.clone()),
        json!({"access":[{"capability":"sound","key_exchange":"org.example.sound.key.exchange",
            "describe":"org.example.sound.runtime.describe","optional":false}]})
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
        load["providers"] = catalog(providers);
        assert!(send(&mut s, load.clone())["error"].is_string());
    }
    load["providers"] = catalog(json!([future, provider]));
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
    assert!(send(&mut s, access.clone())["access"].is_array());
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
        assert_eq!(access, json!({"access":[]}));
        send(
            &mut s,
            json!({"op":"load_bundle","id":fixture["id"],"bundle":bundle,"providers":{}}),
        )
    };
    for requires in [Value::Null, json!([])] {
        let loaded = open(requires, json!({}));
        assert_eq!(loaded["routes"], json!({}));
        assert_eq!(loaded["permission"], Value::Null);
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
    let load = |provider: Value| json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":{"org.example.climate.runtime.describe":[provider]}});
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
    assert_eq!(loaded["permission"], "read climate");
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
        json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":{"org.example.climate.runtime.describe":[entry]}}),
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
    assert_eq!(loaded["permission"], "read and change climate");
    let sample = json!({"epoch":"a","revision":1,"value":40});
    let partial = reading(&mut s, "room.target", sample.clone());
    assert_eq!(partial["properties_ready"], false);
    let ready = reading(&mut s, "room.fan", sample);
    assert_eq!(ready["properties_ready"], true);
    assert_eq!(ready["tree"]["Column"][1]["Text"], "Fan: 40%");

    let (_, loaded) = climate(text, provider);
    assert_eq!(loaded["routes"].as_object().unwrap().len(), 1);
    assert_eq!(loaded["permission"], "read climate");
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

#[test]
fn methods_reach_only_routes_the_screen_calls() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/vent.json")).unwrap();
    let open = |change: &dyn Fn(&mut Value)| {
        let mut s = Session::new();
        let mut provider = fixture["catalog"][0].clone();
        change(&mut provider);
        send(
            &mut s,
            json!({"op":"request_access","id":fixture["id"],"capabilities":fixture["capabilities"]}),
        );
        let loaded = send(
            &mut s,
            json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":{"org.example.climate.runtime.describe":[provider]}}),
        );
        (s, loaded)
    };
    let (mut s, loaded) = open(&|_| ());
    let methods = loaded["methods"].as_object().unwrap();
    assert_eq!(
        methods.keys().collect::<Vec<_>>(),
        ["vent.close", "vent.open"]
    );
    assert_eq!(
        methods["vent.open"]["route"],
        "org.example.climate.vent.open.method"
    );
    for route in [
        json!("org.example.other.open.method"),
        json!("org.example.climate.target.property"),
        Value::Null,
    ] {
        let (_, refused) = open(&|provider| provider["methods"]["open"] = route.clone());
        assert!(refused["error"].is_string(), "{route}");
    }
    let (_, missing) = open(&|provider| {
        provider["methods"].as_object_mut().unwrap().remove("open");
    });
    assert!(missing["error"].is_string());

    let poll = send(&mut s, json!({"op":"poll_property","model":"vent"}));
    let id = &poll["properties"][0]["id"];
    send(
        &mut s,
        json!({"op":"finish_property","id":id,"result":{"open":false}}),
    );
    let click = json!({"op":"click","id":"open"});
    let button = |response: &Value| response["tree"]["Column"][0]["Button"].clone();
    let started = send(&mut s, click.clone());
    assert_eq!(started["calls"][0]["args"], json!([50]));
    assert_eq!(button(&started)["status"], "Pending");
    assert!(send(&mut s, click.clone())["error"].is_string());
    let finish = |id: &Value, result: Value| json!({"op":"finish_call","id":id,"result":result});
    let failed = send(
        &mut s,
        finish(&started["calls"][0]["id"], json!({"Err":"Jammed"})),
    );
    assert_eq!(button(&failed)["status"]["Error"], "Jammed");
    let again = send(&mut s, click);
    // A late reply to the first call changes nothing.
    let late = send(
        &mut s,
        finish(&started["calls"][0]["id"], json!({"Ok":null})),
    );
    assert_eq!(button(&late)["status"], "Pending");
    let done = send(&mut s, finish(&again["calls"][0]["id"], json!({"Ok":null})));
    assert_eq!(button(&done).get("status"), None);
}

fn open_vent(body: Value, change: impl Fn(&mut Value)) -> (Session, Value) {
    let mut fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/vent.json")).unwrap();
    fixture["manifest"]["screens"]["main"]["body"] = body;
    change(&mut fixture["catalog"][0]);
    let mut s = Session::new();
    send(
        &mut s,
        json!({"op":"request_access","id":fixture["id"],"capabilities":fixture["capabilities"]}),
    );
    let loaded = send(
        &mut s,
        json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":{"org.example.climate.runtime.describe":fixture["catalog"]}}),
    );
    (s, loaded)
}

#[test]
fn only_services_the_screen_reads_are_polled() {
    let act = json!({"type":"button","id":"open","text":"Open","on":{"click":"vent.open(50)"}});
    let (_, loaded) = open_vent(act, |_| ());
    assert_eq!(loaded["permission"], "run climate actions");
    assert_eq!(loaded["routes"], json!({}));
    assert_eq!(loaded["properties_ready"], true);
    assert_eq!(loaded["tree"]["Button"]["text"], "Open");
    // Fields of an object are unknown while loading but still count as a read.
    let text = json!({"type":"text","text":"{{ vent.info.name }}"});
    let (_, loaded) = open_vent(text, |provider| {
        provider["service"]["properties"] = json!({"info":{"type":"object"}});
    });
    assert_eq!(loaded["permission"], "read climate");
    assert!(loaded["routes"]["vent"].is_object());
}

#[test]
fn a_finished_action_outdates_earlier_reads_and_hidden_failures() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/vent.json")).unwrap();
    let body = fixture["manifest"]["screens"]["main"]["body"].clone();
    let (mut s, _) = open_vent(body, |_| ());
    let poll = json!({"op":"poll_property","model":"vent"});
    let read =
        |id: &Value, open: bool| json!({"op":"finish_property","id":id,"result":{"open":open}});
    let request = send(&mut s, poll.clone())["properties"][0]["id"].clone();
    send(&mut s, read(&request, false));
    let early = send(&mut s, poll.clone())["properties"][0]["id"].clone();
    let call = send(&mut s, json!({"op":"click","id":"open"}))["calls"][0]["id"].clone();
    // The action took effect, although its answer was lost.
    send(
        &mut s,
        json!({"op":"finish_call","id":call,"result":{"Err":"Timed out"}}),
    );
    let fresh = send(&mut s, poll.clone())["properties"][0]["id"].clone();
    assert!(fresh.is_u64());
    let shown = send(&mut s, read(&fresh, true));
    assert_eq!(shown["tree"]["Column"][0]["Button"]["text"], "Close");
    assert_eq!(send(&mut s, read(&early, false))["tree"], shown["tree"]);

    let later = send(&mut s, poll)["properties"][0]["id"].clone();
    let again = send(&mut s, read(&later, false));
    assert_eq!(again["tree"]["Column"][0]["Button"]["text"], "Open");
    assert_eq!(again["tree"]["Column"][0]["Button"].get("status"), None);
}

#[test]
fn an_app_combines_capabilities_and_goes_without_optional_ones() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../integration/properties/several.json")).unwrap();
    let access = |capabilities: &Value| json!({"op":"request_access","id":fixture["id"],"capabilities":capabilities,"optional":fixture["manifest"]["optional"]});
    let open = |change: &dyn Fn(&mut Value)| {
        let mut fixture = fixture.clone();
        change(&mut fixture);
        let mut s = Session::new();
        let granted = send(&mut s, access(&fixture["capabilities"]));
        let loaded = send(
            &mut s,
            json!({"op":"load_bundle","id":fixture["id"],"bundle":fixture["manifest"],"providers":fixture["providers"]}),
        );
        (s, granted["access"].as_array().unwrap().len(), loaded)
    };
    let (mut s, granted, loaded) = open(&|_| ());
    assert_eq!(granted, 3);
    assert_eq!(
        loaded["permission"],
        "read and change climate, run vents actions, and read and change lamps"
    );
    assert_eq!(loaded["routes"]["lamp.level"]["capability"], "lamps");
    assert_eq!(
        loaded["tree"]["Column"][2]["Row"].as_array().unwrap().len(),
        5
    );
    // Losing an approved capability ends access, even an optional one.
    let mut without = fixture["capabilities"].clone();
    without[3]["enabled"] = json!(false);
    assert_eq!(
        send(&mut s, access(&without))["error"],
        "The provider changed"
    );

    let (mut s, granted, loaded) = open(&|f| f["capabilities"] = without.clone());
    assert_eq!(granted, 2);
    assert_eq!(
        loaded["permission"],
        "read and change climate, and run vents actions"
    );
    assert_eq!(loaded["routes"].as_object().unwrap().len(), 1);
    assert_eq!(
        loaded["tree"]["Column"][2],
        json!({"Row":[{"Text":"The lamp.level is hidden"}]})
    );
    // One that becomes available later isn't approved.
    let again = send(&mut s, access(&fixture["capabilities"]));
    assert_eq!(again["access"].as_array().unwrap().len(), 2);

    let (_, _, loaded) = open(&|f| {
        f["capabilities"] = without.clone();
        f["manifest"]["screens"]["main"] = json!({"id":"main","body":{"type":"column","children":[
            {"type":"slider","model":"lamp.level","min":0,"max":10},
            {"type":"button","id":"open","text":"Open","on":{"click":"vent.open()"}}]}});
    });
    assert_eq!(loaded["tree"]["Column"].as_array().unwrap().len(), 1);

    let lamps = "org.other.lamps.runtime.describe";
    let climate = "org.example.climate.runtime.describe";
    let refused: [&dyn Fn(&mut Value); 6] = [
        // A missing service is an error when every optional capability offers one.
        &|f| f["providers"][climate][1] = json!(null),
        // A provider can't describe another's capability.
        &|f| {
            let entry = f["providers"][lamps][0].take();
            f["providers"][lamps] = json!([]);
            f["providers"][climate].as_array_mut().unwrap().push(entry);
            f["manifest"]["optional"] = json!([]);
        },
        &|f| f["providers"][climate][0]["stream"] = json!(true),
        &|f| f["manifest"]["uses"] = json!({"desk lamp":"org.other.lamp/1"}),
        &|f| {
            f["providers"][lamps][0]["routes"]["level"] =
                json!("org.example.climate.level.property")
        },
        &|f| {
            f["capabilities"] = without.clone();
            f["manifest"]["screens"]["main"]["body"] =
                json!({"type":"text","text":"{{ lamp.level }}"});
        },
    ];
    for change in refused {
        assert!(open(change).2["error"].is_string());
    }

    // A broken optional capability is the same as a missing one.
    let tolerated: [&dyn Fn(&mut Value); 4] = [
        &|f| f["providers"][lamps] = json!([]),
        &|f| f["providers"][lamps][0]["stream"] = json!(true),
        &|f| f["capabilities"][3]["key_exchange"] = json!(null),
        &|f| f["capabilities"][3] = json!({"id":"other","enabled":true}),
    ];
    for change in tolerated {
        let loaded = open(change).2;
        assert_eq!(
            loaded["tree"]["Column"][2]["Row"].as_array().unwrap().len(),
            1
        );
    }
    // A service can be optional although its capability offers others.
    let scene = |f: &mut Value| f["manifest"]["uses"]["scene"] = json!("org.other.scene/1");
    assert!(open(&scene).2["error"].is_string());
    let (_, granted, loaded) = open(&|f| {
        scene(f);
        f["manifest"]["optional"] = json!(["lamps", "org.other.scene/1"]);
        let row = &mut f["manifest"]["screens"]["main"]["body"]["children"][2]["children"];
        row.as_array_mut()
            .unwrap()
            .push(json!({"type":"text","text":"{{ scene.name }}"}));
    });
    assert_eq!(granted, 3);
    assert_eq!(
        loaded["tree"]["Column"][2]["Row"].as_array().unwrap().len(),
        5
    );
    // One it can't read is missing too, even when the capability is required.
    let unreadable = |f: &mut Value| {
        f["providers"]["org.example.climate.runtime.describe"][1]["stream"] = json!(true);
        f["manifest"]["screens"]["main"]["body"]["children"]
            .as_array_mut()
            .unwrap()
            .remove(1);
    };
    assert!(open(&unreadable).2["error"].is_string());
    let (_, _, loaded) = open(&|f| {
        unreadable(f);
        f["manifest"]["optional"] = json!(["lamps", "org.example.vent/1"]);
    });
    assert!(loaded["error"].is_null(), "{}", loaded["error"]);
    // Entries the app doesn't use can't break it.
    let (_, _, loaded) = open(&|f| {
        let unused =
            json!({"capability":"lamps","service":{"id":"org.other.scene/9"},"stream":true});
        let entries = f["providers"][lamps].as_array_mut().unwrap();
        entries.extend([unused.clone(), unused]);
    });
    assert_eq!(
        loaded["tree"]["Column"][2]["Row"].as_array().unwrap().len(),
        5
    );
    // The rest of the screen shows even if it uses no service.
    let (_, _, loaded) = open(&|f| {
        f["capabilities"] = without.clone();
        f["manifest"]["screens"]["main"] = json!({"id":"main","body":{"type":"column","children":[
            {"type":"text","text":"Lamps"},{"type":"slider","model":"lamp.level","min":0,"max":10}]}});
    });
    assert_eq!(loaded["tree"], json!({"Column":[{"Text":"Lamps"}]}));
    assert_eq!(loaded["permission"], Value::Null);
    // A blank key is the same as no key.
    let (_, _, loaded) = open(&|f| f["manifest"]["optional"] = Value::Null);
    assert!(loaded["tree"].is_object());
}

#[test]
fn switches_and_selects_change_a_providers_values() {
    let provider = json!({"capability":"climate","service":{"id":"org.example.fan/1","properties":{
        "on":{"type":"boolean","writable":true},"mode":{"type":"string","writable":true}}},
        "routes":{"on":"org.example.climate.on.property","mode":"org.example.climate.mode.property"}});
    let open = |provider: &Value, body: Value| {
        let mut s = Session::new();
        send(
            &mut s,
            json!({"op":"request_access","id":"fan","capabilities":[
                {"id":"fan","enabled":true,"manifest":true,"requires":["climate"]},
                {"id":"climate","enabled":true,"key_exchange":"org.example.climate.key.exchange"}]}),
        );
        let loaded = send(
            &mut s,
            json!({"op":"load_bundle","id":"fan","providers":{"org.example.climate.runtime.describe":[provider]},
                "bundle":{"app":{"id":"fan"},"uses":{"fan":"org.example.fan/1"},"entry_screen":"main",
                    "screens":{"main":{"id":"main","body":body}}}}),
        );
        (s, loaded)
    };
    let body = json!({"type":"column","children":[
        {"type":"switch","model":"fan.on","label":"On"},
        {"type":"select","model":"fan.mode","label":"Mode","options":[
            {"label":"Quiet","value":"quiet"},{"label":"Fast","value":"fast"}]},
        {"type":"text","if":"fan.on","text":"Running {{ fan.mode }}"}]});
    let (mut s, loaded) = open(&provider, body);
    assert_eq!(loaded["permission"], "read and change climate");
    assert_eq!(loaded["tree"]["Column"][0]["Switch"]["status"], "Stale");
    assert!(send(&mut s, json!({"op":"edit","model":"fan.on","value":true}))["error"].is_string());
    let mut read = |model: &str, value: Value, revision: u64| {
        let poll = send(&mut s, json!({"op":"poll_property","model":model}));
        send(
            &mut s,
            json!({"op":"finish_property","id":poll["properties"][0]["id"],
                "result":{"epoch":"a","revision":revision,"value":value}}),
        )
    };
    // A value of another type is not a reading.
    assert_eq!(read("fan.on", json!(1), 1)["properties_ready"], false);
    read("fan.on", json!(false), 1);
    let ready = read("fan.mode", json!("quiet"), 1);
    assert_eq!(ready["properties_ready"], true);
    assert_eq!(
        ready["tree"]["Column"][0]["Switch"],
        json!({"id":0,"model":"fan.on","label":"On","value":false})
    );
    assert_eq!(ready["tree"]["Column"][1]["Select"]["selected"], 0);

    let edited = send(&mut s, json!({"op":"edit","model":"fan.on","value":true}));
    assert_eq!(edited["tree"]["Column"][0]["Switch"]["status"], "Pending");
    assert_eq!(edited["tree"]["Column"][2]["Text"], "Running quiet");
    let request = &edited["properties"][0];
    assert_eq!(
        request["payload"],
        json!({"epoch":"a","base_revision":1,"value":true})
    );
    let refused = send(
        &mut s,
        json!({"op":"finish_property","id":request["id"],"result":{"rejected":true}}),
    );
    assert_eq!(refused["tree"]["Column"][0]["Switch"]["value"], false);
    assert!(refused["tree"]["Column"][0]["Switch"]["status"]["Error"].is_string());

    for value in [json!("silent"), json!(1)] {
        let edit = json!({"op":"edit","model":"fan.mode","value":value});
        assert!(send(&mut s, edit)["error"].is_string());
    }
    let edited = send(
        &mut s,
        json!({"op":"edit","model":"fan.mode","value":"fast"}),
    );
    assert_eq!(edited["properties"][0]["payload"]["value"], "fast");
    let done = send(
        &mut s,
        json!({"op":"finish_property","id":edited["properties"][0]["id"],"result":{"epoch":"a","revision":2,"value":"fast"}}),
    );
    assert_eq!(done["tree"]["Column"][1]["Select"]["selected"], 1);
    assert_eq!(done["tree"]["Column"][1]["Select"].get("status"), None);

    // An option the provider would never accept is a mistake in the app.
    let mut speed = provider.clone();
    speed["service"]["properties"]["on"] =
        json!({"type":"integer","writable":true,"min":0,"max":3});
    for (value, valid) in [(3, true), (5, false)] {
        let body = json!({"type":"select","model":"fan.on","label":"Speed",
            "options":[{"label":"Speed","value":value}]});
        assert_eq!(open(&speed, body).1["error"].is_null(), valid);
    }

    // Showing a value doesn't ask to change it.
    let text = json!({"type":"text","text":"{{ fan.on }}"});
    let (_, loaded) = open(&provider, text);
    assert_eq!(loaded["permission"], "read climate");
    assert_eq!(loaded["routes"].as_object().unwrap().len(), 1);
    let mut list = provider.clone();
    list["service"]["properties"]["on"]["type"] = json!("list");
    let wrong = json!({"type":"slider","model":"fan.on","min":0,"max":1});
    for (provider, body) in [
        (&list, json!({"type":"text","text":"{{ fan.mode }}"})),
        (&provider, wrong),
        (
            &provider,
            json!({"type":"switch","model":"fan.mode","label":"Mode"}),
        ),
    ] {
        assert!(open(provider, body).1["error"].is_string());
    }
}

#[test]
fn the_samples_load() {
    let read = |path: &str| -> Value {
        let text = std::fs::read_to_string(format!("../examples/{path}")).unwrap();
        serde_yaml_ng::from_str(&text).unwrap()
    };
    let open = |id: &str, capabilities: &[&str], entries: Value| {
        let mut bundle = read(&format!("{id}/app.yaml"));
        bundle["screens"] = json!({"home": read(&format!("{id}/screens/home.yaml"))});
        let key = "com.deskconn.remotecontrol.key.exchange";
        let mut list = vec![json!({"id":id,"enabled":true,"manifest":true})];
        list.extend(
            capabilities
                .iter()
                .map(|id| json!({"id":id,"enabled":true,"key_exchange":key})),
        );
        let mut s = Session::new();
        send(
            &mut s,
            json!({"op":"request_access","id":id,"capabilities":list,"optional":bundle["optional"]}),
        );
        let loaded = send(
            &mut s,
            json!({"op":"load_bundle","id":id,"bundle":bundle,
                "providers":{"com.deskconn.remotecontrol.runtime.describe":entries}}),
        );
        (s, loaded)
    };
    let (_, hello) = open("hello-world", &[], json!([]));
    assert_eq!(hello["tree"], json!({"Text":"Hello, world!"}));

    let level = |capability: &str, id: &str, name: &str| {
        json!({"capability":capability,"service":{"id":id,"properties":{
            name:{"type":"integer","writable":true,"min":0,"max":100}}},
            "routes":{name:format!("com.deskconn.remotecontrol.{name}.property")}})
    };
    let boolean = json!({"type":"boolean"});
    let string = json!({"type":"string"});
    let player = json!({"args":["string"]});
    let route = |name: &str| format!("com.deskconn.remotecontrol.{name}.method");
    let entries = json!([
        level("audio-volume", "io.meshine.audio/1", "volume"),
        level("brightness", "io.meshine.display/1", "brightness"),
        {"capability":"audio","service":{"id":"io.meshine.mute/1","properties":{
            "muted":{"type":"boolean","writable":true}},
            "methods":{"mute":{},"unmute":{}}},
            "routes":{"muted":"com.deskconn.remotecontrol.mute.property"},
            "methods":{"mute":route("mute"),"unmute":route("unmute")}},
        {"capability":"screen","service":{"id":"io.meshine.lock/1","methods":{"lock":{}}},
            "methods":{"lock":route("lock")}},
        {"capability":"media-player","service":{"id":"io.meshine.media/1","properties":{
            "available":boolean,"playing":boolean,"has_art":boolean,"can_play_pause":boolean,
            "can_next":boolean,"can_previous":boolean,"id":string,"player":string,"title":string,
            "artist":string,"album":string,"art":string},
            "methods":{"play_pause":player,"next":player,"previous":player}},
            "snapshot":"com.deskconn.remotecontrol.media.snapshot",
            "methods":{"play_pause":route("play_pause"),"next":route("next"),"previous":route("previous")}}
    ]);
    // This desktop can lock its screen but not tell whether it's locked.
    let all = [
        "media-player",
        "audio-volume",
        "audio",
        "brightness",
        "screen",
    ];
    let (mut s, loaded) = open("remote-control", &all, entries);
    assert!(loaded["error"].is_null(), "{}", loaded["error"]);
    let poll = send(&mut s, json!({"op":"poll_property","model":"media"}));
    let remote = send(
        &mut s,
        json!({"op":"finish_property","id":poll["properties"][0]["id"],"result":{
            "available":true,"playing":true,"has_art":false,"can_play_pause":true,"can_next":true,
            "can_previous":false,"id":"a","player":"Player","title":"Song","artist":"Band",
            "album":"","art":""}}),
    );
    let kinds: Vec<_> = remote["tree"]["Grid"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| node.as_object().unwrap().keys().next().unwrap().as_str())
        .collect();
    // The card for the lock status is left out.
    assert_eq!(kinds, ["Button", "Button", "Card", "Card", "Card"]);
}
