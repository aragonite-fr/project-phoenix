# phoenix-activity

Embedded activities (Discord Embedded App SDK) shown in a separate web view window, run as its own process.

## Contents

`lib.rs`: the library, without any interface. `protocol.rs`: the JSON lines exchanged with the application and the RPC messages `[opcode, data]` (0 HANDSHAKE, 1 FRAME, 2 CLOSE, 3 HELLO), with size and rate limits. `url.rs`: `launch_url` and `navigation_allowed`. `host.rs`: the `Command` the application uses to start the window with a cleared environment and an allow list. `shim.js`: injected in the page, which is loaded at the top level, so `window.parent.postMessage` reaches the host. `main.rs` (feature `webview`, off by default): the window process, `tao` with `engine_webkit.rs` (Linux, `webkit2gtk`, because the sandbox has to be set before `wry` can give access to the web context) or `engine_wry.rs` (Windows and macOS).

## Protocol

The first line on stdin is `{"type":"open",...}` with the launch parameters. Then `{"type":"rpc","message":[1,{...}]}` delivers a message to the page and `{"type":"close"}` or the end of stdin closes the window. The window writes `opened`, `rpc`, `error` and `closed` lines on stdout.

## Security

No message carries the account token. Navigation is limited to `https://{application}.discordsays.com`; new windows, downloads, file choosers and permission requests (microphone, camera and the others) are refused; developer tools are off; each application has its own data directory; page messages need the per-session secret held by the injected script. On Linux the WebKit sandbox is enabled before anything is loaded and the window refuses to open without it. The sandbox step is Linux only.

## Testing

`cargo test -p phoenix-activity`. The window needs `--features webview` and, on Linux, the `libwebkit2gtk-4.1-dev` package. Debug builds accept `--test-page`, which loads a local page under the application origin instead of the network, to check the handshake and the refusals.
