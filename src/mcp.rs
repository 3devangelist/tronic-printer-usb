//! The MCP (Model Context Protocol) side of `tronic-mcp`: JSON-RPC over lines of text. An
//! assistant lists the tools, calls one, and this turns the call into a print job for the
//! running Tronic Printer USB app. Everything here is pure: the job is handed to a `call` function,
//! so the whole protocol is tested without a printer.

use serde_json::{Value, json};

use crate::jobspec::{is_reserved, Job, ParagraphSpec, QrSpec, FONTS, PICTOGRAMS, SHAPES, THEMES};
use crate::mcp_setup::SERVER_NAME;

/// The spices of `render::pictures`, for the assistant to choose from. A test keeps them in step.
pub const SPICES: &str = "cinnamon, star-anise, cloves, nutmeg, vanilla, cardamom, ginger, turmeric, chilli, bell-pepper, pepper, cumin, bay-leaf, oregano, basil, rosemary, thyme, parsley, coriander, mint, sage, dill, garlic, onion, salt, sugar, flour, rice, lentils, beans, coffee-beans, tea, cocoa, honey, olive-oil, lemon, almonds, walnuts, hazelnuts, cashews, peanuts, mustard";

/// The MCP revision answered when the client does not ask for one we know.
pub const PROTOCOL: &str = "2024-11-05";
const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Prints on a 58 mm thermal roll: the head prints 48 mm of it (384 dots), black and white, paper costs money. \
Prefer short tickets. print_text for text (its paragraphs mix fonts and sizes on one label, its qr joins a QR code to it), print_code for a QR code or barcode, print_image for a picture file on this PC, \
printer_status to check the printer is detected before printing. The Tronic Printer USB app must be open, the printer on its USB cable and switched on.";

fn reply(id: Option<Value>, result: Value) -> Option<String> {
    let id = id?;
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

fn error(id: Option<Value>, code: i32, message: impl Into<String>) -> Option<String> {
    Some(json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "error": { "code": code, "message": message.into() } }).to_string())
}

/// "receipt [store, address, date]: A shop receipt…" for every theme but plain.
fn theme_help() -> String {
    THEMES.iter().filter(|t| t.0 != "plain").map(|(id, fields, what)| if fields.is_empty() { format!("{id}: {what}") } else { format!("{id} [{}]: {what}", fields.replace(',', ", ")) }).collect::<Vec<_>>().join("; ")
}

