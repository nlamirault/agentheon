// SPDX-FileCopyrightText: Copyright (C) Nicolas Lamirault <nicolas.lamirault@gmail.com>
// SPDX-License-Identifier: Apache-2.0

//! Drive the `agentheon` MCP server over stdio, as a harness would, with a
//! fake `hc` first on PATH. No real agent and no real Herdr Core run: the
//! server's environment is cleared and carries a fake Herdr scope, and the
//! test itself plays the deity by writing the result file.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// A fake Herdr Core: logs every call and the HC_* variables it sees, answers
/// like `hc` does, and never starts anything.
const FAKE_HC: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_HC_DIR/calls.log"
printf '%s %s\n' "$1" "$(env | grep '^HC_' | sort | tr '\n' ' ')" >> "$FAKE_HC_DIR/env.log"
cmd="$1"
shift
case "$cmd" in
  run)
    if [ -f "$FAKE_HC_DIR/fail-run" ]; then echo "name_taken: a live terminal has that name" >&2; exit 1; fi
    printf '{"address":"t%s","state":"live","argv":[],"labels":{},"cwd":"/","created_ms":0,"screen":"exact","cols":80,"rows":24}\n' "$$"
    ;;
  get)
    if [ -f "$FAKE_HC_DIR/finished-$1" ]; then state=finished; else state=live; fi
    printf '{"address":"%s","state":"%s","status":null}\n' "$1" "$state"
    ;;
  read) echo "fake screen of $1" ;;
  kill) touch "$FAKE_HC_DIR/finished-$1" ;;
  rm) ;;
  *) echo "fake hc: unknown command $cmd" >&2; exit 2 ;;
esac
"#;

/// The launch table, with the keys and argv shapes of the repository's
/// agentheon.toml, and fake models.
const TOML: &str = r#"
default_harness = "opencode"
plugin = "agentheon"

[harness.opencode]
eligible_tiers = ["orchestrator", "executive", "specialist"]
launch = ["opencode", "run", "--standalone", "--agent", "{slug}"]
task = ["--", "{task}"]
persona = "plugins/agentheon/opencode/agents/{slug}.md"
persona_env = ["OPENCODE_CONFIG_DIR={root}/plugins/agentheon/opencode"]

[harness.opencode.models]
deep = "fake/deep"
standard = "fake/standard"

[harness.codex]
eligible_tiers = ["specialist"]
launch = ["codex", "exec", "--ephemeral", "-m", "{model}", "-c", "model_instructions_file={persona}"]
task = ["--", "{task}"]
persona = "plugins/agentheon/codex/{slug}.md"

[harness.codex.models]
deep = "fake/deep"
standard = "fake/codex-standard"

[harness.claude]
eligible_tiers = ["orchestrator", "executive", "specialist"]
launch = ["claude", "--agent", "{plugin}:{slug}"]
task = ["-p", "--", "{task}"]
persona = "plugins/agentheon/agents/{slug}.md"

[harness.claude.models]
standard = "fake/standard"

[harness.copilot]
eligible_tiers = ["specialist"]
launch = ["copilot", "--no-auto-update", "--agent", "{plugin}:{slug}"]
launch_env = ["COPILOT_AUTO_UPDATE=false"]
task = ["--prompt={task}"]
persona = "plugins/agentheon/com.github.copilot/agents/{slug}.agent.md"

[harness.copilot.models]
standard = "fake/standard"

[harness.grok]
eligible_tiers = ["specialist"]
launch = ["grok", "--agent", "{persona}"]
task = ["--single={task}"]
persona = "plugins/agentheon/grok/{slug}.md"

[harness.grok.models]
standard = "fake/standard"

[harness.hermes]
eligible_tiers = ["orchestrator", "executive", "specialist"]
launch = ["hermes", "-p", "{slug}", "chat"]
task = ["--oneshot", "--query={task}"]

[harness.hermes.models]
standard = "fake/standard"

