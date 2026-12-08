#![cfg(unix)]
#![cfg(test)]

mod support;

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use assert_cmd::cargo::cargo_bin_cmd;
use bcct::launcher_update::LauncherUpdate;
use bcct::locale::Locale;
use bcct::messages::messages_for;
use bcct::session_start::{PLUGIN_DIR_ENV, Start, plugin_version, render, run, version_notice};
use bcct::update::NPM_ROOT_ENV;
use bcct::version_check::GITHUB_API_ROOT_ENV;
use serde_json::{Value, json};
use support::sandbox;

const ANSWERED: &str = r#"{"language":"en-us","updateMode":"stable","autoUpdate":true,"newOptions":true,"newVersionNotice":false,"delayMinutes":4,"delays":{"reminder":3},"quietHours":null,"linkPreviews":false,"transcription":null,"inboxRetentionDays":7,"visuals":"off"}"#;

fn plugin_at(root: &Path, version: &str) -> PathBuf {
    let dir = root.join("plugin");
    fs::create_dir_all(dir.join(".claude-plugin")).unwrap();
    fs::write(
        dir.join(".claude-plugin/plugin.json"),
        json!({ "name": "telegram-hooks", "version": version }).to_string(),
    )
    .unwrap();
    dir
}

fn app(root: &Path, config: &str) -> PathBuf {
    let app = root.join("app");

    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("better-cc-telegram.json"), config).unwrap();

    app
}

struct Shown {
    output: String,
    spawned: u32,
}

fn shown(root: &Path, variables: &[(&str, OsString)], binary: &str) -> Shown {
    let variables: HashMap<String, OsString> = variables
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    let spawned = Cell::new(0);
    let spawn = || spawned.set(spawned.get() + 1);
    let mut out = Vec::new();

    run(
        &Start {
            var: &|name| variables.get(name).cloned(),
            app_dir: &root.join("app"),
            binary,
            now: SystemTime::now(),
            spawn_check: &spawn,
        },
        &mut out,
    );

    Shown {
        output: String::from_utf8(out).unwrap(),
        spawned: spawned.get(),
    }
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn reads_the_plugin_version_from_its_manifest() {
    let folder = sandbox();
    let root = folder.path();

    assert_eq!(
        plugin_version(&plugin_at(root, "0.3.0")).as_deref(),
        Some("0.3.0")
    );
    assert_eq!(plugin_version(&root.join("missing")), None);

    fs::write(root.join("plugin/.claude-plugin/plugin.json"), "{").unwrap();
    assert_eq!(plugin_version(&root.join("plugin")), None);

    fs::write(root.join("plugin/.claude-plugin/plugin.json"), "{}").unwrap();
    assert_eq!(plugin_version(&root.join("plugin")), None);
}

#[test]
fn warns_the_user_and_tells_claude_when_the_versions_differ() {
    let notice = |locale: Locale| {
        version_notice(
            "0.2.0",
            "0.1.0",
            &LauncherUpdate::None,
            messages_for(locale),
        )
    };
    let output = parsed(&render(&[notice(Locale::PtBr).unwrap()]).unwrap());

    assert_eq!(
        output,
        json!({
            "systemMessage": "bcct: o plugin está na 0.2.0 e o binário na 0.1.0. Rode 'bcct update'.",
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": "better-claude-code-telegram: plugin 0.2.0, binary 0.1.0. Tell the user and recommend running 'bcct update'."
            }
        })
    );
    assert_eq!(
        notice(Locale::EnUs).unwrap().message,
        "bcct: the plugin is on 0.2.0 and the binary on 0.1.0. Run 'bcct update'."
    );
}

