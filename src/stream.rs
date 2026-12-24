use crate::client::{Reply, StreamInfo, Usage};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::io::BufRead;
use std::time::{Duration, Instant};

// Reconstruct only displayable fields. A partial escape or an unfinished property
// simply keeps the last preview until the next fragment arrives.
fn preview(name: &str, input: &Value) -> Option<Value> {
    let (target, source) = match name {
        "Write" => ("file_path", "content"),
        "Edit" => ("file_path", "new_string"),
        "Read" => ("file_path", ""),
        "Search" | "WebSearch" => ("query", ""),
        "Browser" => ("action", ""),
        "Bash" => ("", "command"),
        "UpdatePlan" | "Recall" => ("", ""),
        _ => return None,
    };
    let field = |key: &str| {
        if key.is_empty() {
            ""
        } else {
            input[key].as_str().unwrap_or("")
        }
    };
    let label = field(target);
    let code = field(source);
    let tail = &code[code.ceil_char_boundary(code.len().saturating_sub(1200))..];
    let from = tail.rmatch_indices('\n').nth(5).map_or(0, |(i, _)| i + 1);
    Some(
        json!({"name":name,"label":&label[..label.floor_char_boundary(label.len().min(300))],
        "preview":&tail[from..],"lines":code.lines().count(),"bytes":code.len()}),
    )
}

fn partial_input(raw: &str) -> Option<Value> {
    // Only top-level string fields can contribute. Never use this for execution.
    let mut buf = raw.trim_start().to_owned();
    if buf.ends_with('}')
        && let Ok(v) = serde_json::from_str(&buf)
    {
        return Some(v);
    }
    if buf.ends_with('"') {
        buf.push('}');
        if let Ok(v) = serde_json::from_str(&buf) {
            return Some(v);
        }
        buf.pop();
    }
    buf.push_str("\"}");
    serde_json::from_str(&buf).ok()
}