# A launch with a placeholder the bridge does not know.
[harness.broken]
eligible_tiers = ["specialist"]
launch = ["broken", "{nope}"]
task = ["--", "{task}"]

[harness.broken.models]
standard = "fake/standard"
"#;

/// The shape of team/handoff-template.md: section 1 in, section 2 out.
const TEMPLATE: &str = "# Handoff Template\n\n## 1. Work handoff\n\n```markdown\n# Handoff\n\n| Field | Value |\n```\n\n\
                        ## 2. Review verdict\n\n```markdown\n# Verdict: PASS ✅   |   FAIL ❌\n\n## Evidence\n```\n";

const HANDOFF: &str =
    "# Handoff\n\n| Field | Value |\n| ----- | ----- |\n| From  | Zeus  |\n| To    | Artemis |\n";

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    work: PathBuf,
    bin: PathBuf,
    fake: PathBuf,
}

fn deity(root: &Path, slug: &str, frontmatter: &str) {
    let dir = root.join("agents").join(slug);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("README.md"),
        format!("---\n{frontmatter}---\n\n# {slug}\n"),
    )
    .unwrap();
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let work = dir.path().join("work");
    let bin = dir.path().join("bin");
    let fake = dir.path().join("fake");
    for d in [&root, &work, &bin, &fake] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(root.join("agentheon.toml"), TOML).unwrap();
    std::fs::create_dir_all(root.join("team")).unwrap();
    std::fs::write(root.join("team").join("handoff-template.md"), TEMPLATE).unwrap();
    deity(
        &root,
        "zeus",
        "name: Zeus\ntier: orchestrator\nmodel: deep\ncapabilities:\n  - delegate\n  - read\nhandoffs:\n  - hera\n  - artemis\n  - argus\n  - themis\n  \
         - kairos\n  - iris\n  - helios\n  - hestia\n  - nemesis\n  - poseidon\n  - hyperion\n",
    );
    // An executive whose handoff apollo is no direct handoff of Zeus.
    deity(
        &root,
        "hyperion",
        "name: Hyperion\ntier: executive\nmodel: deep\ncapabilities:\n  - delegate\n  - read\nhandoffs:\n  - apollo\n",
    );
    // Declares codex, which may host specialists only.
    deity(
        &root,
        "hera",
        "name: Hera\ntier: executive\nmodel: deep\nharness: codex\n",
    );
    deity(
        &root,
        "artemis",
        "name: Artemis\nmodel: standard\nharness: opencode\n",
    );
    // One specialist per harness, each with its persona file.
    for (slug, harness, persona) in [
        ("artemis", "opencode", "opencode/agents/artemis.md"),
        ("argus", "claude", "agents/argus.md"),
        ("kairos", "codex", "codex/kairos.md"),
        ("iris", "copilot", "com.github.copilot/agents/iris.agent.md"),
        ("helios", "grok", "grok/helios.md"),
        ("apollo", "opencode", "opencode/agents/apollo.md"),
    ] {
        let name = format!("{}{}", slug[..1].to_uppercase(), &slug[1..]);
        if slug != "artemis" {
            deity(
                &root,
                slug,
                &format!("name: {name}\nmodel: standard\nharness: {harness}\n"),
            );
        }
        let path = root.join("plugins/agentheon").join(persona);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("{name} on {harness}\n")).unwrap();
    }
    // Hermes has no persona file: its profile lives in the Hermes home.
    deity(
        &root,
        "hestia",
        "name: Hestia\nmodel: standard\nharness: hermes\n",
    );
    // Grok, with no persona file rendered: Grok would ignore the missing file.
    deity(
        &root,
        "nemesis",
        "name: Nemesis\nmodel: standard\nharness: grok\n",
    );
    deity(
        &root,
        "poseidon",
        "name: Poseidon\nmodel: standard\nharness: broken\n",
    );
    deity(
        &root,
        "themis",
        "name: Themis\nmodel: standard\nharness: nowhere\n",
    );
    // Not in Zeus's handoffs.
    deity(
        &root,
        "hades",
        "name: Hades\ntier: executive\nmodel: deep\n",
    );
    let hc = bin.join("hc");
    std::fs::write(&hc, FAKE_HC).unwrap();
    std::fs::set_permissions(&hc, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fixture {
        _dir: dir,
        root,
        work,
        bin,
        fake,
    }
}