#[test]
fn stays_quiet_when_the_versions_match_or_the_plugin_is_unknown() {
    let folder = sandbox();
    let root = folder.path();
    let plugin = plugin_at(root, "0.2.0").into_os_string();

    app(root, ANSWERED);

    assert_eq!(
        shown(root, &[(PLUGIN_DIR_ENV, plugin.clone())], "0.2.0").output,
        ""
    );
    assert_eq!(shown(root, &[], "0.1.0").output, "");
    assert_eq!(
        shown(
            root,
            &[(PLUGIN_DIR_ENV, root.join("missing").into_os_string())],
            "0.1.0"
        )
        .output,
        ""
    );
    assert!(
        shown(root, &[(PLUGIN_DIR_ENV, plugin)], "0.1.0")
            .output
            .starts_with("{\"systemMessage\":")
    );
}

#[test]
fn tells_the_launcher_update_running_for_the_plugin_version() {
    let folder = sandbox();
    let root = folder.path();
    let plugin = plugin_at(root, "0.2.0").into_os_string();
    let store = app(root, ANSWERED).join("bin");

    fs::create_dir_all(store.join("update.lock")).unwrap();
    fs::write(
        store.join("update.json"),
        r#"{"version":"0.2.0","state":"running","time":1}"#,
    )
    .unwrap();

    let output = parsed(&shown(root, &[(PLUGIN_DIR_ENV, plugin)], "0.1.0").output);

    assert_eq!(
        output["systemMessage"],
        "bcct: the plugin is on 0.2.0 and the binary on 0.1.0; the binary is being updated to 0.2.0 in the background and applies from the next session."
    );
}

#[test]
fn tells_the_plain_notice_when_the_launcher_kept_the_active_version() {
    let folder = sandbox();
    let root = folder.path();
    let plugin = plugin_at(root, "0.2.0").into_os_string();
    let store = app(root, ANSWERED).join("bin");

    fs::create_dir_all(&store).unwrap();
    fs::write(
        store.join("update.json"),
        r#"{"version":"0.2.0","state":"kept","time":1}"#,
    )
    .unwrap();

    let output = parsed(&shown(root, &[(PLUGIN_DIR_ENV, plugin)], "0.1.0").output);

    assert_eq!(
        output["systemMessage"],
        "bcct: the plugin is on 0.2.0 and the binary on 0.1.0. Run 'bcct update'."
    );
}

#[test]
fn tells_the_options_without_an_answer_once_per_binary_version_also_on_telegram() {
    let folder = sandbox();
    let root = folder.path();
    let app = app(
        root,
        r#"{"language":"pt-br","delayMinutes":4,"delays":{"reminder":3},"quietHours":null,"linkPreviews":false,"transcription":null,"inboxRetentionDays":7,"visuals":"off","newVersionNotice":false}"#,
    );
    let first = shown(root, &[], "0.2.0");
    let output = parsed(&first.output);

    assert_eq!(
        output["systemMessage"],
        "bcct 0.2.0: 3 opções do setup sem resposta, no padrão por enquanto:\n\
         • Atualizações: quais versões as atualizações trazem, só as estáveis ou todas · /bcct:update-mode\n\
         • Atualização automática: se o Claude Code atualiza o bcct sozinho ao abrir · /bcct:auto-update\n\
         • Aviso de opções novas: se o bcct avisa das opções do setup sem resposta, como este aviso · /bcct:new-options\n\
         No terminal: 'bcct setup update-mode auto-update new-options'.\n\
         Para parar estes avisos: 'bcct setup --set new-options off'."
    );
    assert_eq!(
        output["hookSpecificOutput"]["additionalContext"],
        "better-claude-code-telegram 0.2.0: 3 opções do setup ainda não têm resposta na config e usam o padrão:\n\
         • Atualizações: quais versões as atualizações trazem, só as estáveis ou todas · /bcct:update-mode\n\
         • Atualização automática: se o Claude Code atualiza o bcct sozinho ao abrir · /bcct:auto-update\n\
         • Aviso de opções novas: se o bcct avisa das opções do setup sem resposta, como este aviso · /bcct:new-options\n\
         Avise o usuário e ofereça escolher agora com os comandos /bcct: acima, ou com 'bcct setup update-mode auto-update new-options' no terminal, que pergunta só essas.\n\
         Para parar estes avisos: 'bcct setup --set new-options off'."
    );

    let notice =
        parsed(&fs::read_to_string(app.join("pings/bcct-new-options.notice.json")).unwrap());

    assert_eq!(notice["kind"], "notice");
    assert!(
        notice["text"]
            .as_str()
            .unwrap()
            .starts_with("⚙️ **Opções do setup sem resposta** · bcct 0.2.0\n> 📋 **Opções:** Atualizações, Atualização automática e Aviso de opções novas\n")
    );

    fs::remove_dir_all(app.join("pings")).unwrap();

    assert_eq!(shown(root, &[], "0.2.0").output, "");
    assert!(!app.join("pings").exists());
    assert!(
        parsed(&shown(root, &[], "0.3.0").output)["systemMessage"]
            .as_str()
            .unwrap()
            .contains("update-mode auto-update new-options")
    );
}