/// Decode the Messages stream before handing a complete assistant turn to the solver.
/// Never forward internal reasoning, raw tool JSON or error bodies to a display.
pub fn read(
    reader: impl BufRead,
    emit: &dyn Fn(&str),
    progress: Option<&crate::client::ProgressSink<'_>>,
    counter: Option<&dyn Fn(&str)>,
) -> Result<Reply> {
    let count = |s: &str| {
        if let Some(cb) = counter
            && !s.is_empty()
        {
            cb(s);
        }
    };
    let mut blocks: Vec<Value> = vec![];
    let mut usage = json!({});
    let mut reason = String::new();
    let mut json_input = String::new();
    let mut last_preview: Option<Instant> = None;
    let mut open = None;
    let mut started = false;
    let mut stopped = false;
    let mut invalid_input = false;
    for line in reader.lines() {
        let line = line?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            break;
        }
        let e: Value = serde_json::from_str(data).context("invalid stream frame")?;
        let index = e["index"].as_u64().map(|n| n as usize);
        match e["type"].as_str().unwrap_or("") {
            "ping" => continue,
            "error" => bail!("model stream error"),
            "message_start" => {
                ensure!(!started, "duplicate message_start");
                started = true;
                usage = e["message"]["usage"].clone();
            }
            "content_block_start" => {
                ensure!(
                    started && open.is_none() && index == Some(blocks.len()),
                    "bad block start"
                );
                open = index;
                let b = e["content_block"].clone();
                // A provider may send the message envelope before prefill completes.
                if blocks.is_empty()
                    && let Some(show) = progress
                    && let Ok(counts) = Usage::parse(&usage)
                {
                    show(StreamInfo::Started(counts));
                }
                if let Some(kind @ ("text" | "thinking")) = b["type"].as_str() {
                    count(b[kind].as_str().unwrap_or(""));
                }
                if b["type"] == "text" {
                    emit(b["text"].as_str().unwrap_or(""));
                }
                if b["type"] == "tool_use"
                    && let Some(show) = progress
                    && let Some(v) = preview(b["name"].as_str().unwrap_or(""), &b["input"])
                {
                    show(StreamInfo::Tool(v));
                }
                last_preview = None;
                json_input.clear();
                blocks.push(b);
            }
            "content_block_delta" => {
                ensure!(open.is_some() && index == open, "bad block index");
                let d = &e["delta"];
                let block = blocks.last_mut().unwrap();
                let key = match d["type"].as_str().unwrap_or("") {
                    "input_json_delta" => {
                        ensure!(block["type"] == "tool_use", "tool delta outside tool");
                        let piece = d["partial_json"].as_str().context("missing tool input")?;
                        count(piece);
                        json_input.push_str(piece);
                        if let Some(show) = progress
                            && json_input.len() <= 256 * 1024
                            && last_preview
                                .is_none_or(|at| at.elapsed() >= Duration::from_millis(48))
                        {
                            last_preview = Some(Instant::now());
                            if let Some(input) = partial_input(&json_input)
                                && let Some(v) =
                                    preview(block["name"].as_str().unwrap_or(""), &input)
                            {
                                show(StreamInfo::Tool(v));
                            }
                        }
                        continue;
                    }
                    "thinking_delta" => "thinking",
                    "signature_delta" => "signature",
                    "text_delta" => {
                        ensure!(block["type"] == "text", "invalid text delta");
                        "text"
                    }
                    _ => continue,
                };
                let piece = d[key].as_str().unwrap_or("");
                if key != "signature" {
                    count(piece);
                }
                if key == "text" && !piece.is_empty() {
                    emit(piece)
                }
                if !block[key].is_string() {
                    block[key] = json!("");
                }
                if let Value::String(s) = &mut block[key] {
                    s.push_str(piece);
                }
            }
            "content_block_stop" => {
                ensure!(open.is_some() && open.take() == index, "bad block end");
                if !json_input.is_empty() {
                    // A generation can hit the token limit inside JSON. Drain
                    // through message_stop to get the true usage, then discard
                    // every call in this batch, even the earlier complete ones.
                    let Ok(input @ Value::Object(_)) = serde_json::from_str(&json_input) else {
                        invalid_input = true;
                        continue;
                    };
                    let block = blocks.last_mut().unwrap();
                    if let Some(show) = progress
                        && let Some(v) = preview(block["name"].as_str().unwrap_or(""), &input)
                    {
                        show(StreamInfo::Tool(v));
                    }
                    block["input"] = input;
                }
            }
            "message_delta" => {
                if let Some(s) = e["delta"]["stop_reason"].as_str() {
                    reason = s.into();
                }
                if let Some(map) = e["usage"].as_object() {
                    for (k, v) in map {
                        if !v.is_null() {
                            usage[k] = v.clone();
                        }
                    }
                }
            }
            "message_stop" => {
                stopped = true;
                break;
            }
            _ => {}
        }
    }
    ensure!(
        started && stopped && open.is_none() && !reason.is_empty(),
        "incomplete model stream"
    );
    if invalid_input {
        blocks.clear();
        reason = "invalid_tool_input".into();
    }
    Ok(Reply {
        message: json!({"role":"assistant","content":blocks}),
        usage: Usage::parse(&usage)?,
        reason,
        http_ms: 0,
        retries: 0,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cut_tool_json_discards_the_entire_batch() {
        let wire = r#"data: {"type":"message_start","message":{"usage":{"input_tokens":11,"output_tokens":0}}}
data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","name":"Bash","input":{"command":"false"}}}
data: {"type":"content_block_stop","index":0}
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","name":"Bash","input":{}}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{"}}
data: {"type":"content_block_stop","index":1}
data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":23}}
data: {"type":"message_stop"}
"#;
        let r = read(wire.as_bytes(), &|_| {}, None, None).unwrap();
        assert_eq!(r.message["content"], json!([]));
        assert_eq!(r.reason, "invalid_tool_input");
        assert_eq!(r.usage.output, 23);
        assert!(
            read(
                wire.split("data: {\"type\":\"message_stop\"}")
                    .next()
                    .unwrap()
                    .as_bytes(),
                &|_| {},
                None,
                None
            )
            .is_err()
        );
    }
    #[test]
    fn stream_round_trip() {
        let wire = r#"event: message_start
data: {"type":"message_start","message":{"usage":{"input_tokens":2,"cache_read_input_tokens":33}}}
data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}
data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"private"}}
data: {"type":"content_block_stop","index":0}
data: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"你好"}}
data: {"type":"content_block_stop","index":1}
data: {"type":"content_block_start","index":2,"content_block":{"type":"tool_use","input":{},"name":"Read","id":"t"}}
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"file_"}}
data: {"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"path\":\"a\"}"}}
data: {"type":"content_block_stop","index":2}
data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":12}}
data: {"type":"message_stop"}
"#;
        let shown = std::cell::RefCell::new(String::new());
        let measured = std::cell::RefCell::new(String::new());
        let r = read(
            wire.as_bytes(),
            &|s| shown.borrow_mut().push_str(s),
            None,
            Some(&|s| measured.borrow_mut().push_str(s)),
        )
        .unwrap();
        assert_eq!(measured.into_inner(), r#"private你好{"file_path":"a"}"#);
        assert_eq!(shown.into_inner(), "你好");
        assert_eq!(r.message["content"][2]["input"]["file_path"], "a");
        assert_eq!((r.usage.input, r.usage.output), (35, 12));
        assert!(
            read(
                wire.split("data: {\"type\":\"message_stop\"}")
                    .next()
                    .unwrap()
                    .as_bytes(),
                &|_| {},
                None,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn streams_only_public_tool_fields_while_completing_real_input() {
        let wire = r#"data: {"type":"message_start","message":{"usage":{"input_tokens":2}}}
data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"hidden"}}
data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hidden"}}
data: {"type":"content_block_stop","index":0}
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","input":{},"name":"Edit","id":"t"}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"file_path\":\"a.js\",\"old_string\":\"hidden\",\"new_string\":\"第一行\\n二"}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"三\"}"}}
data: {"type":"content_block_stop","index":1}
data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":12}}
data: {"type":"message_stop"}
"#;
        let frames = std::sync::Mutex::new(Vec::new());
        let r = read(
            wire.as_bytes(),
            &|_| panic!(),
            Some(&|v| {
                if let StreamInfo::Tool(v) = v {
                    frames.lock().unwrap().push(v)
                }
            }),
            None,
        )
        .unwrap();
        let shown = frames.into_inner().unwrap();
        assert_eq!(shown[1]["label"], "a.js");
        assert_eq!(shown[1]["preview"], "第一行\n二");
        assert_eq!(shown.last().unwrap()["preview"], "第一行\n二三");
        assert!(!json!(shown).to_string().contains("hidden"));
        assert_eq!(r.message["content"][1]["input"]["old_string"], "hidden");
        assert!(preview("Unknown", &json!({"content":"test"})).is_none());
        assert!(partial_input("{\"content\":\"\\u0").is_none());
        assert_eq!(
            preview("Write", &json!({"content":"你".repeat(2000)})).unwrap()["preview"]
                .as_str()
                .unwrap()
                .len(),
            1200
        );
    }
}
