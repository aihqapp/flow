use super::{page::Page, valid_url};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

pub(super) const COMMANDS: &str = "Open URL | New tab URL | Switch tab N | Close tab | Back | Forward | Reload | Click #N | Fill #N with TEXT | Select #N with OPTION | Press enter in #N | Scroll up | Scroll down | Wait for PHRASE. Use press or set_value with a listed ref for exact controls. Read directly from observation, finish via done.";
pub(super) enum Step {
    Change(Value),
    Read(String),
    Wait(String),
    Undo(bool),
    Ask(String),
    Done(String),
}

fn valid_arg(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 4096
        && !text
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !crate::privacy::sensitive(text)
}

fn destination(arg: &str) -> Result<String> {
    let mut url = arg.to_owned();
    let host = arg.split('/').next().unwrap_or_default();
    if !arg.contains("://")
        && host.contains('.')
        && host.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        url = format!("https://{arg}");
    }
    ensure!(
        valid_url(&url),
        "Use an HTTP or HTTPS address without credentials."
    );
    Ok(url)
}

pub(super) fn parse(page: &Page, command: &str) -> Result<Step> {
    use Step::*;
    let cmd = command.trim();
    ensure!(valid_arg(cmd), "Invalid or sensitive browser command.");
    let lower = cmd.to_ascii_lowercase();
    let arg = |prefix: &str| cmd[prefix.len()..].trim();
    let read = |field: &str| Read(page.dom[field].as_str().unwrap_or_default().to_owned());
    Ok(match lower.as_str() {
        "read" | "read page" | "extract text" if page.dom["truncated"] == true => Read(format!(
            "{}\n[Only the first 40,000 characters are shown.]",
            page.dom["text"].as_str().unwrap()
        )),
        "read" | "read page" | "extract text" => read("text"),
        "read selection" => read("selection"),
        "extract tables" => read("tables"),
        "extract links" | "list links" | "show controls" => Read(
            page.controls()
                .iter()
                .filter(|c| lower == "show controls" || c["href"] != "")
                .map(|c| {
                    format!(
                        "{} · {} · {} {}",
                        c["ref"].as_str().unwrap(),
                        c["kind"],
                        c["name"],
                        c["href"]
                            .as_str()
                            .filter(|s| valid_url(s))
                            .unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        "list tabs" | "tabs" => Read(page.tab_list()),
        "wait" => Wait(String::new()),
        "undo" | "undo last" => Undo(false),
        "redo" => Undo(true),
        "reload" | "refresh" => Change(json!({"op":"reload"})),
        "scroll up" | "scroll down" => Change(
            json!({"op":"scroll","y":(page.dom["scroll"].as_f64().unwrap()+if lower.ends_with("up"){-600.}else{600.}).max(0.)}),
        ),
        "back" | "go back" | "forward" | "go forward" => {
            let e = if lower.ends_with("back") {
                &page.back
            } else {
                &page.forward
            };
            let url = e["url"].as_str().context("No page in that direction.")?;
            ensure!(
                valid_url(url) || url == "about:blank",
                "Blocked history address."
            );
            Change(json!({"op":"history","url":url,"id":e["id"]}))
        }
        "new tab" => Change(json!({"op":"new","url":"about:blank"})),
        "close tab" => {
            ensure!(page.tabs.len() > 1, "Use Finish to close the last tab.");
            Change(json!({"op":"close"}))
        }
        s if s.starts_with("find ") => {
            let needle = arg("find ").to_lowercase();
            let lines = page.dom["text"]
                .as_str()
                .unwrap()
                .lines()
                .filter(|s| s.to_lowercase().contains(&needle))
                .collect::<Vec<_>>();
            Read(if lines.is_empty() && page.dom["truncated"] == true {
                "No matches in the first 40,000 characters.".into()
            } else if lines.is_empty() {
                "No matches.".into()
            } else {
                lines.join("\n")
            })
        }
        s if s.starts_with("wait for ") => Wait(arg("wait for ").into()),
        s if s.starts_with("switch tab ") || s.starts_with("switch to tab ") => {
            let n = s
                .strip_prefix("switch tab ")
                .or_else(|| s.strip_prefix("switch to tab "))
                .unwrap()
                .trim()
                .parse::<usize>()
                .context("Use Switch tab NUMBER.")?;
            ensure!((1..=page.tabs.len()).contains(&n), "Unknown tab.");
            let t = &page.tabs[n - 1];
            Change(json!({"op":"switch","id":t["id"],"url":t["url"],"tab":n}))
        }
        s if s.starts_with("http://") || s.starts_with("https://") => {
            Change(json!({"op":"open","url":destination(cmd)?}))
        }
        s if s.starts_with("open ")
            || s.starts_with("go to ")
            || s.starts_with("new tab ")
            || s.starts_with("navigate to ") =>
        {
            let prefix = ["open ", "go to ", "new tab ", "navigate to "]
                .into_iter()
                .find(|p| s.starts_with(p))
                .unwrap();
            let url = destination(arg(prefix))?;
            Change(json!({"op":if prefix=="new tab "{"new"}else{"open"},"url":url}))
        }
        s if s.starts_with("fill ") || s.starts_with("select ") => {
            let (verb, _) = s.split_once(' ').unwrap();
            let i = s
                .find(" with ")
                .context("Use Fill NAME with TEXT or Select NAME with OPTION.")?;
            ensure!(i > verb.len() + 1, "Choose a field before with.");
            let c = page.resolve(cmd[verb.len() + 1..i].trim())?;
            let text = cmd[i + 6..].trim();
            let value = if verb == "select" {
                let mut options = c["options"].as_array().unwrap().iter().filter(|o| {
                    o["disabled"] == false && (o["label"] == text || o["value"] == text)
                });
                let opt = options.next().context("No matching option.")?;
                ensure!(
                    options.next().is_none()
                        && c["options"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .filter(|o| o["value"] == opt["value"])
                            .count()
                            == 1,
                    "Ambiguous option."
                );
                opt["value"].as_str().unwrap()
            } else {
                ensure!(
                    c["editable"] == true && valid_arg(text),
                    "Expected an editable field and text."
                );
                text
            };
            Change(json!({"op":"fill","ref":c["ref"],"value":value,"name":c["name"],"label":text}))
        }
        s if s.starts_with("click ") || s.starts_with("press ") || s.starts_with("submit ") => {
            let enter = s.starts_with("press enter in ");
            let submit = enter || s.starts_with("submit ");
            let c = page.resolve(if enter {
                arg("press enter in ")
            } else {
                cmd.split_once(' ').unwrap().1.trim()
            })?;
            let url = if c["href"] != "" {
                &c["href"]
            } else {
                &c["form"]
            };
            ensure!(!submit || c["form"] != "", "Expected a form control.");
            ensure!(
                url == "" || url.as_str().is_some_and(valid_url),
                "Unsupported or protected link or form."
            );
            Change(
                json!({"op":if submit{"submit"}else{"click"},"ref":c["ref"],"name":c["name"],"url":url,"submitter":c["submitter"]}),
            )
        }
        _ => bail!("Unknown browser command. See Browser commands."),
    })
}

pub(super) fn propose(page: &Page, reply: &Value) -> Result<Step> {
    let text = reply["text"].as_str().unwrap_or_default();
    let r = reply["ref"].as_str().unwrap_or_default();
    ensure!(
        !crate::privacy::sensitive(text),
        "Sensitive model response blocked."
    );
    match reply["kind"].as_str().unwrap_or_default() {
        "done" => Ok(Step::Done(text.into())),
        "question" => Ok(Step::Ask(text.into())),
        "browser" => match parse(page, text)? {
            // Local readouts can include a selection. A planner may only use
            // the filtered observation supplied on this turn.
            Step::Read(_) => bail!("Page readouts require an offline browser command."),
            action => Ok(action),
        },
        "press" => parse(page, &format!("click {r}")),
        "set_value" => parse(page, &format!("fill {r} with {text}")),
        "scroll" => parse(
            page,
            if reply["y"].as_i64().unwrap_or_default() > 0 {
                "scroll up"
            } else {
                "scroll down"
            },
        ),
        "wait" => Ok(Step::Wait(String::new())),
        _ => bail!("Planner proposed an unsupported browser action."),
    }
}
