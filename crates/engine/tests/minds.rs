//! Those that a language model speaks for, with a stand-in for the model in a process of its own: what it says and chooses,
//! what comes of its faults, that no tick waits for it, and that a recorded game repeats without it.

mod common;
#[path = "common/ear.rs"]
mod ear;

use std::fs;
use std::path::PathBuf;

use common::Engine;
use ear::Ear;
use locus_engine::preview::Program;
use locus_engine::script::Project;
use locus_protocol::{CommandError, Id, Mode, Questions, Reply};
use serde_json::{Value, json};

static SIGNALS: [&str; 3] = ["answered", "chose", "speechless"];

struct Stage {
    engine: Engine,
    ear: Ear,
    project: PathBuf,
}

impl Stage {
    /// With these answers, or without a model.
    fn new(answers: Option<Value>) -> Self {
        let mut engine = Engine::new();
        let ear = Ear::new(&mut engine, &SIGNALS);
        let Project(project) = engine.0.world().resource::<Project>().clone();
        let program = Program(env!("CARGO_BIN_EXE_locus-engine").into());
        engine.0.insert_resource(program);
        if let Some(answers) = answers {
            let model = json!({"stand_in": "answers.json"});
            fs::write(project.join("mind.json"), model.to_string()).unwrap();
            fs::write(project.join("answers.json"), answers.to_string()).unwrap();
        }
        Self {
            engine,
            ear,
            project,
        }
    }

    fn person(&mut self, name: &str, others: Value) -> Id {
        let mut person = json!({
            "Name": name,
            "Persona": {"about": format!("{name} is a guard.")},
            "Connections": self.ear.connections(),
        });
        let all = person.as_object_mut().unwrap();
        all.extend(others.as_object().unwrap().clone());
        self.engine.spawn(person)
    }

    fn ask(&mut self, id: Id, question: Value) {
        self.engine
            .call(json!({"do": "ask", "id": id, "question": question}));
    }

    fn step(&mut self, ticks: u32) {
        self.engine.call(json!({"do": "step", "ticks": ticks}));
    }

    /// Until all answers are there, and a tick in which they are heard.
    fn answers(&mut self) {
        self.engine.call(json!({"do": "questions", "wait": true}));
        self.step(1);
    }

    fn questions(&mut self) -> Questions {
        match self.engine.call(json!({"do": "questions"})) {
            Reply::Questions(questions) => questions,
            other => panic!("{other:?}"),
        }
    }

    /// Such as "Silent player:Hello Ada:Hi"; behind a slash the choice and why it is speechless.
    fn dialogue(&mut self, id: Id) -> String {
        let dialogue = self.engine.get(id).components["Dialogue"].clone();
        let text = |of: &Value| of.as_str().unwrap().to_owned();
        let mut all = text(&dialogue["state"]);
        for line in dialogue["lines"].as_array().unwrap() {
            all += &format!(" {}:{}", text(&line["by"]), text(&line["text"]));
        }
        all + "/" + &text(&dialogue["choice"]) + "/" + &text(&dialogue["why"])
    }
}