pub fn tools() -> Value {
    let theme_ids: Vec<&str> = THEMES.iter().map(|t| t.0).collect();
    let copies = json!({ "type": "integer", "minimum": 1, "maximum": 5, "description": "How many copies (default 1)." });
    let density = json!({ "type": "string", "enum": ["light", "medium", "dark"], "description": "How strongly the head burns. Default: what the app's window is set to. light is the gentlest on the printer." });
    let force = json!({ "type": "boolean", "description": "Allow more than 100 cm of paper for one ticket." });
    let space_after = json!({ "type": "number", "minimum": 0, "maximum": 50, "description": "Blank paper to leave below the print, in millimetres (8 dots each), for any kind of print. Default 0; more than 50 is cut to 50." });
    let size = json!({ "type": ["number", "string"], "description": "Letter size in points, 5 to 96, or small, medium (default, about 11 points), large, xl." });
    let align = json!({ "type": "string", "enum": ["left", "center", "right"] });
    let qr = json!({
        "type": "object",
        "description": "A QR code to join to the print, on the same label. It is always printed large enough to scan: too much data for the size is refused.",
        "properties": {
            "type": { "type": "string", "enum": ["text", "link", "wifi"], "description": "Default text. link adds https:// when it is missing. wifi makes a code that joins a network, from ssid, password and security." },
            "data": { "type": "string", "description": "The text or the link. At most about 84 characters for small, 213 for medium, 504 for large (fewer with accents)." },
            "ssid": { "type": "string", "description": "wifi: the name of the network." },
            "password": { "type": "string", "description": "wifi: its password, in clear." },
            "security": { "type": "string", "enum": ["wpa", "wep", "open"], "description": "wifi: default wpa, or open with no password." },
            "hidden": { "type": "boolean", "description": "wifi: the network does not announce its name." },
            "position": { "type": "string", "enum": ["below", "above", "left", "right"], "description": "Default below. left and right only work beside paragraphs or plain text, not with a theme, a picture or a barcode." },
            "size": { "type": "string", "enum": ["small", "medium", "large"], "description": "At most 17, 25 (default) or 36 mm across, white border included." },
            "align": { "type": "string", "enum": ["left", "center", "right"], "description": "For a code above or below. Default center." },
            "caption": { "type": "string", "description": "A line printed under the code." }
        }
    });
    let shapes: Vec<&str> = SHAPES.into_iter().chain(["same"]).collect();
    json!([
        {
            "name": "print_text",
            "description": "Print text on the thermal printer. Long text wraps to the 48 mm printable width (the roll is 58 mm); about 30 characters fit on a line at the default size. space_after_mm leaves blank paper below it.",
            "inputSchema": { "type": "object", "properties": {
                "text": { "type": "string", "description": "The text to print, all in one look. New lines are kept. Required unless there are paragraphs or a qr." },
                "paragraphs": {
                    "type": "array", "minItems": 1, "maxItems": 40,
                    "description": "Instead of text: paragraphs that each have their own look, like in a word processor. Not with a theme. Neighbours with invert make one black band. A word too long for the line shrinks its paragraph, to half the size at most.",
                    "items": { "type": "object", "required": ["text"], "properties": {
                        "text": { "type": "string", "description": format!("New lines are kept; empty leaves a blank line. A name between colons, like :heart-fill:, prints a pictogram as a character of the text. In the same way :qr=small=example.com: puts a QR code (small, medium or large), :barcode=code128=12345: a barcode (code128, code39 or ean13), :picture=20=C%3A/photo.png: a picture file 20 mm wide (auto or largest in place of the number too), and :divider: a dashed line; write a colon inside them as %3A and a percent sign as %25. Pictograms: {}. Spices and foods: {SPICES}. Every emoji too, by its English name with hyphens: :grinning-face:, :dog-face:, :heavy-black-heart:, and :flag-pt: for a flag. A name that does not exist prints as it is written.", PICTOGRAMS.join(", ")) },
                        "font": { "type": "string", "description": format!("Default sans. The name of any typeface installed on this computer (Arial, Segoe Print), or one of: {}.", FONTS.join(", ")) },
                        "size": size.clone(),
                        "align": align.clone(),
                        "bold": { "type": "boolean" },
                        "invert": { "type": "boolean", "description": "White on a black band." },
                        "beside": { "type": "boolean", "description": "On the same row as the paragraph before it, to its right: an item and its price, a pictogram and its name." },
                        "share": { "type": "number", "minimum": 0.05, "maximum": 20, "description": "How much of the row it takes next to the others on it. Default 1: a 3 beside a 1 takes three quarters." },
                        "decoration": { "type": "string", "enum": shapes, "description": "A shape drawn round it. The first 8 can be changed with shape: any polygon, star or seal. The next 11 are plain, and the others are ornate frames. All but the rectangles keep their proportions, so a long text gets smaller inside them. same puts it inside the shape of the paragraph before, so one shape goes round several." },
                        "filled": { "type": "boolean", "description": "One of the first 19 shapes, black with white text, instead of an outline. invert does the same." },
                        "shape": { "type": "object", "description": "Changes to the decoration.", "properties": {
                            "sides": { "type": "integer", "minimum": 3, "maximum": 24, "description": "First 8 shapes only: sides of a polygon, or points of a star or seal." },
                            "radius_mm": { "type": ["number", "string"], "description": "First 8 shapes only: radius of the corners, 0 to 10, or round." },
                            "depth": { "type": "integer", "minimum": 0, "maximum": 80, "description": "First 8 shapes only: 0 is a polygon, 40 a star; with round corners, a wavy seal or a flower." },
                            "line": { "type": "string", "enum": ["solid", "dashed", "dash-dot", "none"] },
                            "line_mm": { "type": "number", "minimum": 0.125, "maximum": 1.5, "description": "Thickness of the line. Default 0.5." },
                            "line_scale": { "type": "integer", "minimum": 25, "maximum": 200, "description": "Length of the dashes, in percent. Default 100." },
                            "width_mm": { "type": "number", "minimum": 4, "maximum": 150, "description": "Its size; the height follows, except for a rectangle. Never past its part of the label. Not given, it goes round the text." },
                            "height_mm": { "type": "number", "minimum": 4, "maximum": 150 }
                        } },
                        "width_mm": { "type": "number", "minimum": 3, "maximum": 150, "description": "A fixed width for this part of its row; the parts beside it without one share what is left. Across the paper there are 48 mm in all; lengthwise the label grows with it." },
                        "height_mm": { "type": "number", "minimum": 3, "maximum": 150, "description": "A fixed height for its row. Without a size the letters grow to fill it, on one line; with a size they keep it, and get smaller only when they do not fit." },
                        "valign": { "type": "string", "enum": ["top", "middle", "bottom"], "description": "Where the text stands in a part taller than it. Default middle." } } }
                },
                "lengthwise": { "type": "boolean", "description": "Print the paragraphs along the paper, turned 90 degrees, for long labels: 48 mm tall, as long as the text, at most 150 mm. A longer text wraps." },
                "length_mm": { "type": "number", "minimum": 10, "maximum": 150, "description": "With lengthwise: a fixed length. The text shrinks to fit." },
                "qr": qr.clone(),
                "font": { "type": "string", "description": format!("Default sans. Use mono for tables or code. The name of any typeface installed on this computer, or one of: {}.", FONTS.join(", ")) },
                "size": size,
                "align": align,
                "invert": { "type": "boolean", "description": "White text on a black background." },
                "theme": { "type": "string", "description": format!("Dress the text as a document instead of plain text (font, size and align are then ignored). The text is the main content; some themes read it line by line (receipt: 'Coffee 2.50'). Built-in themes ({}), with their optional fields: {}. The user may have added more as files in the app's themes folder: an unknown id is answered with the full list.", theme_ids.join(", "), theme_help()) },
                "fields": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Optional extras for the theme, by key, for example {\"store\": \"FRESH MART\"} for receipt. Left out, each has a sensible default." },
                "space_after_mm": space_after.clone(), "copies": copies, "density": density, "force": force } }
        },
        {
            "name": "print_code",
            "description": "Print a QR code or a barcode (Code 128, Code 39, EAN-13) with the text under it. space_after_mm leaves blank paper below it.",
            "inputSchema": { "type": "object", "required": ["text"], "properties": {
                "text": { "type": "string", "description": "What to encode: a link or text for QR; digits for EAN-13 (12 or 13 of them)." },
                "type": { "type": "string", "enum": ["qr", "code128", "code39", "ean13"], "description": "Default qr." },
                "error_correction": { "type": "string", "enum": ["L", "M", "Q", "H"], "description": "QR only. Default M." },
                "caption": { "type": "boolean", "description": "Print the text under the code (default true)." },
                "qr": qr.clone(),
                "space_after_mm": space_after.clone(), "copies": copies, "density": density, "force": force } }
        },
        {
            "name": "print_image",
            "description": "Print a picture file (png, jpg, bmp, gif, webp) from this PC, scaled to the paper width and dithered to black and white. space_before_mm leaves blank paper above the picture, space_after_mm below it.",
            "inputSchema": { "type": "object", "required": ["path"], "properties": {
                "path": { "type": "string", "description": "Absolute path of the picture on this PC." },
                "look": { "type": "string", "enum": ["photo", "meme", "line_art", "soft"], "description": "photo (default) for photographs, meme for high contrast, line_art for drawings and text, soft for gradients." },
                "brightness": { "type": "number", "minimum": -1, "maximum": 1, "description": "-1 darker to 1 lighter. Default 0." },
                "contrast": { "type": "number", "minimum": -1, "maximum": 1, "description": "-1 flatter to 1 punchier. Default 0." },
                "invert": { "type": "boolean" },
                "rotate": { "type": "integer", "enum": [0, 90, 180, 270], "description": "Degrees clockwise." },
                "flip": { "type": "boolean", "description": "Mirror left to right." },
                "qr": qr,
                "space_before_mm": { "type": "number", "minimum": 0, "maximum": 50, "description": "Blank paper to leave above the picture, in millimetres (8 dots each). Default 0; more than 50 is cut to 50." },
                "space_after_mm": space_after.clone(), "copies": copies, "density": density, "force": force } }
        },
        {
            "name": "printer_status",
            "description": "How the printer is doing. state=waiting: no printer on the USB cable (hint says how to wake it; prints are refused, not kept for later). state=detected: ready. state=printing: busy, with progress. state=error: the last print did not work out, with the reason. Also its battery and model. A print tool answers as soon as the job starts, so ask here to know how it ended.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn text_arg(args: &Value, key: &str) -> Option<String> {
    match args.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// A text of a nested object, or an empty string when it is not there.
fn said(args: &Value, key: &str) -> String {
    text_arg(args, key).unwrap_or_default()
}

/// The `shape` of a paragraph on one line, for the app to check.
fn shape_said(p: &Value) -> String {
    let Some(Value::Object(shape)) = p.get("shape") else { return String::new() };
    let one = |(k, v): (&String, &Value)| match v {
        Value::Null => None,
        Value::String(s) => Some(format!("{k}={s}")),
        v => Some(format!("{k}={v}")),
    };
    shape.iter().filter_map(one).collect::<Vec<_>>().join(";")
}

fn paragraphs_arg(args: &Value) -> Result<Vec<ParagraphSpec>, String> {
    let list = match args.get("paragraphs") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err("'paragraphs' must be a list".into()),
    };
    list.iter()
        .enumerate()
        .map(|(i, p)| {
            let text = text_arg(p, "text").ok_or_else(|| format!("paragraph {} has no 'text'", i + 1))?;
            Ok(ParagraphSpec { text, font: said(p, "font"), size: said(p, "size"), align: said(p, "align"), bold: said(p, "bold") == "true", invert: said(p, "invert") == "true", beside: said(p, "beside") == "true", share: said(p, "share"), decoration: said(p, "decoration"), filled: said(p, "filled") == "true", shape: shape_said(p), width_mm: said(p, "width_mm"), height_mm: said(p, "height_mm"), valign: said(p, "valign") })
        })
        .collect()
}

fn qr_arg(args: &Value) -> Result<Option<QrSpec>, String> {
    let q = match args.get("qr") {
        None | Some(Value::Null) => return Ok(None),
        Some(q) if q.is_object() => q,
        Some(_) => return Err("'qr' must be an object, for example {\"type\": \"link\", \"data\": \"example.com\"}".into()),
    };
    Ok(Some(QrSpec {
        kind: said(q, "type"),
        data: said(q, "data"),
        ssid: said(q, "ssid"),
        password: said(q, "password"),
        security: said(q, "security"),
        hidden: said(q, "hidden") == "true",
        position: said(q, "position"),
        size: said(q, "size"),
        align: said(q, "align"),
        caption: said(q, "caption"),
    }))
}

/// The job (and whether `force` was asked) for a tool call, or why the call is wrong.
pub fn job_for(tool: &str, args: &Value) -> Result<(Job, bool), String> {
    let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
    let (mut job, required, body_key) = match tool {
        "print_text" => (Job::new("text"), true, "text"),
        "print_code" => (Job::new("code"), true, "text"),
        "print_image" => (Job::new("image"), true, "path"),
        "printer_status" => return Ok((Job::new("status"), false)),
        other => return Err(format!("unknown tool '{other}'")),
    };
    let paragraphs = if tool == "print_text" { paragraphs_arg(args)? } else { Vec::new() };
    let qr = qr_arg(args)?;
    // Paragraphs or a code are enough for a label; a barcode or a picture still needs its own.
    let required = required && (tool != "print_text" || (paragraphs.is_empty() && qr.is_none()));
    let body = text_arg(args, body_key);
    match body {
        Some(b) if !b.trim().is_empty() => job = job.body(b),
        _ if required => return Err(format!("'{body_key}' is required")),
        _ => {}
    }
    for key in ["font", "size", "align", "type", "error_correction", "look", "brightness", "contrast", "rotate", "copies", "density", "invert", "flip", "space_before_mm", "space_after_mm", "caption", "theme", "lengthwise", "length_mm"] {
        if let Some(v) = text_arg(args, key) {
            job = job.param(key, v);
        }
    }
    for p in &paragraphs {
        job = job.paragraph(p);
    }
    if let Some(qr) = &qr {
        job = job.qr_code(qr);
    }
    if tool == "print_text" {
        if let Some(Value::Object(fields)) = args.get("fields") {
            for (k, v) in fields {
                // Real settings are not theme fields: without this, `fields: {"kind": …}` would
                // ride along to the app and could rewrite the job type on the wire.
                if is_reserved(k) {
                    continue;
                }
                if let Some(v) = text_arg(&json!({ "v": v }), "v") {
                    job = job.param(k, v);
                }
            }
        }
    }
    Ok((job, force))
}

/// Handle one line from the client. `call` runs a job against the app and returns its answer
/// (`Err` when the app could not be reached or refused). `None` means there is nothing to send
/// back (a notification, or a reply to us).
pub fn handle_line(line: &str, call: &mut dyn FnMut(&Job, bool) -> Result<String, String>) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let msg: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return error(None, -32700, format!("parse error: {e}")),
    };
    let id = msg.get("id").cloned();
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        // A response to something we never asked: ignore it.
        return None;
    };
    match method {
        "initialize" => {
            let asked = msg.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL);
            let version = if SUPPORTED.contains(&asked) { asked } else { PROTOCOL };
            reply(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS
                }),
            )
        }
        "ping" => reply(id, json!({})),
        "tools/list" => reply(id, json!({ "tools": tools() })),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = match job_for(name, &args) {
                Err(e) => (e, true),
                Ok((job, force)) => match call(&job, force) {
                    Ok(answer) => (if answer.is_empty() { "done".to_string() } else { answer }, false),
                    Err(e) => (e, true),
                },
            };
            reply(id, json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        m if m.starts_with("notifications/") => None,
        other => match id {
            Some(_) => error(id, -32601, format!("method not found: {other}")),
            None => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobspec::JobKind;

    fn run(line: &str) -> Option<Value> {
        let mut seen = Vec::new();
        run_with(line, &mut seen)
    }

    fn run_with(line: &str, seen: &mut Vec<(Job, bool)>) -> Option<Value> {
        let mut call = |job: &Job, force: bool| {
            seen.push((job.clone(), force));
            if job.kind == JobKind::Status { Ok("state=detected connected=true battery=87%".to_string()) } else { Ok("printing 1 × 3.2 cm".to_string()) }
        };
        handle_line(line, &mut call).map(|s| serde_json::from_str(&s).unwrap())
    }

    #[test]
    fn initialize_answers_with_the_clients_revision_when_known_and_ours_otherwise() {
        let r = run(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#).unwrap();
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "tronic-printer-usb");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        let r = run(r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#).unwrap();
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL);
        assert_eq!(r["id"], "a", "string ids are echoed back");
    }

    #[test]
    fn notifications_and_stray_replies_get_no_answer() {
        assert!(run(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert!(run(r#"{"jsonrpc":"2.0","id":3,"result":{}}"#).is_none());
        assert!(run("").is_none());
    }

    #[test]
    fn the_four_tools_are_listed_with_schemas() {
        let r = run(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
        let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["print_text", "print_code", "print_image", "printer_status"]);
        for t in r["result"]["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], "object");
            assert!(t["description"].as_str().unwrap().len() > 20);
        }
    }

    #[test]
    fn a_text_call_becomes_a_job_with_its_settings() {
        let mut seen = Vec::new();
        let r = run_with(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"print_text","arguments":{"text":"Hello\nWorld","font":"mono","invert":true,"copies":2,"force":true}}}"#,
            &mut seen,
        )
        .unwrap();
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(r["result"]["content"][0]["text"], "printing 1 × 3.2 cm");
        let (job, force) = &seen[0];
        assert!(*force);
        assert_eq!((job.kind.id(), job.body.as_str(), job.get("font"), job.get("copies")), ("text", "Hello\nWorld", Some("mono"), Some("2")));
        assert!(job.flag("invert"));
        let (job, _) = job_for("print_text", &json!({ "text": "Tea 1.00", "theme": "receipt", "fields": { "store": "CAFE", "n": 3 } })).unwrap();
        assert_eq!((job.get("theme"), job.get("store"), job.get("n")), (Some("receipt"), Some("CAFE"), Some("3")));
        let (job, _) = job_for("print_text", &json!({ "text": "hi", "fields": { "kind": "hologram", "store": "SHOP" } })).unwrap();
        assert_eq!((job.kind, job.get("kind"), job.get("store")), (JobKind::Text, None, Some("SHOP")), "a field called kind is dropped");
        let print_text = tools().as_array().unwrap().iter().find(|t| t["name"] == "print_text").cloned().unwrap();
        let theme = &print_text["inputSchema"]["properties"]["theme"];
        assert!(theme["description"].as_str().unwrap().contains("parchment"), "built-in ids are listed");
        assert!(theme["description"].as_str().unwrap().contains("receipt [store, address, date]"));
    }

    #[test]
    fn paragraphs_and_a_code_become_settings_of_the_job() {
        let args = json!({
            "paragraphs": [{ "text": "HELLO\nWORLD", "font": "impact", "size": 24, "invert": true }, { "text": "Ana", "size": 10.5, "bold": true }],
            "qr": { "type": "wifi", "ssid": "Home", "password": "a\\b;c", "position": "right" }
        });
        let (job, _) = job_for("print_text", &args).unwrap();
        let back = Job::parse(&job.encode()).unwrap();
        let list = back.paragraphs();
        assert_eq!((list.len(), list[0].text.as_str(), list[0].size.as_str(), list[0].invert), (2, "HELLO\nWORLD", "24", true));
        assert_eq!((list[1].size.as_str(), list[1].bold, list[1].invert), ("10.5", true, false));
        let qr = back.qr().unwrap();
        assert_eq!((qr.kind.as_str(), qr.password.as_str(), qr.position.as_str()), ("wifi", "a\\b;c", "right"));
        assert!(job_for("print_image", &json!({ "path": "p.png", "qr": { "data": "x" } })).unwrap().0.qr().is_some());
        for (args, says) in [
            (json!({ "paragraphs": [] }), "'text' is required"),
            (json!({ "paragraphs": "x" }), "must be a list"),
            (json!({ "paragraphs": [{ "font": "sans" }] }), "paragraph 1 has no 'text'"),
            (json!({ "qr": "example.com" }), "must be an object"),
        ] {
            let e = job_for("print_text", &args).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
        assert!(job_for("print_code", &json!({ "qr": { "data": "x" } })).is_err(), "a barcode still needs its text");
    }

    #[test]
    fn image_and_code_calls_map_their_own_arguments() {
        let (job, _) = job_for("print_image", &json!({ "path": r"C:\pics\dog.png", "look": "meme", "brightness": 0.25, "rotate": 90 })).unwrap();
        assert_eq!((job.kind.id(), job.body.as_str(), job.get("look")), ("image", r"C:\pics\dog.png", Some("meme")));
        assert_eq!(job.number("brightness"), Some(0.25));
        let (spaced, _) = job_for("print_image", &json!({ "path": r"C:\pics\dog.png", "space_before_mm": 12 })).unwrap();
        assert_eq!(spaced.number("space_before_mm"), Some(12.0), "the tool passes it on");
        assert_eq!(job.number("rotate"), Some(90.0));
        let (job, _) = job_for("print_code", &json!({ "text": "https://example.com", "type": "qr", "caption": false })).unwrap();
        assert_eq!((job.kind.id(), job.get("type")), ("code", Some("qr")));
        assert!(!job.flag("caption") && job.get("caption") == Some("false"));
    }

    #[test]
    fn the_blank_paper_below_is_offered_by_every_printing_tool_and_passed_on() {
        let tools = tools();
        let listed = |name: &str| tools.as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap();
        for name in ["print_text", "print_code", "print_image"] {
            let schema = &listed(name)["inputSchema"]["properties"]["space_after_mm"];
            assert_eq!((schema["minimum"].as_i64(), schema["maximum"].as_i64()), (Some(0), Some(50)), "{name}: 0 to 50");
        }
        for (tool, args) in [
            ("print_text", json!({ "text": "hi", "space_after_mm": 8 })),
            ("print_code", json!({ "text": "https://example.com", "space_after_mm": 8 })),
            ("print_image", json!({ "path": r"C:\pics\dog.png", "space_after_mm": 8 })),
        ] {
            let (job, _) = job_for(tool, &args).unwrap();
            assert_eq!(job.number("space_after_mm"), Some(8.0), "{tool} passes it on");
        }
    }

    #[test]
    fn every_printing_tool_takes_the_strength() {
        let tools = tools();
        for (name, args) in [
            ("print_text", json!({ "text": "hi", "density": "light" })),
            ("print_code", json!({ "text": "hi", "density": "light" })),
            ("print_image", json!({ "path": "dog.png", "density": "light" })),
        ] {
            let tool = tools.as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
            assert_eq!(tool["inputSchema"]["properties"]["density"]["enum"], json!(["light", "medium", "dark"]), "{name}");
            assert_eq!(job_for(name, &args).unwrap().0.get("density"), Some("light"), "{name} passes it on");
        }
    }

    #[test]
    fn mistakes_come_back_as_tool_errors_the_assistant_can_read() {
        let r = run(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"print_text","arguments":{}}}"#).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("'text' is required"));
        let r = run(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"print_hologram","arguments":{}}}"#).unwrap();
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("unknown tool"));
        let mut call = |_: &Job, _: bool| Err::<String, String>("the Tronic Printer USB app is not running: open it and try again".to_string());
        let out = handle_line(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"printer_status"}}"#, &mut call).unwrap();
        let r: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("not running"));
    }

    #[test]
    fn unknown_methods_and_garbage_get_json_rpc_errors() {
        let r = run(r#"{"jsonrpc":"2.0","id":8,"method":"resources/list"}"#).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        let r = run("{not json").unwrap();
        assert_eq!(r["error"]["code"], -32700);
        assert!(run(r#"{"jsonrpc":"2.0","method":"something/else"}"#).is_none(), "an unknown notification is ignored");
    }
}
