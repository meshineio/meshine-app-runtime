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
