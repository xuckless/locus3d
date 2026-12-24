//! A language model run by llama.cpp's own server, which this process starts and ends. It is on 127.0.0.1 at a free port and
//! answers only to a key that is made for this run. It gets the files it is given and never fetches one.

use std::fs::{self, File};
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use std::{env, io};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use ureq::Agent;

use super::worker::{Line, Model, Question};

/// Names the program llama-server. No file of the project can, as opening a stranger's project would then run any program.
const SERVER: &str = "LOCUS_LLAMA_SERVER";
/// What the server says, for whoever looks for a mistake.
const LOG: &str = ".locus/llama.log";

/// Paths count from the project's directory. They may be anywhere on the machine.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// The model, a GGUF file.
    pub model: PathBuf,
    /// The part of it that sees, called "mmproj". Without, it is blind.
    #[serde(default)]
    pub vision: Option<PathBuf>,
    /// Refused, with the place where it goes instead.
    #[serde(default, deserialize_with = "no_program")]
    pub server: (),
    /// How much it takes in at once, in tokens. More takes more memory.
    #[serde(default = "context")]
    pub context: u32,
}

fn context() -> u32 {
    4096
}

fn no_program<'de, D: Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(D::Error::custom(format!(
        "a project can't name a \"server\": the program llama-server is named by the variable {SERVER}"
    )))
}

/// The program on this machine. It is not in the project, whichever way it is named and wherever its links lead.
fn program(server: Option<PathBuf>, project: &Path) -> Result<PathBuf, String> {
    let server = server.ok_or(format!(
        "there is no llama.cpp: name its program llama-server in the variable {SERVER}"
    ))?;
    let failed = |why: &str| format!("{SERVER} names {}, {why}", server.display());
    if !server.is_absolute() {
        return Err(failed("which has to be a whole path"));
    }
    let whole = |path: &Path| path.canonicalize().ok();
    let found = whole(&server).filter(|found| found.is_file());
    let found = found.ok_or_else(|| failed("which is not there"))?;
    let project = whole(project).ok_or("the project's directory is gone")?;
    let place = server.parent().and_then(whole);
    if found.starts_with(&project) || place.is_some_and(|place| place.starts_with(&project)) {
        return Err(failed(
            "which is within the project: no program of a project is started",
        ));
    }
    Ok(found)
}

/// Ended by `end`, as this process never ends by coming to the end of what it does.
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);

pub struct Llama {
    agent: Agent,
    url: String,
    key: String,
    sees: bool,
}

impl Setting {
    /// Starts the server and waits until the model is loaded.
    pub fn open(self, project: &Path) -> Result<Llama, String> {
        self.open_with(env::var_os(SERVER).map(Into::into), project)
    }

    fn open_with(self, server: Option<PathBuf>, project: &Path) -> Result<Llama, String> {
        let server = program(server, project)?;
        let vision = self.vision.map(|vision| ("the \"vision\"", vision));
        let files = [("the \"model\"", self.model)];
        let mut found = Vec::new();
        for (what, file) in files.into_iter().chain(vision) {
            let file = project.join(file);
            if !file.is_file() {
                return Err(format!(
                    "{what} of mind.json is not there: {}",
                    file.display()
                ));
            }
            found.push(file.canonicalize().map_err(|error| error.to_string())?);
        }
        let random = || RandomState::new().hash_one(0);
        let key = format!("{:016x}{:016x}", random(), random());
        // Free a moment ago. Should another take it first, the server ends and says so.
        let port = TcpListener::bind("127.0.0.1:0").and_then(|free| free.local_addr());
        let port = port.map_err(|error| error.to_string())?.port();
        let mut command = Command::new(&server);
        command
            // It looks for its own libraries where it is started too, so not in the project.
            .current_dir(server.parent().expect("a file is in a directory"))
            .args(["--host", "127.0.0.1", "--offline", "--no-ui", "--no-slots"])
            // It speaks at once, and to one at a time.
            .args(["--reasoning", "off", "--parallel", "1"])
            .args(["--port", &port.to_string()])
            .args(["--ctx-size", &self.context.to_string()])
            .arg("--model")
            .arg(&found[0])
            .env("LLAMA_API_KEY", &key)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if let Some(vision) = found.get(1) {
            command.arg("--mmproj").arg(vision);
        }
        let log = project.join(LOG);
        let started = fs::create_dir_all(project.join(".locus"))
            .and_then(|()| File::create(&log))
            .and_then(|log| start(command.stderr(log)));
        started.map_err(|error| format!("{}: {error}", server.display()))?;
        let llama = Llama::at(format!("http://127.0.0.1:{port}"), key, found.len() > 1);
        llama.wait(&log)?;
        Ok(llama)
    }
}