#[test]
fn it_speaks_and_chooses_and_says_why_it_can_not() {
    let answers = json!({"answers": [
        {"to": "hello", "about": "bo", "say": "Not now."},
        {"to": "hello", "say": "Hi there."},
        {"to": "fight", "say": " Flee "},
        {"to": "sword", "say": "juggle"},
        {"to": "tired", "fail": "it is asleep"},
        {"to": "silent", "say": ""},
        {"to": "crash", "end": 3}
    ]});
    let choices = json!(["fight", "flee"]);
    // Who is asked and what; its Dialogue, and what the ear hears.
    let rows = [
        (
            0,
            json!({"text": "Hello!", "by": "player"}),
            "Silent player:Hello! Ada:Hi there.//",
            "answered:Hi there.",
        ),
        (
            1,
            json!({"text": "Hello!"}),
            "Silent Bo:Not now.//",
            "answered:Not now.",
        ),
        (
            0,
            json!({"text": "Fight?", "choices": choices}),
            "Silent/flee/",
            "chose:flee",
        ),
        (
            0,
            json!({"text": "A sword!", "choices": choices}),
            r#"Speechless//the model said "juggle", which is none of ["fight", "flee"]"#,
            "speechless:the model said \"juggle\", which is none of [\"fight\", \"flee\"]",
        ),
        (
            0,
            json!({"text": "Tired?"}),
            "Speechless//it is asleep",
            "speechless:it is asleep",
        ),
        (
            0,
            json!({"text": "silent"}),
            "Speechless//the model said nothing",
            "speechless:the model said nothing",
        ),
        (
            0,
            json!({"text": "what?"}),
            "Speechless//the stand-in has no answer to this",
            "speechless:the stand-in has no answer to this",
        ),
        (
            0,
            json!({"text": "crash"}),
            "Speechless//the model has ended",
            "speechless:the model has ended",
        ),
        // Another one is started.
        (
            1,
            json!({"text": "hello"}),
            "Silent Bo:Not now.//",
            "answered:Not now.",
        ),
        // It has no eyes in an engine without a GPU.
        (
            0,
            json!({"text": "hello", "sees": true}),
            "Speechless//there is no view",
            "speechless:",
        ),
    ];
    let mut stage = Stage::new(Some(answers));
    let who = ["Ada", "Bo"].map(|name| stage.person(name, json!({})));
    for (at, question, dialogue, heard) in rows {
        stage.engine.call(json!({"do": "pause"}));
        stage.ask(who[at], question.clone());
        assert!(
            stage.dialogue(who[at]).starts_with("Thinking"),
            "{question}"
        );
        stage.answers();
        let sees = question["sees"] == true;
        let now = stage.dialogue(who[at]);
        assert!(
            now == dialogue || sees && now.starts_with("Speechless//"),
            "{question}: {now}"
        );
        let told = stage.ear.heard(&mut stage.engine);
        assert!(
            told == heard || sees && told.starts_with(heard),
            "{question}: {told}"
        );
        assert_eq!(stage.questions().open, []);
        stage.engine.call(json!({"do": "stop"}));
        assert_eq!(stage.dialogue(who[at]), "Silent//");
    }
}

#[test]
fn a_wrong_question_is_refused() {
    let mut stage = Stage::new(None);
    let ada = stage.person("Ada", json!({}));
    let nobody = stage.engine.spawn(json!({}));
    let hello = json!({"do": "ask", "id": ada, "question": {"text": "Hello"}});
    let error = stage.engine.refused(hello.clone());
    assert_eq!(error, CommandError::WrongMode(Mode::Edit));
    stage.engine.call(json!({"do": "pause"}));
    let rows = [
        (nobody, json!({"text": "Hello"}), "Persona"),
        (Id(99), json!({"text": "Hello"}), "no entity 99"),
        (ada, json!({"text": " "}), "no text"),
        (ada, json!({"text": "?", "choices": ["a"]}), "two or more"),
        (
            ada,
            json!({"text": "?", "choices": ["a", "b", "a"]}),
            "the same",
        ),
        (ada, json!({"text": "?", "choices": ["a", ""]}), "empty"),
        (ada, json!({"text": "?", "words": 0}), "1 word"),
    ];
    for (id, question, expected) in rows {
        let ask = json!({"do": "ask", "id": id, "question": question});
        let error = stage.engine.refused(ask).to_string();
        assert!(error.contains(expected), "{question}: {error}");
    }
    // Without a model all goes on, and says so.
    stage.engine.call(hello);
    stage.step(1);
    let dialogue = stage.dialogue(ada);
    assert_eq!(
        dialogue,
        "Speechless//the project has no model: there is no mind.json"
    );
    assert_eq!(stage.questions().model, None);
    // A file of the model that makes no sense.
    for (model, expected) in [
        (json!({"oracle": 1}), "unknown variant"),
        (json!({"stand_in": "none.json"}), "none.json"),
        (
            json!({"llama": {"model": "none.gguf", "server": "/usr/bin/true"}}),
            "LOCUS_LLAMA_SERVER",
        ),
    ] {
        fs::write(stage.project.join("mind.json"), model.to_string()).unwrap();
        stage.ask(ada, json!({"text": "Hello"}));
        stage.answers();
        let dialogue = stage.dialogue(ada);
        assert!(dialogue.contains(expected), "{dialogue}");
    }
}