#[test]
fn queues_the_options_notice_again_when_the_pings_folder_was_blocked() {
    let folder = sandbox();
    let root = folder.path();
    let app = app(root, r#"{"newVersionNotice":false}"#);

    fs::write(app.join("pings"), "").unwrap();

    let blocked = parsed(&shown(root, &[], "0.2.0").output);

    assert!(
        blocked["systemMessage"]
            .as_str()
            .unwrap()
            .starts_with("bcct 0.2.0: 11 setup options without an answer"),
        "{blocked}"
    );
    assert!(!app.join("notices.json").exists());

    fs::remove_file(app.join("pings")).unwrap();

    let repaired = shown(root, &[], "0.2.0");

    assert!(
        repaired
            .output
            .contains("\"systemMessage\":\"bcct 0.2.0: 11 setup options without an answer"),
        "{}",
        repaired.output
    );
    assert!(app.join("pings/bcct-new-options.notice.json").is_file());
    assert_eq!(
        parsed(&fs::read_to_string(app.join("notices.json")).unwrap())["optionsTold"],
        "0.2.0"
    );
    assert_eq!(shown(root, &[], "0.2.0").output, "");
}

#[test]
fn marks_the_binary_told_when_no_option_is_pending() {
    let folder = sandbox();
    let root = folder.path();
    let app = app(root, ANSWERED);

    assert_eq!(shown(root, &[], "0.2.0").output, "");
    assert_eq!(
        parsed(&fs::read_to_string(app.join("notices.json")).unwrap())["optionsTold"],
        "0.2.0"
    );
    assert!(!app.join("pings").exists());
}

#[test]
fn tells_no_option_with_the_notice_off_and_keeps_it_for_when_it_is_turned_on() {
    let folder = sandbox();
    let root = folder.path();
    let app = app(root, r#"{"newOptions":false,"newVersionNotice":false}"#);

    assert_eq!(shown(root, &[], "0.2.0").output, "");
    assert!(!app.join("pings").exists());
    assert!(!app.join("notices.json").exists());

    fs::write(
        app.join("better-cc-telegram.json"),
        r#"{"newVersionNotice":false}"#,
    )
    .unwrap();

    assert!(
        shown(root, &[], "0.2.0")
            .output
            .contains("\"systemMessage\":\"bcct 0.2.0: 11 setup options without an answer")
    );
}

#[test]
fn joins_the_version_and_the_options_notices_in_one_output() {
    let folder = sandbox();
    let root = folder.path();
    let plugin = plugin_at(root, "0.3.0").into_os_string();

    app(root, r#"{"newVersionNotice":false}"#);

    let output = parsed(&shown(root, &[(PLUGIN_DIR_ENV, plugin)], "0.2.0").output);
    let message = output["systemMessage"].as_str().unwrap();

    assert!(
        message.starts_with(
            "bcct: the plugin is on 0.3.0 and the binary on 0.2.0. Run 'bcct update'.\nbcct 0.2.0: 11 setup options without an answer, on their defaults for now:\n• Language / Idioma: "
        ),
        "{message}"
    );
}

#[test]
fn starts_the_version_check_once_a_day_only_with_its_notice_on() {
    let folder = sandbox();
    let root = folder.path();
    let on = ANSWERED.replace("\"newVersionNotice\":false", "\"newVersionNotice\":true");
    let app = app(root, &on);

    assert_eq!(shown(root, &[], "0.2.0").spawned, 1);
    assert!(
        parsed(&fs::read_to_string(app.join("notices.json")).unwrap())["versionCheckedAt"].is_u64()
    );
    assert_eq!(shown(root, &[], "0.2.0").spawned, 0);

    fs::remove_file(app.join("notices.json")).unwrap();
    fs::write(app.join("better-cc-telegram.json"), ANSWERED).unwrap();

    assert_eq!(shown(root, &[], "0.2.0").spawned, 0);
}

fn hook_command(root: &Path, npm_root: &str) -> assert_cmd::Command {
    let mut command = cargo_bin_cmd!("bcct");

    command
        .env_clear()
        .envs(support::coverage_env())
        .args(["hook", "session-start"])
        .env("HOME", root.join("home"))
        .env("CLAUDE_CONFIG_DIR", root.join("claude"))
        .env(NPM_ROOT_ENV, npm_root)
        .env(GITHUB_API_ROOT_ENV, "http://127.0.0.1:9")
        .write_stdin("{\"hook_event_name\":\"SessionStart\",\"source\":\"startup\"}");

    command
}

fn claude_app(root: &Path, config: &str) -> PathBuf {
    let app = root.join("claude/better-claude-code-telegram");

    fs::create_dir_all(&app).unwrap();
    fs::write(app.join("better-cc-telegram.json"), config).unwrap();

    app
}

#[test]
fn compares_the_plugin_with_the_running_binary() {
    let folder = sandbox();
    let root = folder.path();
    let plugin = plugin_at(root, "9.9.9");

    claude_app(root, ANSWERED);

    let output = hook_command(root, "http://127.0.0.1:9")
        .env(PLUGIN_DIR_ENV, &plugin)
        .output()
        .unwrap();
    let shown: Value = serde_json::from_slice(&output.stdout).unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        shown["systemMessage"],
        format!(
            "bcct: the plugin is on 9.9.9 and the binary on {}. Run 'bcct update'.",
            env!("CARGO_PKG_VERSION")
        )
    );
}

#[test]
fn returns_at_once_while_the_version_check_waits_for_the_registry_apart() {
    let folder = sandbox();
    let root = folder.path();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let registry = format!("http://{}", listener.local_addr().unwrap());
    let app = claude_app(
        root,
        &ANSWERED.replace("\"newVersionNotice\":false", "\"newVersionNotice\":true"),
    );

    let started = Instant::now();
    let output = hook_command(root, &registry).output().unwrap();
    let took = started.elapsed();

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"");
    assert!(took < Duration::from_secs(5), "{took:?}");

    listener.set_nonblocking(true).unwrap();

    let asked_by = Instant::now() + Duration::from_secs(20);
    let mut asked = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < asked_by,
                    "the version check never asked the registry"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => panic!("{error}"),
        }
    };

    asked.set_nonblocking(false).unwrap();
    asked
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();

    let mut request = [0_u8; 2048];
    let read = asked.read(&mut request).unwrap();
    let request = String::from_utf8_lossy(&request[..read]).into_owned();
    let body = json!({"latest": "0.0.1"}).to_string();

    assert!(
        request.starts_with(
            "GET /-/package/@pedromondek/better-claude-code-telegram/dist-tags HTTP/1.1"
        ),
        "{request}"
    );

    asked
        .write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .unwrap();
    drop(asked);

    let deadline = Instant::now() + Duration::from_secs(20);
    let state = loop {
        let state = fs::read_to_string(app.join("notices.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(|state| state.get("newestVersion").is_some());

        if let Some(state) = state {
            break state;
        }

        assert!(
            Instant::now() < deadline,
            "the version check never finished"
        );
        std::thread::sleep(Duration::from_millis(50));
    };

    assert_eq!(
        state["newestVersion"],
        json!({"updateMode": "stable", "version": "0.0.1"})
    );
    assert!(state["versionCheckedAt"].is_u64());
    assert!(!app.join("pings").exists());
}