impl Fixture {
    fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.fake.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn calls_starting(&self, prefix: &str) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.starts_with(prefix))
            .collect()
    }

    fn job_dir(&self, job: &str) -> PathBuf {
        self.work.join(".agentheon").join("jobs").join(job)
    }

    fn job_file(&self, job: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.job_dir(job).join("job.json")).unwrap())
            .unwrap()
    }

    /// Wait until the job has a terminal address and return it.
    fn address(&self, job: &str) -> String {
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            if let Some(address) = self.job_file(job)["address"].as_str() {
                return address.to_owned();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("job {job} never got an address");
    }

    fn wait_for_call(&self, call: &str) {
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            if self.calls().iter().any(|c| c == call) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("no `hc {call}` call; calls: {:?}", self.calls());
    }
}

/// The server's command line and environment, without `--root` and
/// `--workdir`.
fn base_command(fx: &Fixture) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentheon-bridge"));
    cmd.arg("serve")
        .args([
            "--deadline",
            "60",
            "--grace",
            "1",
            "--progress-every",
            "1",
            "--status-every",
            "1",
        ])
        .args(["--log-level", "warn"])
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", fx.bin.display()))
        .env("FAKE_HC_DIR", &fx.fake)
        .env("AGENTHEON_CALLER", "zeus")
        .env("AGENTHEON_HARNESS", "opencode")
        .env("HC_SESSION", "fake-session")
        .env("HC_SOCKET", "/nonexistent/fake.sock");
    cmd
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    next_id: i64,
    /// Notifications received while waiting for responses.
    notes: Vec<Value>,
}

impl Server {
    /// Start with `--root` and `--workdir`; without a fake Herdr scope.
    fn start(fx: &Fixture, extra_env: &[(&str, &str)]) -> Self {
        let mut cmd = base_command(fx);
        cmd.env_remove("HC_SESSION").env_remove("HC_SOCKET");
        cmd.arg("--root")
            .arg(&fx.root)
            .arg("--workdir")
            .arg(&fx.work);
        for (key, value) in extra_env {
            cmd.env(key, value);
        }
        Self::spawn(cmd)
    }

    fn spawn(mut cmd: Command) -> Self {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let value: Value = serde_json::from_str(&line)
                    .unwrap_or_else(|e| panic!("stdout carried a non-JSON line {line:?}: {e}"));
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            rx,
            next_id: 1,
            notes: Vec::new(),
        }
    }

    /// Start with a fake Herdr scope, as a launcher would pass it.
    fn scoped(fx: &Fixture) -> Self {
        Self::start(
            fx,
            &[
                ("HC_SESSION", "fake-session"),
                ("HC_SOCKET", "/nonexistent/fake.sock"),
            ],
        )
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn recv(&mut self, timeout: Duration) -> Option<Value> {
        match self.rx.recv_timeout(timeout) {
            Ok(value) => Some(value),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => panic!("the server closed its stdout"),
        }
    }

    /// The response to request `id`; notifications seen meanwhile are kept.
    fn response(&mut self, id: i64, timeout: Duration) -> Value {
        let until = Instant::now() + timeout;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let message = self
                .recv(left)
                .unwrap_or_else(|| panic!("no response to request {id}"));
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
            self.notes.push(message);
        }
    }

    fn send_request(&mut self, method: &str, params: Value) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.send_request(method, params);
        self.response(id, Duration::from_secs(30))
    }

    fn initialize(&mut self) -> Value {
        let response = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "mcp-stdio-test", "version": "0" }
            }),
        );
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        response
    }

    /// Call a tool; return its result object.
    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let response = self.request(
            "tools/call",
            json!({ "name": tool, "arguments": arguments }),
        );
        response
            .get("result")
            .cloned()
            .unwrap_or_else(|| panic!("tools/call {tool} failed: {response}"))
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        // Reap it, so its pid no longer counts as alive.
        let _ = self.child.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn structured(result: &Value) -> &Value {
    result
        .get("structuredContent")
        .unwrap_or_else(|| panic!("no structuredContent in {result}"))
}