#[test]
fn no_tick_waits_for_a_slow_model() {
    let answers = json!({"pause": 1000, "answers": [{"say": "One day."}]});
    let mut stage = Stage::new(Some(answers));
    let [ada, bo] = ["Ada", "Bo"].map(|name| stage.person(name, json!({})));
    stage.engine.call(json!({"do": "pause"}));
    stage.ask(ada, json!({"text": "When?"}));
    stage.ask(bo, json!({"text": "When?"}));
    stage.step(600);
    let questions = stage.questions();
    assert_eq!(questions.open.len(), 2);
    assert_eq!((questions.open[0].id, questions.open[0].ticks), (ada, 600));
    // The newer question takes the place of the open one.
    stage.ask(ada, json!({"text": "Now?"}));
    stage.engine.call(json!({"do": "despawn", "id": bo}));
    stage.step(1);
    let open = stage.questions().open;
    assert_eq!((open.len(), &*open[0].text), (1, "Now?"));
    stage.engine.call(json!({"do": "stop"}));
    assert_eq!(stage.questions().open, []);
}

#[test]
fn a_recording_is_heard_in_the_same_ticks() {
    let mut stage = Stage::new(None);
    let ada = stage.person("Ada", json!({}));
    let question = json!({"me": "Ada", "about": "Ada is a guard.", "lines": [], "by": "player", "text": "Hello", "choices": [], "sees": false, "words": 40});
    let mut tape = json!({"asked": {"number": 4, "question": question}}).to_string();
    for (ticks, heard) in [
        (3, json!({"said": "Go "})),
        (5, json!({"said": "away"})),
        (5, json!({"said": "!"})),
        (8, json!("done")),
    ] {
        let heard = json!({"heard": {"number": 4, "ticks": ticks, "heard": heard}});
        tape += &format!("\n{heard}");
    }
    fs::write(stage.project.join("a.jsonl"), tape).unwrap();
    stage
        .engine
        .call(json!({"do": "use_answers", "from": {"recorded": "a.jsonl"}}));
    for _ in 0..2 {
        stage.engine.call(json!({"do": "pause"}));
        stage.step(2);
        stage.ask(ada, json!({"text": "Hello", "by": "player"}));
        for (ticks, expected) in [
            (2, "Thinking player:Hello//"),
            (1, "Speaking player:Hello Ada:Go //"),
            (1, "Speaking player:Hello Ada:Go //"),
            (1, "Speaking player:Hello Ada:Go away!//"),
            (3, "Silent player:Hello Ada:Go away!//"),
        ] {
            stage.step(ticks);
            assert_eq!(stage.dialogue(ada), expected);
        }
        // It has each answer once.
        stage.ask(ada, json!({"text": "Hello"}));
        stage.step(1);
        assert!(stage.dialogue(ada).contains("the recording has no answer"));
        stage.engine.call(json!({"do": "stop"}));
    }
    for (from, expected) in [
        (json!({"recorded": "none.jsonl"}), "none.jsonl"),
        (json!({"recorded": "mind.jsonl"}), "line 1"),
        (json!({"record": "/etc/a.jsonl"}), "inside the project"),
    ] {
        fs::write(stage.project.join("mind.jsonl"), "{}").unwrap();
        let error = stage
            .engine
            .refused(json!({"do": "use_answers", "from": from}));
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn a_recorded_game_repeats_without_the_model() {
    let answers = json!({"answers": [
        {"to": "what now", "about": "ada", "say": "greet"},
        {"to": "what now", "say": "hide"},
        {"to": "greet", "say": "Good day to you all."}
    ]});
    let tree = json!({"do": {"first": [
        {"name": "think", "ask": "What now?", "rest": 0.5, "choose": [
            {"name": "greet", "ask": "Greet them."},
            {"name": "hide", "wait": 0.3}
        ]},
        {"name": "stand", "wait": 0.2}
    ]}});
    let mut stage = Stage::new(Some(answers));
    fs::write(stage.project.join("a.behaviour.json"), tree.to_string()).unwrap();
    let who = ["Ada", "Bo"]
        .map(|name| stage.person(name, json!({"Behaviour": {"file": "a.behaviour.json"}})));
    let mut ends = Vec::new();
    for from in [
        json!({"record": "tapes/a.jsonl"}),
        json!({"recorded": "tapes/a.jsonl"}),
    ] {
        stage
            .engine
            .call(json!({"do": "use_answers", "from": from}));
        stage.engine.call(json!({"do": "pause"}));
        let mut game = Vec::new();
        for _ in 0..30 {
            stage.step(7);
            if from.get("record").is_some() {
                stage.engine.call(json!({"do": "questions", "wait": true}));
            }
            game.push(stage.engine.scene());
        }
        ends.push(game);
        stage.engine.call(json!({"do": "stop"}));
        // It is not needed any more.
        let _ = fs::remove_file(stage.project.join("mind.json"));
    }
    assert!(ends[0] == ends[1]);
    let thoughts = |id: Id| {
        let games = ends[0].iter().flatten().filter(|entity| entity.id == id);
        games
            .map(|entity| entity.components["Thoughts"].to_string())
            .collect::<String>()
    };
    let [ada, bo] = who.map(thoughts);
    assert!(ada.contains("the model has not answered yet") && ada.contains(r#""what":"greet""#));
    assert!(
        bo.contains(r#""what":"hide""#) && !bo.contains(r#""what":"greet""#),
        "{bo}"
    );
    // Without model and recording it does the next thing in its tree.
    stage
        .engine
        .call(json!({"do": "use_answers", "from": "model"}));
    stage.engine.call(json!({"do": "pause"}));
    stage.step(12);
    let steps = stage.engine.get(who[0]).components["Thoughts"]["steps"].clone();
    assert_eq!(
        (&steps[2]["what"], &steps[2]["answer"]),
        (&json!("stand"), &json!("Running")),
        "{steps}"
    );
}

/// The stand-in, and one who is asked, in a saved scene.
fn saved_stage(answers: Value) -> (Stage, Id) {
    let mut stage = Stage::new(Some(answers));
    let ada = stage.person("Ada", json!({}));
    let scene = stage.project.join("main.bsn");
    stage.engine.call(json!({"do": "save", "path": scene}));
    (stage, ada)
}

#[test]
fn a_replay_has_the_answers_and_needs_no_model() {
    let (mut stage, ada) = saved_stage(json!({"answers": [
        {"to": "hello", "say": "Good day to you."},
        {"to": "fight", "say": "flee"}
    ]}));
    let replay = stage.project.join("talk.replay.jsonl");
    // One of the project's own, which a replay leaves as it is.
    let from = json!({"record": "talk.answers.jsonl"});
    stage
        .engine
        .call(json!({"do": "use_answers", "from": from}));
    stage.engine.call(json!({"do": "record", "path": replay}));
    stage.step(2);
    for question in [
        json!({"text": "Hello", "by": "player"}),
        json!({"text": "Fight?", "choices": ["fight", "flee"]}),
        json!({"text": "What?"}),
    ] {
        stage.ask(ada, question);
        stage.step(3);
        stage.answers();
        stage.step(5);
    }
    let ended = stage.engine.scene();
    let heard = stage.ear.heard(&mut stage.engine);
    assert_eq!(
        heard,
        "answered:Good day to you. chose:flee speechless:the stand-in has no answer to this"
    );
    stage.engine.call(json!({"do": "stop"}));
    let answers = fs::read(stage.project.join("talk.answers.jsonl")).unwrap();
    fs::remove_file(stage.project.join("mind.json")).unwrap();

    let replayed = stage.engine.call(json!({"do": "replay", "path": replay}));
    let Reply::Replayed(replayed) = replayed else {
        panic!("{replayed:?}");
    };
    assert_eq!(
        (replayed.same, &replayed.differs[..]),
        (Some(true), &[][..])
    );
    assert_eq!(stage.engine.scene(), ended);
    let after = fs::read(stage.project.join("talk.answers.jsonl")).unwrap();
    assert_eq!(after, answers);
}

#[test]
fn a_question_that_was_open_is_asked_again_when_the_game_is_loaded() {
    let (mut stage, ada) = saved_stage(json!({"pause": 0.2, "answers": [{"say": "One day."}]}));
    stage.engine.call(json!({"do": "pause"}));
    stage.ask(ada, json!({"text": "When?", "by": "player"}));
    stage.step(1);
    stage
        .engine
        .call(json!({"do": "save_game", "name": "asked"}));
    stage.answers();
    let answered = "Silent player:When? Ada:One day.//";
    assert_eq!(stage.dialogue(ada), answered);
    stage
        .engine
        .call(json!({"do": "save_game", "name": "answered"}));

    stage
        .engine
        .call(json!({"do": "load_game", "name": "asked"}));
    assert_eq!(stage.dialogue(ada), "Thinking player:When?//");
    assert_eq!(stage.questions().open.len(), 1);
    stage.answers();
    assert_eq!(stage.dialogue(ada), answered);
    stage.step(1);
    assert_eq!(stage.ear.heard(&mut stage.engine), "answered:One day.");

    stage.engine.call(json!({"do": "stop"}));
    stage
        .engine
        .call(json!({"do": "load_game", "name": "answered"}));
    assert_eq!(stage.dialogue(ada), answered);
    assert_eq!(stage.questions().open, []);
}