/// It is to end with this process, however that ends.
fn start(command: &mut Command) -> io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::process::CommandExt;

        use rustix::process::{Signal, set_parent_process_death_signal};
        // SAFETY: between fork and exec only this one system call is made.
        unsafe {
            command.pre_exec(|| Ok(set_parent_process_death_signal(Some(Signal::KILL))?));
        }
    }
    let child = command.spawn()?;
    *RUNNING.lock().expect("nobody panics with it") = Some(child);
    Ok(())
}

/// Ends the server, if there is one.
pub fn end() {
    if let Some(mut child) = RUNNING.lock().expect("nobody panics with it").take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Llama {
    fn at(url: String, key: String, sees: bool) -> Self {
        // A proxy of the system's has no business here.
        let config = Agent::config_builder()
            .proxy(None)
            .http_status_as_error(false);
        Self {
            agent: config.build().into(),
            url,
            key,
            sees,
        }
    }

    fn wait(&self, log: &Path) -> Result<(), String> {
        loop {
            let mut running = RUNNING.lock().expect("nobody panics with it");
            let ended = running.as_mut().expect("just started").try_wait();
            drop(running);
            if let Some(status) = ended.map_err(|error| error.to_string())? {
                return Err(format!(
                    "llama-server ended with {status}; what it said is in {}",
                    log.display()
                ));
            }
            // It refuses until it listens, and then says that it loads.
            let health = self.agent.get(format!("{}/health", self.url)).call();
            if health.is_ok_and(|answer| answer.status() == 200) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Model for Llama {
    fn answer(
        &self,
        question: &Question,
        picture: Option<&Path>,
        say: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        if picture.is_some() && !self.sees {
            return Err("the model is blind: mind.json names no \"vision\"".into());
        }
        let picture = picture.map(fs::read).transpose();
        let picture = picture.map_err(|error| error.to_string())?;
        let answer = self
            .agent
            .post(format!("{}/v1/chat/completions", self.url))
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .send(request(question, picture.as_deref()).to_string());
        let answer = answer.map_err(|error| format!("llama-server: {error}"))?;
        let status = answer.status();
        let mut body = BufReader::new(answer.into_body().into_reader());
        if status != 200 {
            let mut why = String::new();
            let _ = body.read_line(&mut why);
            return Err(format!("llama-server answers {status}: {}", why.trim()));
        }
        listen(body, say)
    }
}

/// Reads the stream of an answer. Whoever does not listen any more lets go of it, and the server stops.
fn listen(body: impl BufRead, say: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
    for line in body.lines() {
        let line = line.map_err(|error| format!("llama-server: {error}"))?;
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        if data == "[DONE]" {
            return Ok(());
        }
        let part: Value =
            serde_json::from_str(data).map_err(|error| format!("llama-server: {error}"))?;
        if !part["error"].is_null() {
            return Err(format!("llama-server: {}", part["error"]["message"]));
        }
        let text = part["choices"][0]["delta"]["content"].as_str();
        if !text.is_none_or(|text| text.is_empty() || say(text)) {
            return Ok(());
        }
    }
    Err("llama-server ended in the middle of an answer".into())
}

fn request(question: &Question, picture: Option<&[u8]>) -> Value {
    let Question {
        me,
        about,
        lines,
        by,
        text,
        choices,
        words,
        ..
    } = question;
    let said = |by: &str, text: &str| match by {
        "" => text.to_owned(),
        by => format!("{by}: {text}"),
    };
    // Some models take only turns, so what several said in a row is one.
    let mut turns: Vec<(&str, String)> = Vec::new();
    for Line { by, text } in lines {
        let (role, text) = match by == me && !me.is_empty() {
            true => ("assistant", text.clone()),
            false => ("user", said(by, text)),
        };
        match turns.last_mut().filter(|(last, _)| *last == role) {
            Some((_, whole)) => *whole += &format!("\n{text}"),
            None => turns.push((role, text)),
        }
    }
    let how = match choices.is_empty() {
        true => format!(
            "Say only what is spoken aloud, in at most {words} words, without your name before it."
        ),
        false => "Decide what to do next.".into(),
    };
    let mut last = said(by, text);
    if !choices.is_empty() {
        last += &format!(
            "\nAnswer with one of these and nothing else: {}",
            choices.join(", ")
        );
    }
    if turns.last().is_some_and(|(role, _)| *role == "user") {
        let (_, before) = turns.pop().expect("just seen");
        last = format!("{before}\n{last}");
    }
    let mut messages = vec![json!({"role": "system", "content": format!("{about}\n{how}")})];
    let turns = turns.into_iter();
    messages.extend(turns.map(|(role, text)| json!({"role": role, "content": text})));
    messages.push(match picture {
        None => json!({"role": "user", "content": last}),
        Some(png) => {
            let url = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png));
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": url}},
                {"type": "text", "text": last},
            ]})
        }
    });
    let mut request = json!({
        "messages": messages,
        "stream": true,
        // A word is a token or two, in some languages more.
        "max_tokens": words * 4,
        "temperature": 0.7,
    });
    if !choices.is_empty() {
        // It can say nothing else. A grammar writes its words as JSON does.
        let words: Vec<String> = choices
            .iter()
            .map(|choice| json!(choice).to_string())
            .collect();
        request["grammar"] = json!(format!("root ::= {}", words.join(" | ")));
        request["temperature"] = json!(0);
        request["max_tokens"] = json!(256);
    }
    request
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    fn question(choices: &[&str]) -> Question {
        let line = |by: &str, text: &str| Line {
            by: by.into(),
            text: text.into(),
        };
        Question {
            me: "Guard".into(),
            about: "A tired guard.".into(),
            lines: vec![
                line("player", "Hello"),
                line("Guard", "Halt!"),
                line("player", "Why?"),
            ],
            by: String::new(),
            text: "He draws a sword.".into(),
            choices: choices.iter().map(|choice| (*choice).into()).collect(),
            sees: false,
            words: 10,
        }
    }

    #[test]
    fn a_question_is_put_in_turns_and_choices_in_a_grammar() {
        let request = super::request(&question(&["flee", "say \"no\""]), None);
        let turns: Vec<String> = (request["messages"].as_array().unwrap().iter())
            .map(|turn| format!("{}: {}", turn["role"], turn["content"]).replace('"', "'"))
            .collect();
        assert!(
            turns[0].starts_with("'system': 'A tired guard."),
            "{turns:?}"
        );
        assert_eq!(
            turns[1..3],
            ["'user': 'player: Hello'", "'assistant': 'Halt!'"]
        );
        assert!(
            turns[3].starts_with("'user': 'player: Why?\\nHe draws a sword."),
            "{turns:?}"
        );
        assert_eq!(turns.len(), 4);
        assert_eq!(request["grammar"], r#"root ::= "flee" | "say \"no\"""#);
        let seen = super::request(&question(&[]), Some(b"png"));
        let url = &seen["messages"][3]["content"][0]["image_url"]["url"];
        assert_eq!(*url, "data:image/png;base64,cG5n");
        assert_eq!(seen["grammar"], Value::Null);
    }

    /// A server that gives one answer, and what it was sent.
    fn served(answer: &'static str) -> (Llama, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut sent = Vec::new();
            let mut part = [0; 4096];
            while !sent.ends_with(b"}") {
                let count = stream.read(&mut part).unwrap();
                sent.extend(&part[..count]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(sent).unwrap()
        });
        (Llama::at(url, "a-key".into(), false), server)
    }

    #[test]
    fn an_answer_comes_in_parts_and_a_fault_is_told() {
        let rows = [
            // The answer of the server, what is said, and the error.
            (
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":null}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Go \"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"away\"}}]}\n\ndata: [DONE]\n\n",
                "Go |away|",
                None,
            ),
            (
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"Go \"}}]}\n\n",
                "Go |",
                Some("in the middle"),
            ),
            (
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"error\":{\"message\":\"too long\"}}\n\n",
                "",
                Some("too long"),
            ),
            (
                "HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\nInvalid key",
                "",
                Some("Invalid key"),
            ),
        ];
        for (answer, expected, error) in rows {
            let (llama, server) = served(answer);
            let mut said = String::new();
            let mut say = |part: &str| {
                said += &format!("{part}|");
                true
            };
            let result = llama.answer(&question(&[]), None, &mut say);
            assert!(
                server
                    .join()
                    .unwrap()
                    .to_lowercase()
                    .contains("authorization: bearer a-key")
            );
            assert_eq!(said, expected);
            match (result, error) {
                (Ok(()), None) => {}
                (Err(why), Some(error)) => assert!(why.contains(error), "{why}"),
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn what_is_missing_is_said() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.gguf"), "").unwrap();
        // A program that is there. None of these comes as far as starting it.
        let server = env::current_exe().unwrap();
        let rows = [
            (None, json!({"model": "a.gguf"}), SERVER),
            (
                Some(&server),
                json!({"model": "b.gguf"}),
                "the \"model\" of mind.json is not there",
            ),
            (
                Some(&server),
                json!({"model": "a.gguf", "vision": "c.gguf"}),
                "the \"vision\"",
            ),
        ];
        for (server, setting, expected) in rows {
            let setting: Setting = serde_json::from_value(setting).unwrap();
            let error = setting.open_with(server.cloned(), dir.path()).err();
            let error = error.unwrap();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn a_project_can_not_name_the_program() {
        let setting = json!({"model": "a.gguf", "server": "/usr/bin/true"});
        let error = serde_json::from_value::<Setting>(setting).unwrap_err();
        assert!(error.to_string().contains(SERVER), "{error}");
    }

    #[test]
    #[cfg(unix)]
    fn a_program_within_the_project_is_refused_however_it_is_named() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        fs::create_dir_all(project.join("bin")).unwrap();
        fs::write(project.join("bin/server"), "").unwrap();
        fs::write(dir.path().join("server"), "").unwrap();
        symlink(project.join("bin/server"), dir.path().join("link")).unwrap();
        symlink(project.join("bin"), dir.path().join("bin")).unwrap();
        symlink(dir.path().join("server"), project.join("out")).unwrap();
        symlink(&project, dir.path().join("alias")).unwrap();
        let within = "within the project";
        let rows = [
            ("server", None),
            ("project/../server", None),
            ("project/bin/server", Some(within)),
            ("project/bin/../bin/server", Some(within)),
            ("link", Some(within)),
            ("bin/server", Some(within)),
            ("project/out", Some(within)),
            ("project", Some("not there")),
            ("none", Some("not there")),
        ];
        // The project itself may be named by a link too.
        for project in [&project, &dir.path().join("alias")] {
            for (server, expected) in rows {
                let found = program(Some(dir.path().join(server)), project);
                match expected {
                    None => assert!(found.is_ok(), "{found:?}"),
                    Some(why) => assert!(found.unwrap_err().contains(why), "{server}"),
                }
            }
        }
        let relative = program(Some("project/bin/server".into()), &project);
        assert!(relative.unwrap_err().contains("whole path"));
    }
}