fn is_error(result: &Value) -> bool {
    result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn start_artemis(server: &mut Server) -> (String, String) {
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert!(!is_error(&result), "{result}");
    let out = structured(&result);
    assert_eq!(out["status"], "running");
    (
        out["job"].as_str().unwrap().to_owned(),
        out["terminal"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn discover_before_initialize_then_the_four_tools() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    // Claude, Copilot and Codex probe with server/discover first (#102).
    let id = server.send_request("server/discover", json!({}));
    let probe = server.response(id, Duration::from_secs(10));
    assert!(
        probe.get("result").is_some() || probe.get("error").is_some(),
        "{probe}"
    );

    let init = server.initialize();
    assert_eq!(init["result"]["serverInfo"]["name"], "agentheon", "{init}");
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    let tools = server.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "delegate",
            "delegate_cancel",
            "delegate_start",
            "delegate_wait"
        ]
    );
}

#[test]
fn refusals_start_no_process() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let cases = [
        ("nobody", HANDOFF, "unknown_deity"),
        ("hades", HANDOFF, "not_in_handoffs"),
        ("themis", HANDOFF, "unknown_harness"),
        ("hera", HANDOFF, "ineligible_tier"),
        ("poseidon", HANDOFF, "unsupported_launch"),
        ("nemesis", HANDOFF, "missing_persona"),
        ("artemis", "please test things", "invalid_handoff"),
    ];
    for (deity, handoff, code) in cases {
        for tool in ["delegate", "delegate_start"] {
            let result = server.call(tool, json!({ "deity": deity, "handoff": handoff }));
            assert!(is_error(&result), "{tool} {deity}: {result}");
            let out = structured(&result);
            assert_eq!(out["status"], "refused", "{tool} {deity}: {out}");
            assert_eq!(out["code"], code, "{tool} {deity}: {out}");
        }
    }
    // The caller's identity is not a tool argument: an extra `caller` changes nothing.
    let result = server.call(
        "delegate_start",
        json!({ "deity": "hades", "handoff": HANDOFF, "caller": "hades" }),
    );
    assert_eq!(structured(&result)["code"], "not_in_handoffs");
    assert!(fx.calls().is_empty(), "hc was called: {:?}", fx.calls());
}

#[test]
fn a_specialist_caller_cannot_delegate() {
    let fx = fixture();
    // Argus is a specialist: no delegate capability.
    let mut server = Server::start(
        &fx,
        &[
            ("AGENTHEON_CALLER", "argus"),
            ("AGENTHEON_HARNESS", "claude"),
            ("HC_SESSION", "fake-session"),
        ],
    );
    server.initialize();
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert!(is_error(&result), "{result}");
    assert_eq!(structured(&result)["code"], "caller_cannot_delegate");
    assert!(fx.calls().is_empty(), "hc was called: {:?}", fx.calls());
}

