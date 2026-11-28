//! Telegram Bot API HTTP client using ureq (blocking, rustls TLS).

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::types::*;

const API_BASE: &str = "https://api.telegram.org/bot";
const CONNECT_TIMEOUT_SECS: u64 = 10;
const READ_TIMEOUT_SECS: u64 = 35; // getUpdates long-poll is 25s

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(CONNECT_TIMEOUT_SECS))
        .timeout_read(std::time::Duration::from_secs(READ_TIMEOUT_SECS))
        .build()
}

#[derive(Debug)]
pub struct ApiError(pub String);

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn call<T: DeserializeOwned>(token: &str, method: &str, body: Value) -> Result<T, ApiError> {
    let url = format!("{API_BASE}{token}/{method}");
    let resp = agent()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| ApiError(format!("{method}: {e}")))?;
    let text = resp.into_string().map_err(|e| ApiError(format!("{method} read: {e}")))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| ApiError(format!("{method} json: {e}")))?;
    if v["ok"].as_bool() != Some(true) {
        let desc = v["description"].as_str().unwrap_or("unknown error");
        return Err(ApiError(format!("{method}: {desc}")));
    }
    serde_json::from_value(v["result"].clone()).map_err(|e| ApiError(format!("{method} result: {e}")))
}

pub fn get_me(token: &str) -> Result<GetMeResult, ApiError> {
    call(token, "getMe", json!({}))
}

pub fn get_updates(token: &str, offset: i64, timeout_secs: u64) -> Result<Vec<Update>, ApiError> {
    call(
        token,
        "getUpdates",
        json!({
            "offset": offset,
            "timeout": timeout_secs,
            "allowed_updates": ["message", "callback_query"]
        }),
    )
}

pub fn send_message(
    token: &str,
    chat_id: i64,
    text: &str,
    parse_mode: &str,
    keyboard: Option<&InlineKeyboardMarkup>,
) -> Result<SendMessageResult, ApiError> {
    let mut body = json!({
        "chat_id": chat_id,
        "text": text,
        "parse_mode": parse_mode,
        "disable_web_page_preview": true
    });
    if let Some(kb) = keyboard {
        body["reply_markup"] = serde_json::to_value(kb).unwrap_or(Value::Null);
    }
    call(token, "sendMessage", body)
}

pub fn edit_message_text(
    token: &str,
    chat_id: i64,
    message_id: i64,
    text: &str,
    parse_mode: &str,
    keyboard: Option<&InlineKeyboardMarkup>,
) -> Result<(), ApiError> {
    let mut body = json!({
        "chat_id": chat_id,
        "message_id": message_id,
        "text": text,
        "parse_mode": parse_mode,
        "disable_web_page_preview": true
    });
    if let Some(kb) = keyboard {
        body["reply_markup"] = serde_json::to_value(kb).unwrap_or(Value::Null);
    }
    let _: Value = call(token, "editMessageText", body)?;
    Ok(())
}

pub fn delete_message(token: &str, chat_id: i64, message_id: i64) -> Result<(), ApiError> {
    let _: Value = call(token, "deleteMessage", json!({"chat_id": chat_id, "message_id": message_id}))?;
    Ok(())
}

pub fn answer_callback_query(token: &str, callback_query_id: &str, text: Option<&str>) -> Result<(), ApiError> {
    let mut body = json!({"callback_query_id": callback_query_id});
    if let Some(t) = text {
        body["text"] = json!(t);
    }
    let _: Value = call(token, "answerCallbackQuery", body)?;
    Ok(())
}

pub fn leave_chat(token: &str, chat_id: i64) -> Result<(), ApiError> {
    let _: Value = call(token, "leaveChat", json!({"chat_id": chat_id}))?;
    Ok(())
}

pub fn set_my_commands(token: &str, commands: &[(&str, &str)]) -> Result<(), ApiError> {
    let cmds: Vec<Value> = commands
        .iter()
        .map(|(cmd, desc)| json!({"command": cmd, "description": desc}))
        .collect();
    let _: Value = call(
        token,
        "setMyCommands",
        json!({
            "commands": cmds,
            "scope": {"type": "all_private_chats"}
        }),
    )?;
    Ok(())
}

/// Validate a bot token by calling getMe. Returns the bot username.
pub fn validate_token(token: &str) -> Result<String, String> {
    match get_me(token) {
        Ok(me) => Ok(me.username.unwrap_or_else(|| format!("bot_{}", me.id))),
        Err(e) => Err(format!("Token rejected by Telegram: {e}")),
    }
}
