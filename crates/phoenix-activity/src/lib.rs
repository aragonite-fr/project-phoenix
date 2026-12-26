pub mod host;
pub mod protocol;
pub mod rpc;
pub mod url;

const SHIM: &str = include_str!("shim.js");

pub fn shim(secret: &str) -> String {
    SHIM.replace("__SECRET__", secret)
}

pub fn delivery_script(message: &protocol::Rpc) -> serde_json::Result<String> {
    let literal = serde_json::to_string(&serde_json::to_string(message)?)?;
    Ok(format!(
        "window.dispatchEvent(new MessageEvent('message',{{data:JSON.parse({literal}),origin:window.location.origin,source:window}}))"
    ))
}