#[test]
fn zeus_reaches_a_deity_through_an_executive_and_the_executive_its_own_handoffs() {
    let fx = fixture();
    let mut zeus = Server::scoped(&fx);
    zeus.initialize();
    // apollo is a handoff of hyperion, not of zeus: one server serves the
    // whole Zeus session, and a native subagent calls as zeus.
    let result = zeus.call(
        "delegate_start",
        json!({ "deity": "apollo", "handoff": HANDOFF }),
    );
    assert!(!is_error(&result), "{result}");
    let out = structured(&result);
    assert_eq!(out["status"], "running", "{out}");
    let job = out["job"].as_str().unwrap().to_owned();
    fx.address(&job);
    let runs = fx.calls_starting("run ");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(
        runs[0].contains("AGENTHEON_CALLER=apollo AGENTHEON_HARNESS=opencode"),
        "{}",
        runs[0]
    );
    let cancel = zeus.call("delegate_cancel", json!({ "job": job }));
    assert_eq!(structured(&cancel)["status"], "cancelled", "{cancel}");

    // An executive reaches its direct handoffs only.
    let mut hyperion = Server::start(
        &fx,
        &[
            ("AGENTHEON_CALLER", "hyperion"),
            ("AGENTHEON_HARNESS", "opencode"),
            ("HC_SESSION", "fake-session"),
        ],
    );
    hyperion.initialize();
    let result = hyperion.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert!(is_error(&result), "{result}");
    assert_eq!(structured(&result)["code"], "not_in_handoffs");
    assert_eq!(fx.calls_starting("run ").len(), 1, "{:?}", fx.calls());
}

#[test]
fn no_herdr_scope_refuses_every_start() {
    let fx = fixture();
    let mut server = Server::start(&fx, &[]);
    server.initialize();
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert!(is_error(&result));
    assert_eq!(structured(&result)["code"], "herdr_scope_unresolved");
    assert!(fx.calls().is_empty());
}

#[test]
fn two_started_jobs_run_side_by_side_and_return_their_verdicts() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let (job_a, terminal_a) = start_artemis(&mut server);
    let (job_b, terminal_b) = start_artemis(&mut server);
    assert_ne!(job_a, job_b);
    assert_ne!(terminal_a, terminal_b);
    let address_a = fx.address(&job_a);
    let address_b = fx.address(&job_b);
    assert_ne!(address_a, address_b);

    let runs = fx.calls_starting("run ");
    assert_eq!(runs.len(), 2, "{runs:?}");
    for (terminal, run) in [(&terminal_a, &runs), (&terminal_b, &runs)] {
        let line = run.iter().find(|r| r.contains(terminal.as_str())).unwrap();
        assert!(
            line.starts_with(&format!("run --bg --json --name {terminal} --cwd ")),
            "{line}"
        );
        let config = fx.root.join("plugins/agentheon/opencode");
        let expected = format!(
            " --no-notify -- env OPENCODE_CONFIG_DIR={} AGENTHEON_CALLER=artemis AGENTHEON_HARNESS=opencode \
             opencode run --standalone --agent artemis -- You are Artemis.",
            config.display()
        );
        assert!(line.contains(&expected), "{line}");
        assert!(line.contains("result.md"), "{line}");
        assert!(line.contains("verdict-template.md"), "{line}");
    }
    let copied = std::fs::read_to_string(fx.job_dir(&job_a).join("verdict-template.md")).unwrap();
    assert!(copied.starts_with("# Verdict: PASS ✅"), "{copied}");
    // The recorded Herdr scope is set on every hc call, nothing inherited.
    let env = std::fs::read_to_string(fx.fake.join("env.log")).unwrap();
    for line in env.lines() {
        assert!(line.contains("HC_SESSION=fake-session"), "{line}");
        assert!(!line.contains("HC_TERMINAL_ID"), "{line}");
    }

    let wait = server.call("delegate_wait", json!({ "job": job_a, "timeout": 1 }));
    assert!(!is_error(&wait));
    assert_eq!(structured(&wait)["status"], "running");

    std::fs::write(
        fx.job_dir(&job_a).join("result.md"),
        "# Verdict: PASS\n\nAll green.\n",
    )
    .unwrap();
    std::fs::write(
        fx.job_dir(&job_b).join("result.md"),
        "# Verdict: FAIL ❌\n\n1. fix it\n",
    )
    .unwrap();
    let a = server.call("delegate_wait", json!({ "job": job_a, "timeout": 20 }));
    let b = server.call("delegate_wait", json!({ "job": job_b, "timeout": 20 }));
    assert!(!is_error(&a), "{a}");
    assert!(!is_error(&b), "a FAIL verdict is not a tool error: {b}");
    assert_eq!(structured(&a)["status"], "done");
    assert_eq!(structured(&a)["verdict"], "PASS");
    assert_eq!(structured(&b)["status"], "done");
    assert_eq!(structured(&b)["verdict"], "FAIL");
    // Each deity's own terminal was stopped and removed, by address.
    for address in [&address_a, &address_b] {
        fx.wait_for_call(&format!("kill {address}"));
        fx.wait_for_call(&format!("rm {address}"));
    }
}

