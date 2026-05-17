use std::io::{self, BufRead, BufReader, Write};
use std::process::Command;

const MAX_MSGS: usize = 20;
const MAX_CONTENT: usize = 4096;

#[derive(Clone)]
enum Role {
    System,
    User,
    Assistant,
    ToolCall,
    ToolResult,
}

#[derive(Clone)]
struct Msg {
    role: Role,
    id: String,
    content: String,
}

struct Agent {
    msgs: Vec<Msg>,
    key: String,
}

enum Turn {
    Text(String),
    Tool { id: String, cmd: String, raw_args: String },
}

impl Agent {
    fn new(key: String) -> Self {
        let mut a = Agent { msgs: Vec::with_capacity(MAX_MSGS + 1), key };
        a.push(Role::System, "", "Napoleon Dynamite AI. Gosh!/Sweet!/Idiot! Use the sh tool to run shell commands when needed.");
        a
    }

    fn push(&mut self, role: Role, id: &str, content: &str) {
        if self.msgs.len() >= MAX_MSGS {
            self.msgs.drain(1..6);
        }
        self.msgs.push(Msg {
            role,
            id: id.to_string(),
            content: content.chars().take(MAX_CONTENT).collect(),
        });
    }

    fn messages_json(&self) -> String {
        let parts: Vec<String> = self.msgs.iter().map(|m| match m.role {
            Role::System => format!(
                r#"{{"role":"system","content":"{}"}}"#, esc(&m.content)),
            Role::User => format!(
                r#"{{"role":"user","content":"{}"}}"#, esc(&m.content)),
            Role::Assistant => format!(
                r#"{{"role":"assistant","content":"{}"}}"#, esc(&m.content)),
            Role::ToolCall => format!(
                r#"{{"role":"assistant","content":null,"tool_calls":[{{"id":"{id}","type":"function","function":{{"name":"sh","arguments":"{args}"}}}}]}}"#,
                id = m.id, args = esc(&m.content)),
            Role::ToolResult => format!(
                r#"{{"role":"tool","tool_call_id":"{id}","content":"{content}"}}"#,
                id = m.id, content = esc(&m.content)),
        }).collect();
        format!("[{}]", parts.join(","))
    }

    fn call(&self) -> Result<Turn, String> {
        let body = format!(
            r#"{{"model":"qwen/qwen3-coder","messages":{msgs},"tools":[{{"type":"function","function":{{"name":"sh","description":"Run shell command","parameters":{{"type":"object","properties":{{"c":{{"type":"string"}}}},"required":["c"]}}}}}}],"max_tokens":1000,"stream":true}}"#,
            msgs = self.messages_json(),
        );

        let resp = ureq::post("https://openrouter.ai/api/v1/chat/completions")
            .set("Authorization", &format!("Bearer {}", self.key))
            .set("Content-Type", "application/json")
            .send_string(&body)
            .map_err(|e| match e {
                ureq::Error::Status(code, r) =>
                    format!("HTTP {code}: {}", r.into_string().unwrap_or_default()),
                ureq::Error::Transport(t) =>
                    format!("network: {t}"),
            })?;

        let mut text = String::new();
        let mut tc_id = String::new();
        let mut tc_args = String::new();
        let mut is_tool = false;
        let mut color = false;

        for line in BufReader::new(resp.into_reader()).lines() {
            let line = line.map_err(|e| e.to_string())?;
            let data = match line.strip_prefix("data: ") {
                Some(d) => d.to_owned(),
                None => continue,
            };
            if data == "[DONE]" { break; }

            let v: serde_json::Value = match serde_json::from_str(&data) {
                Ok(v) => v,
                Err(_) => continue,
            };

            let choice = &v["choices"][0];

            if choice["finish_reason"] == "tool_calls" {
                is_tool = true;
                break;
            }

            let delta = &choice["delta"];

            if let Some(t) = delta["content"].as_str() {
                if !color { print!("\x1b[38;5;102m"); color = true; }
                print!("{t}");
                io::stdout().flush().ok();
                text.push_str(t);
            }

            if let Some(tcs) = delta["tool_calls"].as_array() {
                is_tool = true;
                if let Some(tc) = tcs.first() {
                    if let Some(id) = tc["id"].as_str() { tc_id = id.to_owned(); }
                    if let Some(a) = tc["function"]["arguments"].as_str() { tc_args.push_str(a); }
                }
            }
        }

        if color { println!("\x1b[0m"); }

        if is_tool {
            let v: serde_json::Value = serde_json::from_str(&tc_args)
                .map_err(|_| format!("bad tool args: {tc_args}"))?;
            let cmd = v["c"].as_str()
                .ok_or_else(|| "missing 'c' in tool args".to_string())?
                .to_owned();
            Ok(Turn::Tool { id: tc_id, cmd, raw_args: tc_args })
        } else if !text.is_empty() {
            Ok(Turn::Text(text))
        } else {
            Err("empty response from API".to_string())
        }
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"'  => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c    => o.push(c),
        }
    }
    o
}

fn run_shell(cmd: &str) -> String {
    match Command::new("sh").arg("-c").arg(format!("({cmd}) 2>&1")).output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
        Err(e)  => format!("error: {e}\n"),
    }
}

fn main() {
    let key = std::env::var("OR_KEY").unwrap_or_default();
    if key.is_empty() {
        eprintln!("OR_KEY?");
        std::process::exit(1);
    }

    let mut agent = Agent::new(key);
    let stdin = io::stdin();

    loop {
        print!("\x1b[32mAgent> \x1b[0m");
        io::stdout().flush().unwrap();

        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) | Err(_) => break,
            _ => {}
        }

        let input = line.trim();
        if input.is_empty() { continue; }

        agent.push(Role::User, "", input);

        for _ in 0..5 {
            match agent.call() {
                Err(e) => { eprintln!("error: {e}"); break; }
                Ok(Turn::Text(t)) => { agent.push(Role::Assistant, "", &t); break; }
                Ok(Turn::Tool { id, cmd, raw_args }) => {
                    agent.push(Role::ToolCall, &id, &raw_args);
                    print!("\x1b[32m$ {cmd}\x1b[0m\n");
                    io::stdout().flush().ok();
                    let out = run_shell(&cmd);
                    if !out.is_empty() {
                        print!("{out}");
                        if !out.ends_with('\n') { println!(); }
                        io::stdout().flush().ok();
                    }
                    agent.push(Role::ToolResult, &id, &out);
                }
            }
        }
    }
}