#[test]
fn wait_reattaches_after_a_bridge_restart() {
    let fx = fixture();
    let mut first = Server::scoped(&fx);
    first.initialize();
    let (job, _) = start_artemis(&mut first);
    let address = fx.address(&job);
    first.stop();
    assert_eq!(fx.job_file(&job)["state"], "running");

    let mut second = Server::scoped(&fx);
    second.initialize();
    std::fs::write(fx.job_dir(&job).join("result.md"), "# Verdict: PASS\n").unwrap();
    let result = second.call("delegate_wait", json!({ "job": job, "timeout": 20 }));
    assert!(!is_error(&result), "{result}");
    assert_eq!(structured(&result)["verdict"], "PASS");
    fx.wait_for_call(&format!("kill {address}"));
    assert_eq!(
        fx.calls_starting("run ").len(),
        1,
        "a re-attach never launches again"
    );

    let unknown = second.call("delegate_wait", json!({ "job": "../../etc", "timeout": 1 }));
    assert_eq!(structured(&unknown)["code"], "invalid_arguments");
}

#[test]
fn delegate_sends_progress_and_returns_the_verdict() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let jobs = fx.work.join(".agentheon").join("jobs");
    let writer = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            let found = std::fs::read_dir(&jobs).ok().and_then(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.join("job.json").is_file())
            });
            if let Some(dir) = found {
                std::thread::sleep(Duration::from_millis(2500));
                std::fs::write(dir.join("result.md"), "# Verdict: PASS\n").unwrap();
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("no job directory appeared");
    });
    let id = server.send_request(
        "tools/call",
        json!({
            "name": "delegate",
            "arguments": { "deity": "artemis", "handoff": HANDOFF },
            "_meta": { "progressToken": "tok-1" }
        }),
    );
    let response = server.response(id, Duration::from_secs(30));
    writer.join().unwrap();
    let result = &response["result"];
    assert!(!is_error(result), "{response}");
    assert_eq!(structured(result)["verdict"], "PASS");
    let progress: Vec<f64> = server
        .notes
        .iter()
        .filter(|n| n["method"] == "notifications/progress")
        .map(|n| {
            assert_eq!(n["params"]["progressToken"], "tok-1");
            n["params"]["progress"].as_f64().unwrap()
        })
        .collect();
    assert!(
        !progress.is_empty(),
        "no progress notification: {:?}",
        server.notes
    );
    assert!(progress.windows(2).all(|w| w[1] > w[0]), "{progress:?}");
}

#[test]
fn a_cancelled_call_stops_the_deity() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let id = server.send_request(
        "tools/call",
        json!({ "name": "delegate", "arguments": { "deity": "artemis", "handoff": HANDOFF } }),
    );
    let jobs = fx.work.join(".agentheon").join("jobs");
    let until = Instant::now() + Duration::from_secs(15);
    let job = loop {
        let found = std::fs::read_dir(&jobs).ok().and_then(|entries| {
            entries
                .flatten()
                .find(|e| e.path().join("job.json").is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
        });
        if let Some(job) = found {
            break job;
        }
        assert!(Instant::now() < until, "no job started");
        std::thread::sleep(Duration::from_millis(100));
    };
    let address = fx.address(&job);
    server.send(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/cancelled",
        "params": { "requestId": id, "reason": "the user pressed Esc" }
    }));
    fx.wait_for_call(&format!("kill {address}"));
    let until = Instant::now() + Duration::from_secs(15);
    while fx.job_file(&job)["state"] != "finished" {
        assert!(Instant::now() < until, "job never finished");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(fx.job_file(&job)["outcome"]["status"], "cancelled");
}

#[test]
fn delegate_cancel_stops_a_started_job() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let (job, _) = start_artemis(&mut server);
    let address = fx.address(&job);
    let result = server.call("delegate_cancel", json!({ "job": job }));
    assert!(is_error(&result), "a cancel is never a success: {result}");
    assert_eq!(structured(&result)["status"], "cancelled");
    fx.wait_for_call(&format!("kill {address}"));
}

#[test]
fn a_failed_launch_is_an_error_and_nothing_is_killed() {
    let fx = fixture();
    std::fs::write(fx.fake.join("fail-run"), "").unwrap();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let result = server.call(
        "delegate",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert!(is_error(&result), "{result}");
    let out = structured(&result);
    assert_eq!(out["status"], "launch_failed");
    assert!(
        out["error"].as_str().unwrap().contains("name_taken"),
        "{out}"
    );
    assert!(fx.calls_starting("kill").is_empty());
    assert!(fx.calls_starting("rm").is_empty());
}

#[test]
fn a_stalled_bridge_still_meets_its_deadline() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let started = Instant::now();
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF, "deadline_s": 5 }),
    );
    let job = structured(&result)["job"].as_str().unwrap().to_owned();
    let address = fx.address(&job);
    let pid = server.child.id().to_string();
    // Stop only the bridge, as #102 d1 did with kill -STOP.
    assert!(
        Command::new("kill")
            .args(["-STOP", &pid])
            .status()
            .unwrap()
            .success()
    );
    // Precondition: the bridge was stopped well before its deadline.
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "too slow to stop the bridge in time"
    );
    assert_eq!(fx.job_file(&job)["state"], "running");
    // The deity writes its verdict while the bridge is stopped, past the deadline.
    std::thread::sleep(Duration::from_secs(6).saturating_sub(started.elapsed()));
    std::fs::write(fx.job_dir(&job).join("result.md"), "# Verdict: PASS\n").unwrap();
    // The watchdog, in its own process, fires at deadline + grace (6 s).
    let marker = fx.job_dir(&job).join("watchdog.json");
    let until = Instant::now() + Duration::from_secs(15);
    while !marker.exists() {
        assert!(Instant::now() < until, "the watchdog never fired");
        std::thread::sleep(Duration::from_millis(100));
    }
    fx.wait_for_call(&format!("kill {address}"));
    assert!(
        Command::new("kill")
            .args(["-CONT", &pid])
            .status()
            .unwrap()
            .success()
    );

    let result = server.call("delegate_wait", json!({ "job": job, "timeout": 20 }));
    assert!(
        is_error(&result),
        "a late verdict is never a success: {result}"
    );
    let out = structured(&result);
    assert_eq!(out["status"], "deadline_exceeded", "{out}");
    assert!(out.get("verdict").is_none(), "{out}");
    assert_eq!(out["late_verdict"], "PASS", "{out}");
    assert_eq!(out["watchdog_fired"], true, "{out}");
    assert!(out["overrun_s"].as_f64().unwrap() > 0.0, "{out}");
}

/// Each harness gets its launch argv from agentheon.toml: the plugin, the
/// persona, the model and the task argv filled, never refused.
#[test]
fn every_harness_launches_with_its_task_argv() {
    let fx = fixture();
    let mut server = Server::scoped(&fx);
    server.initialize();
    let plugin = fx.root.join("plugins/agentheon");
    let cases = [
        (
            "argus",
            "claude",
            "claude --agent agentheon:argus -p -- You are Argus.".to_owned(),
        ),
        (
            "kairos",
            "codex",
            format!(
                "codex exec --ephemeral -m fake/codex-standard -c model_instructions_file={}/codex/kairos.md -- You are Kairos.",
                plugin.display()
            ),
        ),
        (
            "iris",
            "copilot",
            "copilot --no-auto-update --agent agentheon:iris --prompt=You are Iris.".to_owned(),
        ),
        (
            "helios",
            "grok",
            format!(
                "grok --agent {}/grok/helios.md --single=You are Helios.",
                plugin.display()
            ),
        ),
        (
            "hestia",
            "hermes",
            "hermes -p hestia chat --oneshot --query=You are Hestia.".to_owned(),
        ),
    ];
    for (deity, harness, argv) in &cases {
        // The table's environment, then the deity's own identity.
        let table_env = if *harness == "copilot" {
            "COPILOT_AUTO_UPDATE=false "
        } else {
            ""
        };
        let argv =
            format!("env {table_env}AGENTHEON_CALLER={deity} AGENTHEON_HARNESS={harness} {argv}");
        let result = server.call(
            "delegate_start",
            json!({ "deity": deity, "handoff": HANDOFF }),
        );
        assert!(!is_error(&result), "{deity}: {result}");
        let out = structured(&result);
        assert_eq!(out["harness"], *harness, "{out}");
        let terminal = out["terminal"].as_str().unwrap().to_owned();
        let job = out["job"].as_str().unwrap().to_owned();
        fx.address(&job);
        let run = fx
            .calls_starting("run ")
            .into_iter()
            .find(|r| r.contains(&terminal))
            .unwrap_or_else(|| panic!("no hc run for {deity}"));
        assert!(
            run.contains(&format!(" --no-notify -- {argv}")),
            "{deity}: {run}"
        );
        let cancel = server.call("delegate_cancel", json!({ "job": job }));
        assert_eq!(structured(&cancel)["status"], "cancelled", "{cancel}");
    }
}

/// An installed plugin is a copy with no checkout above it: the bridge finds
/// the checkout in AGENTHEON_ROOT, and a working directory in
/// AGENTHEON_WORKDIR, never in the plugin copy it was started in.
#[test]
fn root_and_workdir_come_from_the_environment_inside_a_plugin() {
    let fx = fixture();
    let plugin = fx.root.parent().unwrap().join("installed-plugin");
    std::fs::create_dir_all(&plugin).unwrap();

    // Neither root nor workdir: it serves, and refuses every delegation.
    let mut cmd = base_command(&fx);
    cmd.current_dir(&plugin).env("PLUGIN_ROOT", &plugin);
    let mut server = Server::spawn(cmd);
    server.initialize();
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert_eq!(structured(&result)["code"], "root_unresolved", "{result}");
    server.stop();

    // The root from AGENTHEON_ROOT, still no workdir: refused.
    let mut cmd = base_command(&fx);
    cmd.current_dir(&plugin)
        .env("PLUGIN_ROOT", &plugin)
        .env("AGENTHEON_ROOT", &fx.root);
    let mut server = Server::spawn(cmd);
    server.initialize();
    let result = server.call(
        "delegate_start",
        json!({ "deity": "artemis", "handoff": HANDOFF }),
    );
    assert_eq!(
        structured(&result)["code"],
        "workdir_unresolved",
        "{result}"
    );
    server.stop();
    assert!(fx.calls().is_empty(), "hc was called: {:?}", fx.calls());
    assert!(!plugin.join(".agentheon").exists());

    // Both from the environment: the deity runs in the workdir.
    let mut cmd = base_command(&fx);
    cmd.current_dir(&plugin)
        .env("PLUGIN_ROOT", &plugin)
        .env("AGENTHEON_ROOT", &fx.root)
        .env("AGENTHEON_WORKDIR", &fx.work);
    let mut server = Server::spawn(cmd);
    server.initialize();
    let (job, _) = start_artemis(&mut server);
    fx.address(&job);
    let run = fx.calls_starting("run ").pop().unwrap();
    assert!(
        run.contains(&format!(" --cwd {} ", fx.work.display())),
        "{run}"
    );
    assert!(fx.job_dir(&job).join("job.json").is_file());
    assert!(!plugin.join(".agentheon").exists());
}
